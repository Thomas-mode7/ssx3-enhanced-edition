// SPDX-License-Identifier: MIT
//! Keeps the far plane where the game's visible set has room for what it shows.
//!
//! `Nash_GatherVisible` walks the world's octree and files the cells in view,
//! then their items, in lists of a fixed size that it never checks. A far plane
//! moved back can bring more cells than fit: the 513th writes over the count of
//! the next list, and the game then goes through millions of entries (Snow Jam
//! at `z_far` x4: 586 cells, three frames a minute).
//!
//! So before the game gathers, the same walk is done here, only counting, and
//! the far plane of this gathering is brought nearer until all fits. The image
//! keeps the far plane asked for: only what is gathered for it changes. The
//! game's own distance is the floor, where nothing differs from the original.

use ssx3_engine::ssx3_plugin::Cpu;
use ssx3_game_base::nash::{NashRoot, read_cell, read_hash};

pub type Matrix = [[f32; 4]; 4];

/// The box of a cell, in cell sizes from its corner: the tree is loose.
const MARGIN_LO: u32 = 0x0044_2130;
const MARGIN_HI: u32 = 0x0044_2140;
/// The walk does not go below the cells of this level.
const LAST_LEVEL: i32 = 11;
/// An effect's kind, and the two kinds that are filed.
const KIND: u32 = 8;
const EMITTER: u32 = 7;
const LIGHT: u32 = 8;

/// Occupation to stay under. The rest is for rounding: the game's vector unit
/// may judge a cell that just touches the view otherwise.
const FULL: f32 = 0.97;
/// Above this the far plane stays where it is, so that it does not swing.
const NEARLY_FULL: f32 = 0.9;

/// What a gathering would file, at most (what a hill hides is counted too).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Tally {
    /// In cells wholly in view, and in cells across its edge.
    whole: Filed,
    partial: Filed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Filed {
    cells: u32,
    instances: u32,
    patches: u32,
    emitters: u32,
    lights: u32,
}

impl Tally {
    /// The fullest list, 1 being full. The capacities are the gaps between the
    /// lists in the visible set. An item of a cell across the edge goes to the
    /// "whole" or to the "clipped" list: it is counted in both.
    fn fill(&self) -> f32 {
        let (w, p) = (&self.whole, &self.partial);
        [
            (w.cells, 512),
            (p.cells, 512),
            (w.instances + p.instances, 2048),
            (p.instances, 1024),
            (w.patches + p.patches, 2048),
            (p.patches, 512),
            (w.emitters + p.emitters, 128),
            (p.emitters, 64),
            (w.lights + p.lights, 256),
        ]
        .into_iter()
        .map(|(n, room)| n as f32 / room as f32)
        .fold(0.0, f32::max)
    }
}

/// Where the box `lo`..`hi` is: `None` outside the view, else whether it is
/// wholly inside (the game's test: all corners beyond one plane, or none).
fn in_view(m: &Matrix, lo: [f32; 3], hi: [f32; 3]) -> Option<bool> {
    let (mut any, mut all) = (0u8, 0x3fu8);
    for corner in 0..8 {
        let at = |i: usize| if corner >> i & 1 == 0 { lo[i] } else { hi[i] };
        let p: [f32; 4] =
            std::array::from_fn(|l| m[0][l] * at(0) + m[1][l] * at(1) + m[2][l] * at(2) + m[3][l]);
        let bits = (0..3).fold(0, |bits, l| {
            let beyond = p[l].abs() > p[3].abs();
            let side = if p[l].is_sign_negative() { 2 } else { 1 };
            bits | (if beyond { side } else { 0 }) << (2 * l)
        });
        any |= bits;
        all &= bits;
    }
    (all == 0).then_some(any == 0)
}

/// Go through a list of items linked by their first word.
fn each_item(c: &mut Cpu, mut item: u32, mut f: impl FnMut(&mut Cpu, u32)) {
    while item != 0 {
        f(c, item);
        item = c.bus.read32(item);
    }
}

