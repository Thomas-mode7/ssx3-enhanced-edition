// SPDX-License-Identifier: MIT
//! Free Solo: which of the course's scenery is not drawn. The names come from
//! the player's own disc; this file only knows families of names. Nothing is
//! removed from the world: what can be hit stays drawn unless asked for.
//! Details: `docs/mods/free-solo.md`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use ssx3_engine::ssx3_plugin::reg::{A0, A1, A2};
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};
use ssx3_game_base::obj_node::node_instance;
use ssx3_render::chain::Mem;
use ssx3_render::direct::set_muted;

use super::config::SceneryFamilies;
use super::free_solo::{in_metro_city, lock, skip};
use super::{HookPoint, at};

const DRAW_MODEL: u32 = 0x0037_e238;
const OBJECT_RENDER: u32 = 0x0035_6298;
const FLAGS_RENDER: u32 = 0x0034_c7f8;
const CROWD_SPRITES: u32 = 0x0022_9ba8;
const CROWD_MODELS: u32 = 0x0034_4138;
const PARTICLES_EMIT: u32 = 0x0035_8260;

const OBJECT_TRIGGER: u32 = 0x0030_a060;
const OBJECT_SCRIPT_3: u32 = 0x0030_a548;
const OBJECT_SCRIPT_5: u32 = 0x0030_a688;

pub const POINTS: [HookPoint; 9] = [
    at(DRAW_MODEL, "PS2GraphicsMan_v95"),
    at(OBJECT_RENDER, "ModObj_Render"),
    at(FLAGS_RENDER, "cFlagManager_Render"),
    at(CROWD_SPRITES, "CrowdMan2d_RenderSprites"),
    at(CROWD_MODELS, "CrowdMan3d_Render"),
    at(PARTICLES_EMIT, "MultiParticle_EmitAtInstances"),
    at(OBJECT_TRIGGER, "WScriptMan_OnObjectTrigger"),
    at(OBJECT_SCRIPT_3, "WScriptMan_RunObjScript3"),
    at(OBJECT_SCRIPT_5, "WScriptMan_RunObjScript5"),
];

pub fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(DRAW_MODEL, draw_model, &PREV_MODEL)?;
    h.chain(OBJECT_RENDER, object_render, &PREV_OBJECT)?;
    h.chain(FLAGS_RENDER, flags_render, &PREV_FLAGS)?;
    h.chain(CROWD_SPRITES, crowd_sprites, &PREV_SPRITES)?;
    h.chain(CROWD_MODELS, crowd_models, &PREV_CROWD)?;
    h.chain(PARTICLES_EMIT, particles_emit, &PREV_PARTICLES)?;
    h.chain(OBJECT_TRIGGER, object_trigger, &PREV_TRIGGER)?;
    h.chain(OBJECT_SCRIPT_3, object_script_3, &PREV_SCRIPT_3)?;
    h.chain(OBJECT_SCRIPT_5, object_script_5, &PREV_SCRIPT_5)?;
    ssx3_render::world_casters::set_hidden_hook(casts_nothing);
    std::thread::spawn(|| {
        let _ = NAMES.set(read_names().map(Names::new));
    });
    Ok(())
}

// --- The families. ---

/// What becomes of a family's solid things: hidden, they are still hit.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Solid {
    /// In sight, unless `solid_too`.
    Stays,
    /// In sight, unless `solid_gates`.
    Gates,
    /// Hidden with `solid_show` (the settings' default).
    Show,
    /// Hidden: nothing stops anyone there.
    Air,
}

pub struct Family {
    pub label: &'static str,
    pub switch: fn(&mut SceneryFamilies) -> &mut bool,
    /// Also marks the way in a challenge: drawn while one runs.
    guides: bool,
    solid: Solid,
    /// Of [`kind`]s; `*`: anything.
    names: &'static [&'static str],
}

const FIREWORKS: usize = 4;
const FLAGS: usize = 5;
const CROWD: usize = 6;
const MARKINGS: usize = 7;
const BEAMS: usize = 10;

