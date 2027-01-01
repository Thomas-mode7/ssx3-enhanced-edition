// SPDX-License-Identifier: MIT
//! Free Solo: the marks painted on the snow. They are terrain patches with a
//! texture of their own; hiding one would leave a hole, so it is drawn with
//! the texture of the plain snow next to it. The patch only differs while the
//! game draws the terrain: it is put back before anything else reads it.
//! Details: `docs/mods/free-solo.md`.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use ssx3_engine::ssx3_plugin::reg::{A0, GP};
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};

use super::free_solo::lock;
use super::free_solo_scenery::{marks_hidden, metro_city};
use super::{HookPoint, at};

const END_PASS: u32 = 0x0038_b370;

const UPDATE_VIEW: u32 = 0x002e_d490;

pub const POINTS: [HookPoint; 2] = [
    at(END_PASS, "PS2BezierMan_v18"),
    at(UPDATE_VIEW, "WorldPainter_UpdateView"),
];

static PREV: Prev = Prev::new();
static PREV_COLOURS: Prev = Prev::new();

pub fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(END_PASS, end_pass, &PREV)?;
    h.chain(UPDATE_VIEW, update_view, &PREV_COLOURS)
}

// The manager's queues: (count, entry size); the entries follow the count.
const QUEUES: [(u32, u32); 4] = [
    (0x458, 0x10),
    (0x3c9c, 0x10),
    (0x4a60, 0x10),
    (0x4d84, 0x14),
];
/// The longest queue.
const QUEUE_MAX: u32 = 900;
const ENTRY_SLOT: u32 = 0xc;

// The cache of tessellated patches: three levels.
const CACHE: u32 = 0x10;
const CACHE_COUNT: u32 = 0;
const CACHE_ENTRIES: u32 = 0x18;
const CACHE_ENTRY_SIZE: u32 = 0xc;
const CACHE_ENTRY_FLAGS: u32 = 4;

// A patch.
const SURFACE: u32 = 8;
const FLAGS: u32 = 0xc;
const UVS: u32 = 0x20;
const SPHERE: u32 = 0x140;
const ID: u32 = 0x150;
const TEXTURE: u32 = 0x1a0;
const SHINE: u32 = 0x1a4;
const SLOTS: u32 = 0x1a6;

const SHINES: u32 = 0x60_0000;
/// What a painted patch is drawn as.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Under {
    /// The plain snow next to it.
    Snow,
    /// Ice: the same picture without the paint, by number.
    Ice(u16),
}

/// The pictures with paint in them, each looked at (`tools/free_solo_survey.py`
/// shows them; a number is the same picture on every track). Nothing else in a
/// patch tells paint from ice. Those on ice are only on the track that also
/// has their ice.
fn paint(texture: u16) -> Option<Under> {
    Some(match texture {
        // Triangles and arrows before the jumps, lines along the edges.
        112 | 114 | 235 | 238..=241 | 378 | 381..=384 | 448 | 477 | 482 | 484 => Under::Snow,
        564 | 568 | 571 | 572 | 580 | 753 | 778 => Under::Snow,
        // The lips and walls of the pipes.
        332..=335 | 338 | 468 | 469 | 472 | 641 | 642 | 727..=731 => Under::Snow,
        109 => Under::Ice(108),
        437 | 442 | 444 | 449 => Under::Ice(439),
        461 | 463 | 464 => Under::Ice(470),
        479 => Under::Ice(375),
        579 => Under::Ice(541),
        682 | 696 => Under::Ice(683),
        _ => return None,
    })
}
/// The pictures of plain snow, to cover a mark with. Other grounds repeat
/// too: planks, paving, rock, bark, ice.
fn snow(texture: u16) -> bool {
    matches!(
        texture,
        11 | 12
            | 16
            | 65
            | 66
            | 70
            | 72
            | 89
            | 202
            | 227
            | 294
            | 295
            | 474
            | 478
            | 501
            | 503
            | 528
            | 529
            | 540
            | 567
            | 574
            | 639
            | 653
            | 658
            | 670
            | 671
            | 674
            | 678
            | 686
            | 732
            | 776
    )
}
const NO_SHINE: u16 = 0xffff;

const GP_GRAPHICS: u32 = 0x2a90;
const GRAPHICS_VIEW: u32 = 0x274;

/// How a patch looks: what is borrowed from the snow.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    flags: u32,
    uvs: [u32; 8],
    texture: u16,
    shine: u16,
}

impl Look {
    fn read(c: &mut Cpu, patch: u32) -> Self {
        Self {
            flags: c.bus.read32(patch + FLAGS),
            uvs: std::array::from_fn(|i| c.bus.read32(patch + UVS + 4 * i as u32)),
            texture: c.bus.read16(patch + TEXTURE),
            shine: c.bus.read16(patch + SHINE),
        }
    }

