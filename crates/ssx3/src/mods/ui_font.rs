// SPDX-License-Identifier: MIT
//! The game's fonts redrawn from a vector font (`ui_hd.rs`). A game font is
//! one texture holding every glyph; the new texture has the same layout,
//! larger, so the game still places and spaces the text itself.
//!
//! Each letter is drawn inside the box its original fills, at the weight
//! that gives the font as much ink as the original. A glyph the vector font
//! does not draw alike (button pictures, symbols) keeps its own shape.
//!
//! The vector font is Orbitron, by The Orbitron Project Authors, under the
//! SIL Open Font License (`assets/fonts/Orbitron-OFL.txt`).

use skrifa::instance::{Location, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};

const FONT: &[u8] = include_bytes!("../../assets/fonts/Orbitron.ttf");
/// The font's weights.
const WEIGHTS: std::ops::RangeInclusive<u32> = 400..=900;
/// How alike a letter and its original must be (shared ink over all ink).
const ALIKE: f32 = 0.5;

/// A glyph of a game font: its code and its box in the texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyph {
    pub code: u16,
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

type Point = (f32, f32);

/// Closed outlines as line segments, y down.
#[derive(Default)]
struct Outline {
    segments: Vec<(Point, Point)>,
    start: Point,
    at: Point,
}

impl Outline {
    fn line(&mut self, to: Point) {
        self.segments.push((self.at, to));
        self.at = to;
    }

    fn curve(&mut self, f: impl Fn(f32) -> Point) {
        for i in 1..=12 {
            self.line(f(i as f32 / 12.0));
        }
    }

    /// Left, top, right, bottom.
    fn bounds(&self) -> Option<[f32; 4]> {
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (p, _) in &self.segments {
            b = [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)];
        }
        (b[2] > b[0] && b[3] > b[1]).then_some(b)
    }

    /// Coverage in a `w` x `h` image, the bounds stretched to `to`.
    fn fill(&self, w: usize, h: usize, to: [f32; 4]) -> Vec<f32> {
        const LINES: usize = 4;
        let mut out = vec![0.0; w * h];
        let Some(b) = self.bounds() else { return out };
        let (kx, ky) = (
            (to[2] - to[0]) / (b[2] - b[0]),
            (to[3] - to[1]) / (b[3] - b[1]),
        );
        let place = |p: Point| (to[0] + (p.0 - b[0]) * kx, to[1] + (p.1 - b[1]) * ky);
        let segments: Vec<(Point, Point)> = self
            .segments
            .iter()
            .map(|s| (place(s.0), place(s.1)))
            .collect();
        let mut hits: Vec<(f32, i32)> = Vec::new();
        for line in 0..h * LINES {
            let y = (line as f32 + 0.5) / LINES as f32;
            hits.clear();
            for &(a, c) in &segments {
                if (a.1 <= y) != (c.1 <= y) {
                    let x = a.0 + (y - a.1) / (c.1 - a.1) * (c.0 - a.0);
                    hits.push((x, if a.1 < c.1 { 1 } else { -1 }));
                }
            }
            hits.sort_by(|a, b| a.0.total_cmp(&b.0));
            let row = &mut out[line / LINES * w..][..w];
            let mut winding = 0;
            for pair in hits.windows(2) {
                winding += pair[0].1;
                if winding != 0 {
                    let (l, r) = (pair[0].0.max(0.0), pair[1].0.min(w as f32));
                    for (x, v) in row.iter_mut().enumerate().skip(l as usize) {
                        let part = r.min(x as f32 + 1.0) - l.max(x as f32);
                        if part <= 0.0 {
                            break;
                        }
                        *v += part / LINES as f32;
                    }
                }
            }
        }
        out
    }
}

impl OutlinePen for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = (x, -y);
        self.at = self.start;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.line((x, -y));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (a, c, b) = (self.at, (cx, -cy), (x, -y));
        self.curve(|t| {
            let (p, q, r) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            (p * a.0 + q * c.0 + r * b.0, p * a.1 + q * c.1 + r * b.1)
        });
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, c, d, b) = (self.at, (x1, -y1), (x2, -y2), (x, -y));
        self.curve(|t| {
            let u = 1.0 - t;
            let (p, q, r, s) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            (
                p * a.0 + q * c.0 + r * d.0 + s * b.0,
                p * a.1 + q * c.1 + r * d.1 + s * b.1,
            )
        });
    }
    fn close(&mut self) {
        self.line(self.start);
    }
}