pub const FAMILIES: [Family; 11] = [
    Family {
        label: "Néons",
        switch: |f| &mut f.neons,
        guides: false,
        solid: Solid::Stays,
        names: &[
            "neontube*",
            "neon_eb*",
            "neon_sb*",
            "neontubeend*",
            "neon_tube_ssb*",
        ],
    },
    Family {
        label: "Projecteurs, lasers et flashs",
        switch: |f| &mut f.spotlights,
        guides: false,
        solid: Solid::Show,
        names: &[
            "searchlight*",
            "l_spotlight*",
            "pinlight*",
            "uplight*",
            "duolight*",
            "laser_base*",
            "cameraflash*",
            "popflash*",
            "towerflash*",
            "underlite*",
            "stage_eb_floor_spot*",
            "stage_sb_floor_spot*",
            "pot_light_blue*",
            "colour_spot_lamp*",
        ],
    },
    Family {
        label: "Enseignes et écrans",
        switch: |f| &mut f.signs,
        guides: false,
        solid: Solid::Show,
        names: &[
            "billboard*",
            "animbillboard*",
            "lighted_billboard*",
            "lightedbillboard*",
            // (Not their triggers and emitters.)
            "crbillboard",
            "crbillboardb",
            "jumbotron*",
            "flyingbillboard*",
            "loga",
            "animloga",
            "dnlbottle*",
            "multia*",
            "multib*",
            "multic*",
            "multid*",
            "banner*",
            "tri_ad_boards*",
            "adboardcurve*",
            "leftstarleg*",
            "smallstar*",
        ],
    },
    Family {
        label: "Arches et portes",
        switch: |f| &mut f.arches,
        guides: true,
        solid: Solid::Stays,
        names: &[
            "racegate*",
            "flg_racegate*",
            "newarch*",
            "eventarch*",
            "checkpoint*",
            "finish_gate*",
            "challenge*gate*",
        ],
    },
    Family {
        label: "Feux d'artifice",
        switch: |f| &mut f.fireworks,
        guides: false,
        solid: Solid::Stays,
        names: &[
            "seqpop*",
            "ezseqpop*",
            "ezseqemit*",
            "seqgush*",
            "firegush*",
            "midfirepop*",
            "startfire*",
            "showergush*",
            "orangegush*",
            "minipop*",
            "mzseqpop*",
            "seqemit*",
            "ezrocketcore*",
            "rocketcore*",
            // (Not its trigger.)
            "botrocket",
            "brocket",
            "dragonworks*",
            "spintwin",
        ],
    },
    Family {
        label: "Drapeaux et fanions",
        switch: |f| &mut f.flags,
        guides: true,
        solid: Solid::Stays,
        names: &[
            "flg_flag*",
            "flg_streamer*",
            "flagpole*",
            "streamerpole*",
            "flagholder*",
            "flaga_eb*",
            "flagb_eb*",
            "flg_tornsail*",
            "flg_bigcflag*",
        ],
    },
    Family {
        label: "Public, tours et ballons",
        switch: |f| &mut f.crowd,
        guides: false,
        solid: Solid::Stays,
        names: &[
            "crowdpod*",
            "crowd2d*",
            "crowdcrash*",
            "mediatower*",
            "scaffold_tri*",
            "element_platform*",
            "balloon*",
            "speakertower*",
            "speakerpod*",
            "tallspeaker*",
            "trigroundspeaker*",
            "customcrowd*",
            "large_cali_crowdtower*",
            "press_tower*",
            "press_int*",
            // The sponsor's cars on show.
            "hondaelement*",
            "blimp*",
        ],
    },
    Family {
        label: "Flèches et marquages",
        switch: |f| &mut f.markings,
        guides: true,
        solid: Solid::Stays,
        names: &[
            "hs_arrow*",
            "pointa*",
            "pointb*",
            "pointc*",
            "pointd*",
            "yellow",
            "arrow_sign*",
            "bcarrow*",
        ],
    },
    Family {
        label: "Portiques de départ",
        switch: |f| &mut f.start_gates,
        guides: false,
        solid: Solid::Gates,
        names: &[
            "startgate*",
            "stagebg*",
            "startdivider*",
            "start_cp_*",
            "column_s_eb*",
            "column_s_sb*",
        ],
    },
    Family {
        label: "Panneaux de signalisation",
        switch: |f| &mut f.signposts,
        guides: false,
        solid: Solid::Show,
        names: &["hubsign*", "hs_metal_sqr*", "shortcut*"],
    },
    Family {
        label: "Colonnes lumineuses de défi",
        switch: |f| &mut f.beams,
        guides: false,
        solid: Solid::Air,
        names: &["bigchal*"],
    },
];

/// Never hidden by a family: what lights the way, shows the edge, may be
/// ridden, grows (`con_bboard`: conifers) or is not scenery.
const KEPT: &[&str] = &[
    // Barriers and panes, asked for.
    "*glass*",
    "*fence*",
    "crashbag*",
    "outbound*",
    "eventrailaddboard*",
    "con_bboard*",
    "bboard_group*",
    "gameplay_light_fixtures*",
    "stlamps*",
    "roadflare*",
    "reset_plane*",
    "*collision*",
    "bcvolume*",
    "rail*",
    "collecta*",
    "bcteleport*",
];

fn matches(pattern: &[u8], name: &[u8]) -> bool {
    match pattern.split_first() {
        None => name.is_empty(),
        Some((b'*', rest)) => (0..=name.len()).any(|i| matches(rest, &name[i..])),
        Some((p, rest)) => name
            .split_first()
            .is_some_and(|(n, name)| p == n && matches(rest, name)),
    }
}

/// At the start of the kind, or of one of its words.
fn any(patterns: &[&str], kind: &str) -> bool {
    let kind = kind.as_bytes();
    let starts = (0..kind.len()).filter(|i| *i == 0 || kind[i - 1] == b'_');
    starts
        .flat_map(|i| patterns.iter().map(move |p| (i, p)))
        .any(|(i, p)| matches(p.as_bytes(), &kind[i..]))
}

/// What an instance is, from its name (`mdl_<track>_<kind>_<numbers>`):
/// without the track, the numbers and the prefixes.
fn kind(name: &str) -> String {
    let name = name.to_ascii_lowercase();
    let number = |w: &str| w.bytes().all(|b| b.is_ascii_digit());
    let track = |w: &str| {
        let b = w.as_bytes();
        b.len() == 4
            && matches!(b[0], b'a'..=b'e')
            && b[1..3].iter().all(u8::is_ascii_lowercase)
            && matches!(b[3], b'1'..=b'9')
    };
    let prefix = |w: &&str| {
        number(w)
            || track(w)
            || matches!(
                *w,
                "mdl" | "top" | "ip" | "obj" | "a" | "b" | "c" | "d" | "e"
            )
    };
    let mut words: Vec<&str> = name
        .split('_')
        .skip_while(prefix)
        .filter(|w| !track(w))
        .collect();
    while words.len() > 1 && words.last().is_some_and(|w| number(w)) {
        words.pop();
    }
    let kind = words.join("_");
    let kind = kind.trim_end_matches(|c: char| c.is_ascii_digit());
    if kind.is_empty() { name } else { kind.into() }
}

fn family(kind: &str) -> Option<usize> {
    if any(KEPT, kind) {
        return None;
    }
    FAMILIES.iter().position(|f| any(f.names, kind))
}

// --- The names. ---

/// An instance's id: its number, then its section in the low byte.
type Rid = u32;
/// Metro City's two sections: they keep everything.
pub(super) fn metro_city(rid: Rid) -> bool {
    matches!(rid & 0xff, 14 | 16)
}

/// What starts the fireworks and their sound as a rider goes by, and the
/// timers between two bursts. (Rocks, trees, birds and trains have their own.)
const FIREWORK_TRIGGERS: &[&str] = &[
    "seqtrig",
    "ezseqtrig",
    "mzseqtrig",
    "seqpoptrig",
    "seqgushtrig",
    "midfiretrig",
    "startfiretrig",
    "orangegushtrig",
    "popflashtrig",
    "minipoptrig",
    "showertrig",
    "spintwintrig",
    "botrockettrig",
    "triggerfire",
    "triggerrockets",
    "seqtimer",
    "ezseqtimer",
    "mzseqtimer",
    "seqpoptimer",
    "seqgushtimer",
    "midfiretimer",
    "startfiretimer",
    "orangegushtimer",
    "popflashtimer",
    "timerfire",
];