/// Count what the game would gather from the tree at `roots` with the view `m`.
/// Stops as soon as a list is too full.
fn tally(c: &mut Cpu, roots: u32, m: &Matrix) -> Tally {
    let mut margin = |at: u32| -> [f32; 3] {
        std::array::from_fn(|i| f32::from_bits(c.bus.read32(at + 4 * i as u32)))
    };
    let (lo, hi) = (margin(MARGIN_LO), margin(MARGIN_HI));
    let roots: [NashRoot; 8] = read_hash(c, roots, |h| h.roots);
    let mut walk: Vec<(u32, i32, [i32; 3], bool)> = roots
        .iter()
        .filter(|r| r.cell != 0)
        .map(|r| (r.cell, r.level, r.xyz, false))
        .collect();
    let mut t = Tally::default();
    while let Some((cell, level, xyz, inside)) = walk.pop() {
        let size = (level as f32).exp2();
        let corner = |margin: [f32; 3]| std::array::from_fn(|i| (xyz[i] as f32 + margin[i]) * size);
        let inside = inside
            || match in_view(m, corner(lo), corner(hi)) {
                None => continue,
                Some(inside) => inside,
            };
        let (children, lists) = read_cell(c, cell, |n| (n.children, n.lists));
        let filed = if inside { &mut t.whole } else { &mut t.partial };
        filed.cells += 1;
        each_item(c, lists[0], |_, _| filed.instances += 1);
        each_item(c, lists[1], |_, _| filed.patches += 1);
        each_item(c, lists[2], |c, item| {
            match c.bus.read32(item.wrapping_add(KIND)) {
                EMITTER => filed.emitters += 1,
                LIGHT => filed.lights += 1,
                _ => (),
            }
        });
        if t.fill() > FULL {
            break;
        }
        if level != LAST_LEVEL {
            for (k, child) in children.into_iter().enumerate() {
                if child != 0 {
                    let xyz = std::array::from_fn(|i| xyz[i] << 1 | (k as i32 >> (2 - i)) & 1);
                    walk.push((child, level - 1, xyz, inside));
                }
            }
        }
    }
    t
}

/// The matrix `m` (world to clip) with its far plane at `far`: the depth column
/// follows from the last one, the distance in front of the camera.
fn with_far(m: &Matrix, near: f32, far: f32) -> Matrix {
    let scale = (far + near) / (far - near);
    let mut m = *m;
    for row in &mut m {
        row[2] = row[3] * scale;
    }
    m[3][2] -= 2.0 * far * near / (far - near);
    m
}

/// Whether the depth column of `m` is the one of these planes.
fn has_planes(m: &Matrix, near: f32, far: f32) -> bool {
    let own = with_far(m, near, far);
    (0..4).all(|i| (m[i][2] - own[i][2]).abs() <= 1e-3 * (1.0 + m[i][3].abs()))
}

/// The largest factor up to `wanted` whose `fill` has room, near the `last`
/// one: at once down, slowly up, and still when the lists are nearly full.
/// 1 (the game's own distance) when none has.
fn settle(last: f32, wanted: f32, mut fill: impl FnMut(f32) -> f32) -> f32 {
    let mut k = last.min(wanted);
    let mut full = fill(k);
    if full < NEARLY_FULL && k < wanted {
        let up = (k * 1.02).min(wanted);
        if fill(up) <= FULL {
            return up;
        }
        return k;
    }
    while full > FULL {
        k *= 0.95;
        if k <= 1.0 {
            return 1.0;
        }
        full = fill(k);
    }
    k
}

/// Whether what `m` shows fits in the lists as it is.
pub fn fits(c: &mut Cpu, roots: u32, m: &Matrix) -> bool {
    tally(c, roots, m).fill() <= FULL
}