fn outline(font: &FontRef<'_>, id: GlyphId, weight: u32) -> Option<Outline> {
    let location: Location = font.axes().location([("wght", weight as f32)]);
    let mut o = Outline::default();
    font.outline_glyphs()
        .get(id)?
        .draw(DrawSettings::unhinted(Size::unscaled(), &location), &mut o)
        .ok()?;
    o.bounds().is_some().then_some(o)
}

/// The character the vector font draws for a code: Latin-1, as the game
/// uses it. Orbitron strikes its zero through, the game does not.
fn character(code: u16) -> Option<char> {
    match code {
        0x30 => Some('O'),
        0x21..=0x7e | 0xa1..=0xff if code != 0xac => char::from_u32(code as u32),
        _ => None,
    }
}

/// The box of a glyph's ink in texels, partly covered edges counting for
/// their part.
fn ink_box(cover: &[f32], w: usize, h: usize) -> Option<[f32; 4]> {
    let column = |x: usize| (0..h).map(|y| cover[y * w + x]).fold(0.0, f32::max);
    let row = |y: usize| {
        cover[y * w..(y + 1) * w]
            .iter()
            .copied()
            .fold(0.0, f32::max)
    };
    let side = |n: usize, peak: &dyn Fn(usize) -> f32| {
        let first = (0..n).find(|&i| peak(i) > 0.08)?;
        let last = (0..n).rfind(|&i| peak(i) > 0.08)?;
        let (a, b) = (
            (first + 1) as f32 - peak(first).min(1.0),
            last as f32 + peak(last).min(1.0),
        );
        (b - a > 0.5).then_some((a, b))
    };
    let (l, r) = side(w, &column)?;
    let (t, b) = side(h, &row)?;
    Some([l, t, r, b])
}

/// `large` (`k` times larger) back at the original size.
fn reduce(large: &[f32], w: usize, h: usize, k: usize) -> Vec<f32> {
    let mut out = vec![0.0; w * h];
    for (i, v) in large.iter().enumerate() {
        out[i / (w * k) / k * w + i % (w * k) / k] += v / (k * k) as f32;
    }
    out
}

fn alike(a: &[f32], b: &[f32]) -> f32 {
    let (mut shared, mut all) = (0.0, 0.0);
    for (a, b) in a.iter().zip(b) {
        shared += a.min(*b);
        all += a.max(*b);
    }
    if all > 0.0 { shared / all } else { 0.0 }
}

struct Letter {
    glyph: Glyph,
    id: GlyphId,
    cover: Vec<f32>,
    ink: [f32; 4],
}

impl Letter {
    fn draw(&self, font: &FontRef<'_>, weight: u32, k: usize) -> Option<Vec<f32>> {
        let to = self.ink.map(|v| v * k as f32);
        let o = outline(font, self.id, weight)?;
        Some(o.fill(self.glyph.w * k, self.glyph.h * k, to))
    }
}

/// Redraw in `large` (the font's coverage, `k` times larger than `cover`,
/// `w` texels wide) every glyph the vector font draws alike. Returns how
/// many, and the weight used.
pub fn redraw(
    cover: &[f32],
    w: usize,
    large: &mut [f32],
    k: usize,
    glyphs: &[Glyph],
) -> (usize, u32) {
    let Ok(font) = FontRef::new(FONT) else {
        return (0, 0);
    };
    let h = cover.len() / w;
    let letters: Vec<Letter> = glyphs
        .iter()
        .filter(|g| g.w > 0 && g.h > 0 && g.x + g.w <= w && g.y + g.h <= h)
        .filter_map(|&glyph| {
            let id = font.charmap().map(character(glyph.code)?)?;
            let cover: Vec<f32> = (glyph.y..glyph.y + glyph.h)
                .flat_map(|y| &cover[y * w + glyph.x..][..glyph.w])
                .copied()
                .collect();
            let ink = ink_box(&cover, glyph.w, glyph.h)?;
            Some(Letter {
                glyph,
                id,
                cover,
                ink,
            })
        })
        .collect();
    // The weight with the ink of the original letters.
    let ink = |weight: u32| -> f32 {
        let plain = letters.iter().filter(|l| l.glyph.code < 0x7f);
        plain
            .filter_map(|l| l.draw(&font, weight, 2))
            .map(|c| c.iter().sum::<f32>() / 4.0)
            .sum()
    };
    let wanted: f32 = letters
        .iter()
        .filter(|l| l.glyph.code < 0x7f)
        .flat_map(|l| &l.cover)
        .sum();
    let (mut low, mut high) = (*WEIGHTS.start(), *WEIGHTS.end());
    while high - low > 25 {
        let middle = (low + high) / 2;
        if ink(middle) < wanted {
            low = middle;
        } else {
            high = middle;
        }
    }
    let weight = (low + high) / 2;
    let mut drawn = 0;
    for l in &letters {
        let g = l.glyph;
        let Some(new) = l.draw(&font, weight, k) else {
            continue;
        };
        if alike(&l.cover, &reduce(&new, g.w, g.h, k)) < ALIKE {
            continue;
        }
        for (y, row) in new.chunks(g.w * k).enumerate() {
            large[(g.y * k + y) * w * k + g.x * k..][..g.w * k].copy_from_slice(row);
        }
        drawn += 1;
    }
    (drawn, weight)
}