/// Left in sight or not, drawn with calmer colours: the families, and these.
const CALMED: &[&str] = &["*fence*", "glass_tube*", "doublerailglass*"];

struct Names {
    /// The kind of each.
    all: HashMap<Rid, String>,
    families: HashMap<Rid, u8>,
    /// The fireworks' triggers and timers.
    firing: HashSet<Rid>,
    calmed: HashSet<Rid>,
}

impl Names {
    fn new(all: HashMap<Rid, String>) -> Names {
        let of = |what: &dyn Fn(&str) -> bool| -> HashSet<Rid> {
            all.iter()
                .filter(|(rid, name)| !metro_city(**rid) && what(name))
                .map(|(rid, _)| *rid)
                .collect()
        };
        let firing = of(&|n| any(FIREWORK_TRIGGERS, n));
        let calmed = of(&|n| family(n).is_some() || any(CALMED, n));
        let families = all
            .iter()
            .filter(|(rid, _)| !metro_city(**rid))
            .filter_map(|(rid, name)| Some((*rid, family(name)? as u8)))
            .collect();
        Names {
            all,
            families,
            firing,
            calmed,
        }
    }
}

static NAMES: OnceLock<Result<Names, String>> = OnceLock::new();

fn names() -> Option<&'static Names> {
    NAMES.get()?.as_ref().ok()
}

const WORLD: &str = "DATA/WORLDS/BAM.BIG";

/// The kinds of the mountain's instances, from the disc image (or its
/// extracted files).
fn read_names() -> Result<HashMap<Rid, String>, String> {
    let r = Archive::open().and_then(|mut a| {
        let names = a.file("bam.psm")?;
        let ids = a.file("bam.phm")?;
        parse(&names, &ids)
    });
    match &r {
        Ok(n) => eprintln!("[free solo] {} scenery names read", n.len()),
        Err(e) => eprintln!("[free solo] scenery names: {e}; nothing is hidden"),
    }
    r
}

enum Archive {
    File(std::fs::File),
    Disc(ssx3_core::iso::Disc, u32),
}

impl Archive {
    fn open() -> Result<Archive, String> {
        if let Some(dir) = ssx3_core::config::var_os("SSX3_DATA_DIR")
            && let Ok(f) = std::fs::File::open(PathBuf::from(dir).join(WORLD))
        {
            return Ok(Archive::File(f));
        }
        let path = ssx3_core::platform_paths::data_file_utf8(
            "SSX3_ISO",
            "SSX 3 (USA).iso",
            PathBuf::from("SSX 3 (USA).iso"),
        );
        let mut disc = ssx3_core::iso::Disc::open(&path).map_err(|e| format!("disc: {e}"))?;
        let entry = disc
            .find(WORLD)
            .ok_or_else(|| format!("{WORLD} is not on the disc"))?;
        Ok(Archive::Disc(disc, entry.sector))
    }

    fn read(&mut self, at: u64, size: usize) -> Result<Vec<u8>, String> {
        use std::io::{Read, Seek, SeekFrom};
        const SECTOR: u64 = ssx3_core::iso::SECTOR as u64;
        match self {
            Archive::File(f) => {
                let mut out = vec![0; size];
                f.seek(SeekFrom::Start(at))
                    .and_then(|_| f.read_exact(&mut out))
                    .map_err(|e| e.to_string())?;
                Ok(out)
            }
            Archive::Disc(d, first) => {
                let (skip, start) = ((at % SECTOR) as usize, (at / SECTOR) as u32);
                let sectors = (skip + size).div_ceil(SECTOR as usize) as u32;
                let data = d.read_vec(*first + start, sectors);
                data.get(skip..skip + size)
                    .map(<[u8]>::to_vec)
                    .ok_or_else(|| "short read".into())
            }
        }
    }

    /// The archive's file whose path ends with `name`.
    fn file(&mut self, name: &str) -> Result<Vec<u8>, String> {
        let dir = self.read(0, DIRECTORY)?;
        if !dir.starts_with(b"BIGF") {
            return Err(format!("{WORLD} is no archive this reads"));
        }
        let (at, size) = find(&dir, name).ok_or_else(|| format!("{name} is not in {WORLD}"))?;
        if size > LARGEST {
            return Err(format!("{name}: {size} bytes"));
        }
        self.read(at as u64, size as usize)
    }
}

/// Enough for the archive's five entries.
const DIRECTORY: usize = 2048;
/// Ten times what the two files take.
const LARGEST: u32 = 32 << 20;

/// Offset and size of the entry whose path ends with `name`.
fn find(dir: &[u8], name: &str) -> Option<(u32, u32)> {
    let be = |at: usize| Some(u32::from_be_bytes(dir.get(at..at + 4)?.try_into().ok()?));
    let mut at = 16;
    for _ in 0..be(8)? {
        let text = dir.get(at + 8..)?;
        let len = text.iter().position(|b| *b == 0)?;
        let path = String::from_utf8_lossy(&text[..len]).to_ascii_lowercase();
        if path.rsplit(['/', '\\']).next() == Some(name) {
            return Some((be(at)?, be(at + 4)?));
        }
        at += 8 + len + 1;
    }
    None
}

/// The section of the instances in both files.
const INSTANCES: u32 = 1;

/// The kinds of the instances by id: `psm` has the names, `phm` the ids, in
/// the same order. After 12 bytes (two magic words, the number of sections)
/// each section is its type (low byte) and size, its count, then its data.
fn parse(psm: &[u8], phm: &[u8]) -> Result<HashMap<Rid, String>, String> {
    let section = |d: &[u8], which: u32| -> Option<(usize, Vec<u8>)> {
        let word = |at: usize| Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?));
        let mut at = 12;
        for _ in 0..word(8)? {
            let (head, count) = (word(at)?, word(at + 4)?);
            let data = d.get(at + 8..at + 8 + (head >> 8) as usize)?;
            if head & 0xff == which {
                return Some((count as usize, data.to_vec()));
            }
            at += 8 + data.len();
        }
        None
    };
    let damaged = || String::from("the name files are not as expected");
    let (count, names) = section(psm, INSTANCES).ok_or_else(damaged)?;
    let (ids_count, ids) = section(phm, INSTANCES).ok_or_else(damaged)?;
    let names: Vec<&[u8]> = names.split(|b| *b == 0).take(count).collect();
    if count != ids_count || names.len() != count || ids.len() != 16 * count {
        return Err(damaged());
    }
    Ok(ids
        .chunks_exact(16)
        .zip(names)
        .map(|(id, name)| {
            let rid = u32::from_le_bytes([id[8], id[9], id[10], id[11]]);
            (rid, kind(&String::from_utf8_lossy(name)))
        })
        .collect())
}