    fn write(&self, c: &mut Cpu, patch: u32) {
        c.bus.write32(patch + FLAGS, self.flags);
        for (i, uv) in self.uvs.iter().enumerate() {
            c.bus.write32(patch + UVS + 4 * i as u32, *uv);
        }
        c.bus.write16(patch + TEXTURE, self.texture);
        c.bus.write16(patch + SHINE, self.shine);
    }

    /// How many times the texture repeats along the wider way.
    fn repeats(&self) -> f32 {
        let span = |axis: usize| {
            let uv = self.uvs.iter().skip(axis).step_by(2);
            let (low, high) = uv.fold((f32::MAX, f32::MIN), |(l, h), v| {
                let v = f32::from_bits(*v);
                (l.min(v), h.max(v))
            });
            high - low
        };
        span(0).max(span(1))
    }

    /// The snow repeats its texture; a painted picture is there once.
    fn plain(&self) -> bool {
        snow(self.texture)
            && self.shine == NO_SHINE
            && self.flags & SHINES == 0
            && self.repeats() > 2.0
    }
}

/// A patch in a queue. Its address may be another one's after a section is
/// loaded: with the id it is the same.
type Key = (u32, u32);

struct Seen {
    key: Key,
    /// Where the queues have it.
    entries: Vec<u32>,
    look: Look,
    surface: u16,
    centre: [f32; 3],
}

struct State {
    /// The snow each mark takes the look of, kept so that it does not change
    /// under the rider's eyes.
    snow: HashMap<Key, Key>,
    /// The patches whose tessellation in the cache has borrowed coordinates.
    borrowed: HashMap<Key, Look>,
    frame: u32,
    /// The marks drawn lately, as what, and when.
    worn: HashMap<Key, (Look, u32)>,
    /// Frames since the marks came back.
    off: u32,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// More frames than an unused tessellation stays in the cache.
const CACHED: u32 = 8;
/// How long a mark out of sight still colours the rider's trail as snow.
const WORN: u32 = 120;

fn queued(c: &mut Cpu, manager: u32) -> Vec<Seen> {
    let mut seen: Vec<Seen> = Vec::new();
    let mut at_patch: HashMap<u32, usize> = HashMap::new();
    for (queue, size) in QUEUES {
        let count = c.bus.read32(manager + queue);
        for i in 0..count.min(QUEUE_MAX) {
            let entry = manager + queue + 4 + size * i;
            let patch = c.bus.read32(entry);
            if patch == 0 {
                continue;
            }
            if let Some(known) = at_patch.get(&patch) {
                seen[*known].entries.push(entry);
                continue;
            }
            at_patch.insert(patch, seen.len());
            seen.push(Seen {
                key: (patch, c.bus.read32(patch + ID)),
                entries: vec![entry],
                look: Look::read(c, patch),
                surface: c.bus.read16(patch + SURFACE),
                centre: [0, 4, 8].map(|i| f32::from_bits(c.bus.read32(patch + SPHERE + i))),
            });
        }
    }
    seen
}

/// The nearest plain snow, of the same kind of ground and in the same section
/// (so that it stays loaded as long) if there is some.
fn nearest<'a>(mark: &Seen, seen: &'a [Seen]) -> Option<&'a Seen> {
    let far = |s: &Seen| -> f32 {
        let d = |i: usize| s.centre[i] - mark.centre[i];
        (0..3).map(|i| d(i) * d(i)).sum()
    };
    seen.iter().filter(|s| s.look.plain()).min_by(|a, b| {
        let other = |s: &Seen| (s.surface != mark.surface, s.key.1 as u8 != mark.key.1 as u8);
        (other(a).cmp(&other(b))).then(far(a).total_cmp(&far(b)))
    })
}

/// What each mark in sight is drawn like. `now_at`: how a patch looks, in
/// sight or not, if it is still the one its key names.
fn borrow(
    state: &mut State,
    seen: &[Seen],
    mut now_at: impl FnMut(Key) -> Option<Look>,
) -> HashMap<Key, Look> {
    state.frame = state.frame.wrapping_add(1);
    let mut looks = HashMap::new();
    for mark in seen {
        let under = paint(mark.look.texture);
        let Some(under) = under.filter(|_| mark.look.repeats() <= 1.5 && !metro_city(mark.key.1))
        else {
            continue;
        };
        if let Under::Ice(texture) = under {
            let look = Look {
                texture,
                ..mark.look
            };
            looks.insert(mark.key, look);
            continue;
        }
        let had = state.snow.get(&mark.key).copied();
        let had = had.and_then(&mut now_at).filter(Look::plain);
        let look = had.or_else(|| {
            let snow = nearest(mark, seen)?;
            state.snow.insert(mark.key, snow.key);
            Some(snow.look)
        });
        if let Some(look) = look {
            looks.insert(mark.key, look);
        }
    }
    looks
}