#[cfg(test)]
pub mod tests {
    use super::super::ui_image::sharpen;
    use super::*;

    /// A font texture made of the vector font itself at `size` texels per
    /// em, as a stand-in for the game's: 16 cells a row. Returns coverage,
    /// width and glyphs.
    pub fn sheet(size: usize, weight: u32, codes: &[u16]) -> (Vec<f32>, usize, Vec<Glyph>) {
        let font = FontRef::new(FONT).unwrap();
        let (cw, ch) = (size + 4, size + 4);
        let w = 16 * cw;
        let mut cover = vec![0.0; w * ch * codes.len().div_ceil(16)];
        let mut glyphs = Vec::new();
        for (i, &code) in codes.iter().enumerate() {
            let id = font.charmap().map(character(code).unwrap()).unwrap();
            let o = outline(&font, id, weight).unwrap();
            let b = o.bounds().unwrap();
            let s = size as f32 / 1000.0;
            // Off the texel grid, as a real font's.
            let to = [1.3, 1.6, 1.3 + (b[2] - b[0]) * s, 1.6 + (b[3] - b[1]) * s];
            let g = Glyph {
                code,
                x: i % 16 * cw,
                y: i / 16 * ch,
                w: (to[2].ceil() as usize + 1).min(cw),
                h: (to[3].ceil() as usize + 1).min(ch),
            };
            for (y, row) in o.fill(g.w, g.h, to).chunks(g.w).enumerate() {
                cover[(g.y + y) * w + g.x..][..g.w].copy_from_slice(row);
            }
            glyphs.push(g);
        }
        (cover, w, glyphs)
    }

    const LETTERS: std::ops::Range<u16> = 0x30..0x5b;

    fn codes() -> Vec<u16> {
        LETTERS.chain(0x61..0x7b).collect()
    }

    #[test]
    fn letters_are_redrawn_at_the_weight_of_the_original() {
        for weight in [450, 600, 800] {
            let (cover, w, glyphs) = sheet(20, weight, &codes());
            let mut large = sharpen(&cover, w, 4);
            let (drawn, found) = redraw(&cover, w, &mut large, 4, &glyphs);
            assert!(drawn + 4 >= glyphs.len(), "{drawn} of {}", glyphs.len());
            assert!(found.abs_diff(weight) < 80, "{weight}: {found}");
            let ink: f32 = cover.iter().sum();
            let new: f32 = large.iter().sum::<f32>() / 16.0;
            assert!((new / ink - 1.0).abs() < 0.1, "{ink} {new}");
        }
    }

    /// A picture under a letter's code is not replaced by the letter.
    #[test]
    fn a_glyph_of_another_shape_keeps_it() {
        let (mut cover, w, glyphs) = sheet(20, 600, &codes());
        let disc = glyphs[20];
        for y in 0..disc.h {
            for x in 0..disc.w {
                let (dx, dy) = (x as f32 - 8.0, y as f32 - 8.0);
                cover[(disc.y + y) * w + disc.x + x] =
                    if dx * dx + dy * dy < 49.0 { 1.0 } else { 0.0 };
            }
        }
        let sharp = sharpen(&cover, w, 4);
        let mut large = sharp.clone();
        redraw(&cover, w, &mut large, 4, &glyphs);
        let at =
            |s: &[f32], y: usize| s[(disc.y * 4 + y) * w * 4 + disc.x * 4..][..disc.w * 4].to_vec();
        assert!((0..disc.h * 4).all(|y| at(&sharp, y) == at(&large, y)));
    }
}