// --- What is hidden now. ---

/// The families hidden in this frame, one bit each; none outside Free Solo.
static HIDDEN: AtomicU32 = AtomicU32::new(0);
const SOLID_TOO: u32 = 1 << 30;
const SOLID_SHOW: u32 = 1 << 29;
const SOLID_GATES: u32 = 1 << 28;
/// A challenge runs: its scripts are left alone.
const CHALLENGE: u32 = 1 << 27;
/// Free Solo is being played: what is drawn is noted for the overlay.
const PLAYING: u32 = 1 << 31;

/// The picks of the player (`free_solo.hide_names`), as ids.
static PICKED: Mutex<Picked> = Mutex::new(Picked {
    names: Vec::new(),
    ids: BTreeSet::new(),
});

struct Picked {
    names: Vec<String>,
    ids: BTreeSet<Rid>,
}

/// Where the camera is and looks.
#[derive(Clone, Copy, Default)]
pub struct Sight {
    pub eye: [f32; 3],
    pub forward: [f32; 3],
}

/// Set once a frame, before anything is drawn. `None`: not in Free Solo.
pub fn frame(now: Option<(&SceneryFamilies, &[String], bool, Sight)>) {
    let Some((families, picks, challenge, sight)) = now else {
        HIDDEN.store(0, Ordering::Relaxed);
        return;
    };
    let mut families = families.clone();
    let mut mask = PLAYING;
    for (i, f) in FAMILIES.iter().enumerate() {
        if *(f.switch)(&mut families) && !(f.guides && challenge) {
            mask |= 1 << i;
        }
    }
    if families.solid_too {
        mask |= SOLID_TOO;
    }
    if families.solid_show {
        mask |= SOLID_SHOW;
    }
    if families.solid_gates {
        mask |= SOLID_GATES;
    }
    if challenge {
        mask |= CHALLENGE;
    }
    HIDDEN.store(mask, Ordering::Relaxed);
    if let Some(names) = names() {
        let mut picked = lock(&PICKED);
        if picked.names != picks {
            picked.names = picks.to_vec();
            picked.ids = names
                .all
                .iter()
                .filter(|(rid, n)| !metro_city(**rid) && picks.contains(n))
                .map(|(rid, _)| *rid)
                .collect();
        }
    }
    let mut seen = lock(&SEEN);
    seen.last = std::mem::take(&mut seen.now);
    seen.sight = sight;
}

/// Whether the marks painted on the snow are hidden (`free_solo_marks.rs`).
pub(super) fn marks_hidden() -> bool {
    HIDDEN.load(Ordering::Relaxed) & 1 << MARKINGS != 0
}

/// Instance fields: its box, its sphere, its id and its collision shape.
const SPHERE: u32 = 0x50;
const ID: u32 = 0x78;
const SHAPE: u32 = 0x88;
const FLAGS_WORD: u32 = 8;
const MODEL_SHOWN: u32 = 4;
/// Hit by riders where it stands, or through its scripted object: without one
/// of them `Cell_CollideObject` 0x335b90 leaves the instance alone. (Every
/// instance has a shape.)
const COLLIDES: u32 = 0x20 | 0x40;

/// Solid ones close to the line of a descent, seen in game: a sign or a light
/// that riders may hit there stays in sight, whatever `solid_show` says.
const ON_THE_WAY: [Rid; 4] = [0x1212d, 0x2f62d, 0x2a12d, 0x5b620];

fn is_solid(shape: u32, flags: u32) -> bool {
    shape != 0 && flags & COLLIDES != 0
}

// A `MultiParticle`: how many instances, and the list of their ids.
const EFFECT_COUNT: u32 = 4;
const EFFECT_LIST: u32 = 0xc;

/// Whether the instance with this id is hidden; `solid`: riders hit it.
fn hidden(rid: Rid, solid: bool, mask: u32) -> bool {
    if metro_city(rid) {
        return false;
    }
    // (A pick is something the player has looked at, solid or not.)
    if lock(&PICKED).ids.contains(&rid) {
        return true;
    }
    let Some(n) = names() else {
        return false;
    };
    n.families.get(&rid).is_some_and(|f| {
        // (Solid neons may be ridden like rails; nobody reaches a blimp.)
        let flies = || n.all.get(&rid).is_some_and(|k| any(&["blimp*"], k));
        let although_solid = match FAMILIES[usize::from(*f)].solid {
            Solid::Air => PLAYING,
            Solid::Gates => SOLID_GATES,
            _ if ON_THE_WAY.contains(&rid) => SOLID_TOO,
            Solid::Show => SOLID_SHOW | SOLID_TOO,
            Solid::Stays if flies() => SOLID_SHOW | SOLID_TOO,
            Solid::Stays => SOLID_TOO,
        };
        mask & 1 << f != 0 && (!solid || mask & although_solid != 0)
    })
}

/// The drawer's decision, noted for the overlay. `shown`: the game draws a
/// model for it, so a solid one must stay in sight.
fn hides(c: &mut Cpu, instance: u32, shown: bool) -> bool {
    let mask = HIDDEN.load(Ordering::Relaxed);
    if mask == 0 || instance == 0 {
        return false;
    }
    let rid = c.bus.read32(instance + ID);
    let word = |c: &mut Cpu, at: u32| c.bus.read32(instance + at);
    let solid = shown && is_solid(word(c, SHAPE), word(c, FLAGS_WORD));
    let hidden = hidden(rid, solid, mask);
    let sphere = [0, 4, 8, 12].map(|i| f32::from_bits(c.bus.read32(instance + SPHERE + i)));
    lock(&SEEN).now.insert(
        rid,
        Seen {
            sphere,
            solid,
            hidden,
        },
    );
    hidden
}

static PREV_MODEL: Prev = Prev::new();
static PREV_OBJECT: Prev = Prev::new();
static PREV_FLAGS: Prev = Prev::new();
static PREV_SPRITES: Prev = Prev::new();
static PREV_CROWD: Prev = Prev::new();
static PREV_PARTICLES: Prev = Prev::new();