/// Make the game tessellate a patch again: its place in the cache is marked
/// as not used for long, and `BezierPatchCache_ReleaseUnused` 0x374b38, which
/// comes before the tessellation, takes it back.
fn tessellate_again(c: &mut Cpu, manager: u32, s: &Seen) {
    let cache = manager + CACHE;
    for level in 0..3 {
        let slot = u32::from(c.bus.read16(s.key.0 + SLOTS + 2 * level));
        if slot >= c.bus.read32(cache + CACHE_COUNT + 4 * level) {
            continue;
        }
        let entries = c.bus.read32(cache + CACHE_ENTRIES + 4 * level);
        let entry = entries + CACHE_ENTRY_SIZE * slot;
        if c.bus.read32(entry) == s.key.0 {
            c.bus.write32(entry + CACHE_ENTRY_FLAGS, 1);
        }
    }
    for entry in &s.entries {
        c.bus.write16(entry + ENTRY_SLOT, 0xffff);
    }
}

fn end_pass(c: &mut Cpu) {
    draw(c, marks_hidden());
}

fn draw(c: &mut Cpu, on: bool) {
    let mut state = lock(&STATE);
    if !on && state.is_none() {
        drop(state);
        return PREV.call(c);
    }
    let graphics = c.bus.read32((c.g[GP][0] as u32).wrapping_add(GP_GRAPHICS));
    // (The cache is only cleaned for the first view.)
    if c.bus.read32(graphics + GRAPHICS_VIEW) != 0 {
        drop(state);
        return PREV.call(c);
    }
    let manager = c.g[A0][0] as u32;
    let seen = queued(c, manager);
    let known = state.get_or_insert_with(|| State {
        snow: HashMap::new(),
        borrowed: HashMap::new(),
        frame: 0,
        worn: HashMap::new(),
        off: 0,
    });
    let looks = if on {
        known.off = 0;
        borrow(known, &seen, |(patch, id)| {
            (c.bus.read32(patch + ID) == id).then(|| Look::read(c, patch))
        })
    } else {
        known.off += 1;
        HashMap::new()
    };
    let here: HashSet<u32> = seen.iter().map(|s| s.key.0).collect();
    for s in &seen {
        if known.borrowed.get(&s.key).map(|l| (l.uvs, l.flags))
            != looks.get(&s.key).map(|l| (l.uvs, l.flags))
        {
            tessellate_again(c, manager, s);
        }
    }
    known.borrowed.retain(|k, _| !here.contains(&k.0));
    known.borrowed.extend(looks.iter().map(|(k, l)| (*k, *l)));
    if known.borrowed.len() > 4096 {
        known.borrowed.clear();
        known.snow.clear();
    }
    let now = known.frame;
    if on {
        known
            .worn
            .extend(looks.iter().map(|(k, l)| (*k, (*l, now))));
        known.worn.retain(|_, (_, at)| now.wrapping_sub(*at) < WORN);
    } else {
        known.worn.clear();
    }
    if known.off > CACHED {
        *state = None;
    }
    drop(state);
    for (key, look) in &looks {
        look.write(c, key.0);
    }
    PREV.call(c);
    for s in seen.iter().filter(|s| looks.contains_key(&s.key)) {
        s.look.write(c, s.key.0);
    }
}