/// The matrix to gather with so that all fits, and the factor it took. `m` has
/// its far plane at `far`, the game's own is at `own`; `last` is the factor of
/// the frame before. `None`: `m` is not a view with these planes.
pub fn fit(
    c: &mut Cpu,
    roots: u32,
    m: &Matrix,
    [near, own, far]: [f32; 3],
    last: f32,
) -> Option<(Matrix, f32)> {
    if !(near > 0.0 && near < own && own < far && has_planes(m, near, far)) {
        return None;
    }
    let k = settle(last.max(1.0), far / own, |k| {
        tally(c, roots, &with_far(m, near, own * k)).fill()
    });
    Some((with_far(m, near, own * k), k))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use ssx3_game_base::difftest::{DATA, fresh};

    pub const ROOTS: u32 = DATA + 0x1000;
    const CELLS: u32 = DATA + 0x10000;
    pub const NEAR: f32 = 1.0;
    pub const OWN: f32 = 30000.0;

    /// A camera at the origin that looks along z, 90 degrees wide.
    pub fn view(far: f32) -> Matrix {
        let m = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, 0.0],
        ];
        with_far(&m, NEAR, far)
    }

    /// A full tree of cells down to `last` in front of the camera, one
    /// instance and one light in each cell of that level.
    pub fn world(last: i32) -> Box<Cpu> {
        let mut c = fresh();
        for i in 0..3 {
            c.bus.write32(MARGIN_LO + 4 * i, (-0.5f32).to_bits());
            c.bus.write32(MARGIN_HI + 4 * i, 1.5f32.to_bits());
        }
        let mut free = CELLS;
        let mut take = |size: u32| {
            free += size;
            free - size
        };
        let root = take(0x2c);
        c.bus.write32(ROOTS, 17);
        c.bus.write32(ROOTS + 0x10, root);
        let mut level = vec![root];
        for _ in last..17 {
            let mut next = Vec::new();
            for cell in level {
                for child in 0..8 {
                    let at = take(0x2c);
                    c.bus.write32(cell + 4 * child, at);
                    next.push(at);
                }
            }
            level = next;
        }
        for cell in level {
            c.bus.write32(cell + 0x20, take(0x10));
            let light = take(0x10);
            c.bus.write32(light + KIND, LIGHT);
            c.bus.write32(cell + 0x28, light);
        }
        c
    }

    fn cells(c: &mut Cpu, m: &Matrix) -> (u32, u32) {
        let t = tally(c, ROOTS, m);
        (t.whole.cells, t.partial.cells)
    }

    #[test]
    fn a_box_is_out_across_or_in() {
        let m = view(100.0);
        let at = |z: f32| in_view(&m, [-1.0, -1.0, z], [1.0, 1.0, z + 2.0]);
        assert_eq!(at(-10.0), None);
        assert_eq!(at(0.0), Some(false));
        assert_eq!(at(50.0), Some(true));
        assert_eq!(at(99.0), Some(false));
        assert_eq!(at(101.0), None);
    }

    #[test]
    fn a_nearer_far_plane_is_the_matrix_of_that_plane() {
        assert!(has_planes(&view(120000.0), NEAR, 120000.0));
        assert!(!has_planes(&view(500.0), NEAR, 100.0));
        let back = with_far(&view(120000.0), NEAR, 30000.0);
        for (row, own) in back.iter().zip(&view(30000.0)) {
            for (a, b) in row.iter().zip(own) {
                assert!((a - b).abs() < 1e-3, "{a} {b}");
            }
        }
    }

    /// Whatever is asked for, up to the sliders' 10x, no list is ever full,
    /// and the view still reaches as far as there is room.
    #[test]
    fn no_list_overflows_at_any_distance() {
        let mut c = world(13);
        let far = view(OWN * 10.0);
        assert!(!fits(&mut c, ROOTS, &far), "the scene must be too much");
        for wanted in [1.5, 4.0, 10.0] {
            let planes = [NEAR, OWN, OWN * wanted];
            let mut last = wanted;
            for _ in 0..200 {
                let (m, k) = fit(&mut c, ROOTS, &view(planes[2]), planes, last).unwrap();
                let (whole, partial) = cells(&mut c, &m);
                assert!(k == 1.0 || fits(&mut c, ROOTS, &m), "{wanted}: {k}");
                assert!(whole < 512 && partial < 512, "{wanted}: {whole} {partial}");
                assert!((1.0..=wanted).contains(&k));
                last = k;
            }
            let more = with_far(&far, NEAR, OWN * (last * 1.25).min(wanted));
            assert!(last == wanted || tally(&mut c, ROOTS, &more).fill() > NEARLY_FULL);
        }
    }

    #[test]
    fn a_light_world_keeps_the_whole_distance() {
        let mut c = world(16);
        let planes = [NEAR, OWN, OWN * 4.0];
        let (m, k) = fit(&mut c, ROOTS, &view(OWN * 4.0), planes, 4.0).unwrap();
        assert_eq!((m, k), (view(OWN * 4.0), 4.0));
    }

    #[test]
    fn another_matrix_is_not_touched() {
        let mut c = world(16);
        let planes = [NEAR, OWN, OWN * 4.0];
        assert!(fit(&mut c, ROOTS, &view(500.0), planes, 4.0).is_none());
    }

    #[test]
    fn the_distance_goes_down_at_once_up_slowly_and_rests() {
        // Occupation in proportion to the distance, full at 2.
        let fill = |k: f32| k / 2.0;
        let down = settle(4.0, 4.0, fill);
        assert!(fill(down) <= FULL && down > 1.8, "{down}");
        assert_eq!(settle(down, 4.0, fill), down, "it rests");
        let mut k = 1.0;
        for _ in 0..200 {
            k = settle(k, 4.0, fill);
        }
        assert!((1.75..1.95).contains(&k), "{k}");
        assert_eq!(settle(3.0, 4.0, |_| 5.0), 1.0, "never below the game's own");
    }

    #[test]
    fn every_list_counts() {
        let of = |f: fn(&mut Tally)| {
            let mut t = Tally::default();
            f(&mut t);
            t.fill()
        };
        assert_eq!(of(|t| t.whole.cells = 512), 1.0);
        assert_eq!(of(|t| t.partial.cells = 512), 1.0);
        assert_eq!(of(|t| t.whole.instances = 2048), 1.0);
        assert_eq!(of(|t| t.partial.instances = 1024), 1.0);
        assert_eq!(of(|t| t.whole.patches = 2048), 1.0);
        assert_eq!(of(|t| t.partial.patches = 512), 1.0);
        assert_eq!(of(|t| t.whole.emitters = 128), 1.0);
        assert_eq!(of(|t| t.partial.emitters = 64), 1.0);
        assert_eq!(of(|t| t.whole.lights = 256), 1.0);
    }
}