fn draw_model(c: &mut Cpu) {
    let instance = c.g[A1][0] as u32;
    if hides(c, instance, true) {
        skip(c);
    } else {
        calmly(c, instance, &PREV_MODEL);
    }
}

/// Draw what is left of the show in the calmer colours.
fn calmly(c: &mut Cpu, instance: u32, prev: &Prev) {
    let calm = HIDDEN.load(Ordering::Relaxed) != 0
        && instance != 0
        && names().is_some_and(|n| n.calmed.contains(&c.bus.read32(instance + ID)));
    if !calm {
        return prev.call(c);
    }
    let before = set_muted(true);
    prev.call(c);
    set_muted(before);
}

// --- What goes off as the rider passes. ---

static PREV_TRIGGER: Prev = Prev::new();
static PREV_SCRIPT_3: Prev = Prev::new();
static PREV_SCRIPT_5: Prev = Prev::new();

/// The instance of a trigger volume.
const VOLUME_TRIGGER: u32 = 0x50;

/// Whether the script of this instance stays asleep: the fireworks with their
/// sound, and the start of a challenge nobody can see. Neither writes
/// anything: the trigger is as if the rider had gone around it.
fn asleep(rid: Rid, mask: u32) -> bool {
    if mask == 0 || metro_city(rid) {
        return false;
    }
    let Some(n) = names() else {
        return false;
    };
    let on = |family: usize| mask & 1 << family != 0;
    let beam = n.families.get(&rid) == Some(&(BEAMS as u8));
    on(FIREWORKS) && n.firing.contains(&rid) || on(BEAMS) && beam && mask & CHALLENGE == 0
}

fn object_trigger(c: &mut Cpu) {
    let volume = c.g[A2][0] as u32;
    let instance = c.bus.read32(volume + VOLUME_TRIGGER);
    script(c, instance, &PREV_TRIGGER);
}

fn object_script_3(c: &mut Cpu) {
    script(c, c.g[A1][0] as u32, &PREV_SCRIPT_3);
}

fn object_script_5(c: &mut Cpu) {
    script(c, c.g[A1][0] as u32, &PREV_SCRIPT_5);
}

fn script(c: &mut Cpu, instance: u32, prev: &Prev) {
    let mask = HIDDEN.load(Ordering::Relaxed);
    if mask != 0 && instance != 0 && asleep(c.bus.read32(instance + ID), mask) {
        skip(c);
    } else {
        prev.call(c);
    }
}

/// A scripted object: its model and the particles it throws (fireworks).
fn object_render(c: &mut Cpu) {
    let object = c.g[A0][0] as u32;
    if HIDDEN.load(Ordering::Relaxed) != 0 {
        let instance = node_instance(c, object);
        // An emitter of particles has no model of its own.
        let shown = instance != 0 && c.bus.read32(instance + FLAGS_WORD) & MODEL_SHOWN != 0;
        if hides(c, instance, shown) {
            return skip(c);
        }
        return calmly(c, instance, &PREV_OBJECT);
    }
    PREV_OBJECT.call(c);
}

/// One effect thrown at a list of instances: for this call, the list only
/// has the ones in sight.
fn particles_emit(c: &mut Cpu) {
    let mask = HIDDEN.load(Ordering::Relaxed);
    if mask == 0 {
        return PREV_PARTICLES.call(c);
    }
    let effect = c.g[A0][0] as u32;
    // From here the count is in memory.
    c.release_object(effect);
    let count = c.bus.read32(effect + EFFECT_COUNT);
    let list = c.bus.read32(effect + EFFECT_LIST);
    let entries = (count as i32).max(0) as u32;
    let all: Vec<Rid> = (0..entries).map(|i| c.bus.read32(list + 4 * i)).collect();
    let kept: Vec<Rid> = all
        .iter()
        .copied()
        .filter(|rid| !hidden(*rid, false, mask))
        .collect();
    if kept.len() == all.len() {
        return PREV_PARTICLES.call(c);
    }
    if kept.is_empty() {
        return skip(c);
    }
    set_list(c, effect, list, &kept);
    PREV_PARTICLES.call(c);
    c.release_object(effect);
    set_list(c, effect, list, &all);
}

fn set_list(c: &mut Cpu, effect: u32, list: u32, rids: &[Rid]) {
    for (i, rid) in rids.iter().enumerate() {
        c.bus.write32(list + 4 * i as u32, *rid);
    }
    c.bus.write32(effect + EFFECT_COUNT, rids.len() as u32);
}

/// The cloths and the crowds are drawn by their own managers, all at once:
/// here Metro City is where the rider is.
fn whole(c: &mut Cpu, family: usize, prev: &Prev) {
    if HIDDEN.load(Ordering::Relaxed) & 1 << family != 0 && !in_metro_city(c) {
        skip(c);
    } else {
        prev.call(c);
    }
}

fn flags_render(c: &mut Cpu) {
    whole(c, FLAGS, &PREV_FLAGS);
}

fn crowd_sprites(c: &mut Cpu) {
    whole(c, CROWD, &PREV_SPRITES);
}

fn crowd_models(c: &mut Cpu) {
    whole(c, CROWD, &PREV_CROWD);
}

/// What is hidden has no sun shadow either.
fn casts_nothing(m: &dyn Mem, instance: u32) -> bool {
    let mask = HIDDEN.load(Ordering::Relaxed);
    let word = |at: u32| (m.qword(at & !15) >> ((at & 12) * 8)) as u32;
    let solid = is_solid(word(instance + SHAPE), word(instance + FLAGS_WORD));
    mask != 0 && hidden(word(instance + ID), solid, mask)
}

// --- The overlay's list. ---

struct Seen {
    sphere: [f32; 4],
    solid: bool,
    hidden: bool,
}

struct Drawn {
    now: BTreeMap<Rid, Seen>,
    last: BTreeMap<Rid, Seen>,
    sight: Sight,
}

static SEEN: Mutex<Drawn> = Mutex::new(Drawn {
    now: BTreeMap::new(),
    last: BTreeMap::new(),
    sight: Sight {
        eye: [0.0; 3],
        forward: [0.0; 3],
    },
});