/// The colours of a rider's trail, spray and sparks come from the texture of
/// the patch under the board (`WorldPainter_SampleSurfaceColours` 0x2edb20):
/// it has to be the snow there as well.
fn update_view(c: &mut Cpu) {
    let worn: Vec<(Key, Look)> = match &*lock(&STATE) {
        Some(state) => state.worn.iter().map(|(k, (l, _))| (*k, *l)).collect(),
        None => Vec::new(),
    };
    let mut own: Vec<(u32, Look)> = Vec::new();
    for ((patch, id), look) in worn {
        if c.bus.read32(patch + ID) == id {
            own.push((patch, Look::read(c, patch)));
            look.write(c, patch);
        }
    }
    PREV_COLOURS.call(c);
    for (patch, look) in own {
        look.write(c, patch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssx3_engine::ssx3_plugin::reg::RA;
    use ssx3_game_base::difftest::{DATA, RA as BACK, fresh};

    const PAINT: u16 = 62;
    const MANAGER: u32 = DATA + 0x1000;
    const PATCHES: u32 = DATA + 0x8000;
    const SLOT_ENTRIES: u32 = DATA + 0xc000;
    const GRAPHICS: u32 = DATA + 0xd000;

    fn patch(i: u32) -> u32 {
        PATCHES + 0x1b0 * i
    }

    fn look(texture: u16, shine: u16, size: f32) -> Look {
        let (a, b) = (0f32.to_bits(), size.to_bits());
        Look {
            flags: if shine == NO_SHINE {
                0x80_0029
            } else {
                0x60_01a9
            },
            uvs: [a, b, b, b, a, a, b, a],
            texture,
            shine,
        }
    }

    static DRAWN: Mutex<Vec<Look>> = Mutex::new(Vec::new());

    fn game(c: &mut Cpu) {
        *lock(&DRAWN) = (0..5).map(|i| Look::read(c, patch(i))).collect();
        c.pc = c.g[RA][0] as u32;
    }

    /// (One test: the state is the process's.)
    #[test]
    fn a_mark_is_drawn_as_the_snow_next_to_it() {
        PREV.set_for_host(game);
        PREV_COLOURS.set_for_host(game);
        let snow = look(12, NO_SHINE, 8.0);
        let looks = [
            look(235, PAINT, 1.0),
            snow,
            look(16, NO_SHINE, 8.0),
            // The same picture, not shining, and paint on ice.
            look(235, NO_SHINE, 1.0),
            look(579, PAINT, 1.0),
        ];
        let c = &mut fresh();
        let gp = c.g[GP][0] as u32;
        c.bus.write32(gp + GP_GRAPHICS, GRAPHICS);
        c.bus.write32(GRAPHICS + GRAPHICS_VIEW, 0);
        c.bus.write32(MANAGER + 0x458, 5);
        c.bus.write32(MANAGER + CACHE + CACHE_COUNT, 5);
        c.bus.write32(MANAGER + CACHE + CACHE_ENTRIES, SLOT_ENTRIES);
        for (i, look) in (0..).zip(&looks) {
            look.write(c, patch(i));
            c.bus.write32(patch(i) + ID, i << 8 | 8);
            c.bus
                .write32(patch(i) + SPHERE, (100.0 * i as f32).to_bits());
            c.bus.write16(patch(i) + SLOTS, i as u16);
            c.bus.write32(MANAGER + 0x45c + 0x10 * i, patch(i));
        }
        let run = |c: &mut Cpu, on: bool| {
            for i in 0..5 {
                let entry = SLOT_ENTRIES + 0xc * i;
                c.bus.write32(entry, patch(i));
                c.bus.write32(entry + CACHE_ENTRY_FLAGS, 0xd);
                c.bus
                    .write16(MANAGER + 0x45c + 0x10 * i + ENTRY_SLOT, i as u16);
            }
            c.g[A0][0] = MANAGER as u64;
            c.g[RA][0] = BACK as u64;
            draw(c, on);
            for (i, look) in (0..).zip(&looks) {
                assert_eq!(Look::read(c, patch(i)), *look, "put back");
            }
            let again: Vec<bool> = (0..5)
                .map(|i| {
                    let slot = c.bus.read16(MANAGER + 0x45c + 0x10 * i + ENTRY_SLOT);
                    let flags = c.bus.read32(SLOT_ENTRIES + 0xc * i + CACHE_ENTRY_FLAGS);
                    assert_eq!(slot == 0xffff, flags == 1);
                    flags == 1
                })
                .collect();
            (lock(&DRAWN).clone(), again)
        };
        assert_eq!(run(c, false), (looks.to_vec(), vec![false; 5]));
        let ice = look(541, PAINT, 1.0);
        let clean = vec![snow, snow, looks[2], looks[2], ice];
        let marks = vec![true, false, false, true, true];
        assert_eq!(run(c, true), (clean.clone(), marks.clone()));
        assert_eq!(
            run(c, true),
            (clean.clone(), vec![false; 5]),
            "stays as it is"
        );
        let trail = |c: &mut Cpu| {
            c.g[RA][0] = BACK as u64;
            update_view(c);
            for (i, look) in (0..).zip(&looks) {
                assert_eq!(Look::read(c, patch(i)), *look, "put back");
            }
            lock(&DRAWN).clone()
        };
        assert_eq!(trail(c), clean, "the trail is the snow's");
        assert_eq!(run(c, false), (looks.to_vec(), marks), "comes back");
        assert_eq!(trail(c), looks.to_vec());
        for _ in 0..CACHED {
            run(c, false);
        }
        assert!(lock(&STATE).is_none());
        // Metro City keeps its marks.
        for section in [14, 16] {
            for i in 0..5 {
                c.bus.write32(patch(i) + ID, i << 8 | section);
            }
            assert_eq!(run(c, true), (looks.to_vec(), vec![false; 5]));
        }
        for ground in [337, 336, 307, 430, 563, 654, 742] {
            assert!(!look(ground, NO_SHINE, 8.0).plain(), "not snow");
        }
        for ice in [90, 91, 108, 212, 236, 243, 375, 439, 470, 541, 544, 683] {
            assert_eq!(paint(ice), None, "ice stays");
        }
    }
}