/// One kind of thing in front of the camera.
#[derive(Clone, Debug, PartialEq)]
pub struct InView {
    pub name: String,
    pub metres: u32,
    pub solid: bool,
    pub hidden: bool,
}

const LISTED: usize = 14;

/// How far from the centre of the picture an object is (0: on it), and how
/// far from the eye. `None`: behind.
fn aim(sight: &Sight, s: [f32; 4]) -> Option<(f32, f32)> {
    let to: [f32; 3] = std::array::from_fn(|i| s[i] - sight.eye[i]);
    let along: f32 = (0..3).map(|i| to[i] * sight.forward[i]).sum();
    let far = to.iter().map(|v| v * v).sum::<f32>();
    let aside = (far - along * along).max(0.0).sqrt();
    (along > 0.0).then(|| ((aside / along).atan(), far.sqrt()))
}

fn in_view(seen: &BTreeMap<Rid, Seen>, sight: &Sight, names: &Names) -> Vec<InView> {
    let mut list: Vec<(f32, InView)> = seen
        .iter()
        .filter_map(|(rid, s)| {
            let (angle, far) = aim(sight, s.sphere)?;
            let view = InView {
                name: names.all.get(rid)?.clone(),
                metres: (far / 100.0) as u32,
                solid: s.solid,
                hidden: s.hidden,
            };
            Some((angle, view))
        })
        .collect();
    list.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut shown = BTreeSet::new();
    list.retain(|(_, v)| shown.insert(v.name.clone()));
    list.truncate(LISTED);
    list.into_iter().map(|(_, v)| v).collect()
}

/// The solid things of the families near here, hidden or still drawn.
fn solid_ones(seen: &BTreeMap<Rid, Seen>, names: &Names, hidden: bool) -> BTreeSet<String> {
    seen.iter()
        .filter(|(rid, s)| s.solid && s.hidden == hidden && names.families.contains_key(rid))
        .filter_map(|(rid, _)| names.all.get(rid).cloned())
        .collect()
}

pub fn ui(ui: &mut egui::Ui, families: &mut SceneryFamilies, picks: &mut Vec<String>) {
    ui.strong("Décor retiré");
    egui::Grid::new("families").num_columns(2).show(ui, |ui| {
        for (i, f) in FAMILIES.iter().enumerate() {
            ui.checkbox((f.switch)(families), f.label);
            if i % 2 == 1 {
                ui.end_row();
            }
        }
    });
    ui.label("Ce qui est solide laisse un obstacle invisible :");
    ui.checkbox(
        &mut families.solid_show,
        "Retirer quand même projecteurs, enseignes et panneaux",
    );
    ui.checkbox(
        &mut families.solid_gates,
        "Retirer quand même les portiques de départ",
    );
    ui.checkbox(&mut families.solid_too, "Retirer quand même tout le reste");
    let names = match NAMES.get() {
        None => {
            ui.weak("Lecture des noms du décor sur le disque...");
            return;
        }
        Some(Err(e)) => {
            ui.weak(format!("Noms du décor illisibles : {e}"));
            return;
        }
        Some(Ok(n)) => n,
    };
    let seen = lock(&SEEN);
    for (hidden, label) in [(false, "laissés visibles"), (true, "retirés")] {
        let solid = solid_ones(&seen.last, names, hidden);
        if !solid.is_empty() {
            let list: Vec<&str> = solid.iter().take(6).map(String::as_str).collect();
            ui.weak(format!("Solides, {label} ici : {}", list.join(", ")));
        }
    }
    ui.collapsing("Décor au centre de l'image", |ui| {
        for v in in_view(&seen.last, &seen.sight, names) {
            let mut on = picks.contains(&v.name);
            let solid = if v.solid { ", solide" } else { "" };
            let gone = if v.hidden { ", retiré" } else { "" };
            let text = format!("{} ({} m{solid}{gone})", v.name, v.metres);
            if ui.checkbox(&mut on, text).changed() {
                picks.retain(|n| *n != v.name);
                if on {
                    picks.push(v.name);
                }
            }
        }
        ui.weak("Cocher retire tous les objets de cette sorte, sauf à Metro City.");
    });
    if !picks.is_empty() && ui.button("Remettre les objets cochés").clicked() {
        picks.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssx3_engine::ssx3_plugin::reg::{RA, V0};
    use ssx3_game_base::difftest::{DATA, RA as BACK, fresh};

    #[test]
    fn a_kind_is_the_name_without_its_place() {
        for (name, want) in [
            ("mdl_ARA1_neontube_12", "neontube"),
            ("mdl_A_CRA3_searchlight_a_3_1", "searchlight_a"),
            ("mdl_DBC2_B_racegatebottoma_1", "racegatebottoma"),
            ("top_ERA5_LogA_04", "loga"),
            ("IP_obj_7_mdl_ABC1_EZseqPop_2", "ezseqpop"),
            ("flg_ARA1_flaga_9", "flg_flaga"),
            ("12_3", "12_3"),
        ] {
            assert_eq!(kind(name), want);
        }
    }

    #[test]
    fn families_take_the_show_and_leave_what_guides_or_lights() {
        let label = |name: &str| family(&kind(name)).map(|f| FAMILIES[f].label);
        assert_eq!(FAMILIES[FIREWORKS].label, "Feux d'artifice");
        assert_eq!(FAMILIES[BEAMS].label, "Colonnes lumineuses de défi");
        assert_eq!(FAMILIES[FLAGS].label, "Drapeaux et fanions");
        assert_eq!(FAMILIES[MARKINGS].label, "Flèches et marquages");
        assert!(FAMILIES[CROWD].label.starts_with("Public"));
        for (name, want) in [
            ("mdl_ARA1_neon_eb_3", Some("Néons")),
            (
                "mdl_ARA1_towerflash_1",
                Some("Projecteurs, lasers et flashs"),
            ),
            ("mdl_ARA1_loga_1", Some("Enseignes et écrans")),
            ("mdl_ERA5_crbillboard_1", Some("Enseignes et écrans")),
            ("mdl_ERA5_crbillboardb_1", Some("Enseignes et écrans")),
            ("mdl_ERA5_lightedbillboard_2", Some("Enseignes et écrans")),
            ("mdl_ERA5_crbillboardtrigger_1", None),
            ("mdl_ERA5_crbillboardemitter_1", None),
            ("mdl_ERA5_outbound_1", None),
            ("mdl_ERA5_eventrailaddboard_1", None),
            ("mdl_ERA5_con_bboard_group_1", None),
            (
                "mdl_DRA4_l_spotlight_1",
                Some("Projecteurs, lasers et flashs"),
            ),
            ("mdl_ARA1_logabin_1", None),
            ("flg_ARA1_racegatetopa", Some("Arches et portes")),
            ("mdl_EBC3_challenge2_gate_1", Some("Arches et portes")),
            ("flg_ARA1_streamera_4", Some("Drapeaux et fanions")),
            ("mdl_ARA1_Stlamps_1", None),
            ("mdl_ARA1_neontube_collision_1", None),
            ("mdl_ARA1_rail_3", None),
            ("mdl_DRA4_glass_tube_neonrim_1", None),
            ("mdl_ARA1_lodge_1", None),
            (
                "mdl_ARA1_startgate_mainmodules",
                Some("Portiques de départ"),
            ),
            ("mdl_ARA1_start_cp_sl_3", Some("Portiques de départ")),
            (
                "mdl_ARA1_start_bldg_jumbotron_1",
                Some("Enseignes et écrans"),
            ),
            ("mdl_ARA1_start_resetplane_1", None),
            ("mdl_ARA1_end_cp_sl_1", None),
            ("mdl_A_hubsign_post_1", Some("Panneaux de signalisation")),
            (
                "mdl_CRA3_shortcutbreak_1",
                Some("Panneaux de signalisation"),
            ),
            (
                "mdl_ARA1_bigchal_white_int_1",
                Some("Colonnes lumineuses de défi"),
            ),
            ("mdl_ARA1_collecta_1", None),
            ("mdl_ARA1_fencebuv_eb_1", None),
            ("mdl_ARA1_crashbag_end_build_1", None),
            ("mdl_ARA1_starbdlgglassdivid_sb_1", None),
            ("mdl_ARA1_spintwin_1", Some("Feux d'artifice")),
            ("mdl_ARA1_spintwintrig_1", None),
        ] {
            assert_eq!(label(name), want, "{name}");
        }
    }

    fn file(kinds: &[(u32, u32, Vec<u8>)]) -> Vec<u8> {
        let mut f = vec![0; 8];
        f.extend((kinds.len() as u32).to_le_bytes());
        for (kind, count, data) in kinds {
            f.extend(((data.len() as u32) << 8 | kind).to_le_bytes());
            f.extend(count.to_le_bytes());
            f.extend(data);
        }
        f
    }

    fn id(rid: u32) -> Vec<u8> {
        [7, 8, rid, 9]
            .iter()
            .flat_map(|w: &u32| w.to_le_bytes())
            .collect()
    }

    #[test]
    fn names_are_read_by_id_from_the_instances_only() {
        let psm = file(&[
            (0, 1, b"patch\0".to_vec()),
            (1, 2, b"mdl_ARA1_neontube_1\0mdl_BRA2_neontube_1\0".to_vec()),
        ]);
        let phm = file(&[(0, 1, id(0x108)), (1, 2, [id(0x7708), id(0x7710)].concat())]);
        let all = parse(&psm, &phm).unwrap();
        assert_eq!(all[&0x7708], "neontube");
        let names = Names::new(all);
        assert!(names.families.contains_key(&0x7708));
        assert!(!names.families.contains_key(&0x7710), "Metro City");
        assert!(metro_city(0x1230e) && !metro_city(0x1230f));
        assert!(parse(&psm, &phm[..phm.len() - 4]).is_err());
        assert!(parse(&[], &[]).is_err());
    }

    #[test]
    fn an_archive_entry_is_found_by_its_file_name() {
        let mut dir = b"BIGF\0\0\0\0\0\0\0\x02\0\0\0\0".to_vec();
        for (at, size, name) in [
            (64u32, 5u32, "data/worlds/bam.phm"),
            (80, 6, "data/worlds/BAM.psm"),
        ] {
            dir.extend(at.to_be_bytes());
            dir.extend(size.to_be_bytes());
            dir.extend(name.bytes().chain([0]));
        }
        assert_eq!(find(&dir, "bam.psm"), Some((80, 6)));
        assert_eq!(find(&dir, "other"), None);
    }

    fn ran(c: &mut Cpu) {
        c.g[V0][0] = 1;
        c.pc = c.g[RA][0] as u32;
    }

    /// Whether an instance is drawn.
    fn drawn(rid: Rid, solid: bool) -> bool {
        let instance = DATA + 0x1000;
        let mut c = fresh();
        c.bus.write32(instance + ID, rid);
        c.bus.write32(instance + SHAPE, DATA);
        c.bus
            .write32(instance + FLAGS_WORD, if solid { 0x20 } else { 0x1_0003 });
        c.g[A1][0] = instance as u64;
        c.g[RA][0] = BACK as u64;
        c.g[V0][0] = 0;
        draw_model(&mut c);
        assert_eq!(c.pc, BACK);
        c.g[V0][0] == 1
    }

    /// Whether the script of a trigger runs when a rider goes through.
    fn runs(rid: Rid) -> bool {
        PREV_TRIGGER.set_for_host(ran);
        let (volume, instance) = (DATA + 0x3000, DATA + 0x1000);
        let mut c = fresh();
        c.bus.write32(volume + VOLUME_TRIGGER, instance);
        c.bus.write32(instance + ID, rid);
        c.g[A2][0] = volume as u64;
        c.g[RA][0] = BACK as u64;
        c.g[V0][0] = 0;
        object_trigger(&mut c);
        assert_eq!(c.pc, BACK);
        c.g[V0][0] == 1
    }

    /// Whether an instance is drawn in the calmer colours.
    fn muted(rid: Rid) -> bool {
        fn look(c: &mut Cpu) {
            let on = set_muted(false);
            set_muted(on);
            c.g[V0][0] = on as u64;
            c.pc = c.g[RA][0] as u32;
        }
        static LOOK: Prev = Prev::new();
        LOOK.set_for_host(look);
        let instance = DATA + 0x1000;
        let mut c = fresh();
        c.bus.write32(instance + ID, rid);
        c.g[RA][0] = BACK as u64;
        calmly(&mut c, instance, &LOOK);
        assert!(!set_muted(false), "only for that one");
        c.g[V0][0] == 1
    }

    const EFFECT: u32 = DATA + 0x1000;
    const LIST: u32 = DATA + 0x2000;

    /// What an effect sees of its list; the list is whole again afterwards.
    fn emitted(rids: &[Rid]) -> Vec<Rid> {
        static SAW: Mutex<Vec<Rid>> = Mutex::new(Vec::new());
        fn emit(c: &mut Cpu) {
            *lock(&SAW) = (0..c.bus.read32(EFFECT + EFFECT_COUNT))
                .map(|i| c.bus.read32(LIST + 4 * i))
                .collect();
            ran(c);
        }
        PREV_PARTICLES.set_for_host(emit);
        lock(&SAW).clear();
        let mut c = fresh();
        c.bus.write32(EFFECT + EFFECT_COUNT, rids.len() as u32);
        c.bus.write32(EFFECT + EFFECT_LIST, LIST);
        let list = |i: usize| LIST + 4 * i as u32;
        for (i, rid) in rids.iter().enumerate() {
            c.bus.write32(list(i), *rid);
        }
        c.g[A0][0] = EFFECT as u64;
        particles_emit(&mut c);
        assert_eq!(c.bus.read32(EFFECT + EFFECT_COUNT), rids.len() as u32);
        for (i, rid) in rids.iter().enumerate() {
            assert_eq!(c.bus.read32(list(i)), *rid);
        }
        lock(&SAW).clone()
    }

    /// Whether a solid scripted object is rendered.
    fn thrown(rid: Rid, flags: u32) -> bool {
        let instance = DATA + 0x1000;
        let mut c = fresh();
        c.bus.write32(instance + ID, rid);
        c.bus.write32(instance + SHAPE, DATA);
        c.bus.write32(instance + FLAGS_WORD, flags | 0x40);
        let shown = flags & MODEL_SHOWN != 0;
        !hides(&mut c, instance, shown)
    }

    /// (One test: the frame's state is the process's.)
    #[test]
    fn scenery_goes_and_comes_back() {
        PREV_MODEL.set_for_host(ran);
        let named = [
            (0x108, "neontube"),
            (0x110, "neontube"),
            (0x208, "checkpoint_a"),
            (0x308, "hut"),
            (0x310, "hut"),
            (0x408, "billboard_a"),
            (0x1212d, "animbillboard_a"),
            (0x508, "blimp_a"),
            (0x608, "startgate_mainmodules"),
            (0x708, "bigchal_red_int"),
            (0x808, "seqtrig"),
            (0x810, "seqtrig"),
            (0x908, "fenceb"),
        ];
        let all = named.map(|(rid, n)| (rid, n.to_string())).into();
        assert!(NAMES.set(Ok(Names::new(all))).is_ok());
        let on = SceneryFamilies::default();
        let play = |f: &SceneryFamilies, picks: &[String], challenge: bool| {
            frame(Some((f, picks, challenge, Sight::default())));
        };
        play(&on, &[], false);
        assert!(!drawn(0x108, false));
        assert!(drawn(0x108, true), "a solid neon may be a rail");
        assert!(!drawn(0x408, true), "solid, but only for show");
        assert!(drawn(0x1212d, true), "on the way");
        assert!(!drawn(0x508, true), "out of reach");
        assert!(drawn(0x208, true), "solid: stays in sight");
        assert!(drawn(0x608, true) && !drawn(0x608, false));
        assert!(!drawn(0x708, true), "light stops nobody");
        assert!(!runs(0x808), "no fireworks");
        assert!(!runs(0x708), "no challenge nobody sees");
        assert!(runs(0x810) && runs(0x308) && runs(0x180));
        assert!(muted(0x908) && !muted(0x308) && !muted(0x110));
        assert!(drawn(0x110, false), "Metro City");
        assert!(!drawn(0x208, false));
        assert!(drawn(0x308, false));
        assert!(drawn(0x180, false), "made by the game: no name");
        assert_eq!(emitted(&[0x108, 0x110, 0x308]), [0x110, 0x308]);
        assert!(emitted(&[0x108]).is_empty());
        assert!(!thrown(0x208, 0), "nothing to see: an emitter");
        assert!(thrown(0x208, MODEL_SHOWN), "solid: stays in sight");
        let shy = SceneryFamilies {
            solid_show: false,
            ..on.clone()
        };
        play(&shy, &[], false);
        assert!(drawn(0x408, true) && !drawn(0x408, false));
        play(&on, &[], true);
        assert!(!drawn(0x108, false));
        assert!(drawn(0x208, false), "a challenge keeps its gates");
        assert!(runs(0x708) && !runs(0x808), "and its scripts");
        let solid = SceneryFamilies {
            solid_too: true,
            solid_gates: true,
            fireworks: false,
            neons: true,
            arches: false,
            ..on.clone()
        };
        play(&solid, &["hut".into()], false);
        assert!(!drawn(0x108, true) && !drawn(0x608, true));
        assert!(runs(0x808), "switched off");
        assert!(drawn(0x208, false), "switched off");
        assert!(!drawn(0x308, true), "picked by the player");
        assert!(drawn(0x310, true), "Metro City");
        frame(None);
        assert!(drawn(0x108, false) && drawn(0x308, false));
        assert!(runs(0x808) && runs(0x708) && !muted(0x908));
    }

    #[test]
    fn the_list_starts_at_the_centre_of_the_picture() {
        let all = [(1, "far".into()), (2, "aside".into()), (3, "behind".into())].into();
        let names = Names::new(all);
        let seen = |x: f32, y: f32| Seen {
            sphere: [x, y, 0.0, 1.0],
            solid: false,
            hidden: false,
        };
        let near = [
            (1, seen(5000.0, 0.0)),
            (2, seen(1000.0, 1000.0)),
            (3, seen(-100.0, 0.0)),
        ];
        let sight = Sight {
            eye: [0.0; 3],
            forward: [1.0, 0.0, 0.0],
        };
        let list = in_view(&near.into(), &sight, &names);
        let list: Vec<_> = list.iter().map(|v| (v.name.as_str(), v.metres)).collect();
        assert_eq!(list, [("far", 50), ("aside", 14)]);
    }
}
