// SPDX-License-Identifier: MIT
//! Image work of `ui_hd.rs`: removing the dithering drawn into the game's
//! palette textures, and enlarging pictures and lettering.
//!
//! Texels are RGBA8 with the GS's alpha (0x80 = opaque), which a draw may
//! ignore: colours are never weighted by it.

use ssx3_engine::ssx3_gfx::tex::Decoded;

/// The largest step between two palette colours still taken for dithering
/// (alpha counts double, being half as fine).
const MAX_STEP: u32 = 72;
/// The share of a texture's changing texels that must alternate (A B A with
/// close colours) for it to count as dithered.
const DITHERED: f32 = 0.12;

fn distance(a: u32, b: u32) -> u32 {
    let (a, b) = (a.to_le_bytes(), b.to_le_bytes());
    let d = |i: usize| a[i].abs_diff(b[i]) as u32;
    d(0).max(d(1)).max(d(2)).max(d(3) * 2)
}

/// The colour step of the texture's dithering, or none when it has none:
/// dithering alternates between two close palette colours, which a drawing
/// or a gradient does not do.
pub fn dither_step(d: &Decoded) -> Option<u32> {
    let (w, h) = (d.width as usize, d.height as usize);
    let mut steps = [0u32; MAX_STEP as usize + 1];
    let (mut alternating, mut changing) = (0u32, 0u32);
    let mut look = |a: u32, b: u32, c: u32| {
        if b == a && b == c {
            return;
        }
        changing += 1;
        let step = distance(a, b);
        if a == c && step <= MAX_STEP {
            alternating += 1;
            steps[step as usize] += 1;
        }
    };
    for y in 0..h {
        let row = &d.rgba[y * w..(y + 1) * w];
        row.windows(3).for_each(|t| look(t[0], t[1], t[2]));
    }
    for i in w..d.rgba.len().saturating_sub(w) {
        look(d.rgba[i - w], d.rgba[i], d.rgba[i + w]);
    }
    if alternating < 16 || (alternating as f32) < DITHERED * changing as f32 {
        return None;
    }
    // The step most of the alternations stay under.
    let mut left = alternating * 9 / 10;
    let step = steps.iter().position(|&n| {
        let reached = n >= left;
        left = left.saturating_sub(n);
        reached
    });
    step.map(|s| s as u32)
}

/// The texture without its dithering, or none when it has none. Each texel
/// becomes the mean of its neighbours no further from it than the dithering
/// step: outlines, whose contrast is higher, stay where they are.
pub fn undither(d: &Decoded) -> Option<Decoded> {
    let step = dither_step(d)?;
    let near = step + step / 4 + 1;
    let mut rgba = average(&d.rgba, d.width as usize, near);
    // What is left is finer than the palette's step.
    rgba = average(&rgba, d.width as usize, (near / 2).max(2));
    Some(Decoded {
        width: d.width,
        height: d.height,
        rgba,
    })
}

fn average(px: &[u32], w: usize, near: u32) -> Vec<u32> {
    const SPAN: [u32; 5] = [2, 3, 4, 3, 2];
    let h = px.len() / w;
    let mut out = Vec::with_capacity(px.len());
    for y in 0..h {
        for x in 0..w {
            let p = px[y * w + x];
            let (mut sum, mut total) = ([0u32; 4], 0);
            for (j, wy) in SPAN.iter().enumerate() {
                let Some(yy) = (y + j).checked_sub(2).filter(|v| *v < h) else {
                    continue;
                };
                for (i, wx) in SPAN.iter().enumerate() {
                    let Some(xx) = (x + i).checked_sub(2).filter(|v| *v < w) else {
                        continue;
                    };
                    let q = px[yy * w + xx];
                    if q != p && distance(p, q) > near {
                        continue;
                    }
                    let k = wx * wy;
                    total += k;
                    for (s, v) in sum.iter_mut().zip(q.to_le_bytes()) {
                        *s += k * v as u32;
                    }
                }
            }
            out.push(u32::from_le_bytes(
                sum.map(|s| ((s + total / 2) / total) as u8),
            ));
        }
    }
    out
}

/// The Catmull-Rom weights of the four samples around each of `k` positions
/// inside a texel, and the offset of the first.
fn cubic(k: usize) -> Vec<(isize, [f32; 4])> {
    (0..k)
        .map(|i| {
            let at = (i as f32 + 0.5) / k as f32 - 0.5;
            let first = at.floor();
            let t = at - first;
            let (t2, t3) = (t * t, t * t * t);
            let w = [
                -0.5 * t3 + t2 - 0.5 * t,
                1.5 * t3 - 2.5 * t2 + 1.0,
                -1.5 * t3 + 2.0 * t2 + 0.5 * t,
                0.5 * t3 - 0.5 * t2,
            ];
            (first as isize - 1, w)
        })
        .collect()
}

/// One line of `src` (`n` texels, `stride` apart) enlarged `k` times. The
/// result stays between the two texels it lies between: no halo.
fn stretch<const C: usize>(
    src: impl Fn(usize) -> [f32; C],
    n: usize,
    weights: &[(isize, [f32; 4])],
    mut put: impl FnMut(usize, [f32; C]),
) {
    let k = weights.len();
    for i in 0..n {
        for (j, (first, w)) in weights.iter().enumerate() {
            let s: [[f32; C]; 4] = std::array::from_fn(|o| {
                let at = i as isize + first + o as isize;
                src(at.clamp(0, n as isize - 1) as usize)
            });
            put(
                i * k + j,
                std::array::from_fn(|c| {
                    let v: f32 = (0..4).map(|o| s[o][c] * w[o]).sum();
                    let (a, b) = (s[1][c], s[2][c]);
                    v.clamp(a.min(b), a.max(b))
                }),
            );
        }
    }
}

fn enlarge_planes<const C: usize>(px: &[[f32; C]], w: usize, k: usize) -> Vec<[f32; C]> {
    let h = px.len() / w;
    let weights = cubic(k);
    let mut wide = vec![[0.0; C]; w * k * h];
    for y in 0..h {
        let row = &px[y * w..(y + 1) * w];
        let out = &mut wide[y * w * k..(y + 1) * w * k];
        stretch(|i| row[i], w, &weights, |i, v| out[i] = v);
    }
    let w = w * k;
    let mut out = vec![[0.0; C]; w * h * k];
    for x in 0..w {
        stretch(|i| wide[i * w + x], h, &weights, |i, v| out[i * w + x] = v);
    }
    out
}

/// The picture `k` times larger, with smooth outlines.
pub fn enlarge(d: &Decoded, k: u32) -> Decoded {
    let px: Vec<[f32; 4]> = d
        .rgba
        .iter()
        .map(|p| p.to_le_bytes().map(f32::from))
        .collect();
    let rgba = enlarge_planes(&px, d.width as usize, k as usize)
        .into_iter()
        .map(|p| u32::from_le_bytes(p.map(|v| (v + 0.5) as u8)))
        .collect();
    Decoded {
        width: d.width * k,
        height: d.height * k,
        rgba,
    }
}

/// The texture's alpha (0..=1), as a font's texture holds its lettering.
pub fn coverage(d: &Decoded) -> Vec<f32> {
    d.rgba
        .iter()
        .map(|p| ((p >> 24) as f32 / 128.0).min(1.0))
        .collect()
}

/// Lettering `k` times larger with sharp outlines: the outline is put where
/// the coverage is half of the stroke's own, so that thin strokes, never
/// fully covered, keep their weight.
pub fn sharpen(cover: &[f32], w: usize, k: usize) -> Vec<f32> {
    let h = cover.len() / w;
    let peak: Vec<[f32; 1]> = (0..cover.len())
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let mut m = 0.0f32;
            for yy in y.saturating_sub(1)..(y + 2).min(h) {
                for xx in x.saturating_sub(1)..(x + 2).min(w) {
                    m = m.max(cover[yy * w + xx]);
                }
            }
            [m]
        })
        .collect();
    let peak = enlarge_planes(&peak, w, k);
    let cover: Vec<[f32; 1]> = cover.iter().map(|&a| [a]).collect();
    // An outline one enlarged texel wide.
    let slope = k as f32 * 0.75;
    enlarge_planes(&cover, w, k)
        .into_iter()
        .zip(peak)
        .map(|([a], [m])| {
            if m <= 0.0 {
                0.0
            } else {
                m * ((a / m - 0.5) * slope + 0.5).clamp(0.0, 1.0)
            }
        })
        .collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    const W: usize = 96;

    /// A soft gradient with a dark one-texel line and a hard edge.
    pub fn picture() -> Vec<[f32; 3]> {
        (0..W * W)
            .map(|i| {
                let (x, y) = (i % W, i / W);
                if x == 40 || (y > 70 && x > 60) {
                    return [10.0, 20.0, 60.0];
                }
                let t = (x + 2 * y) as f32 / (3 * W) as f32;
                [90.0 + 120.0 * t, 160.0 + 70.0 * t, 200.0 + 50.0 * t]
            })
            .collect()
    }

    fn texture(px: impl Iterator<Item = [f32; 3]>) -> Decoded {
        let rgba = px
            .map(|c| {
                let [r, g, b] = c.map(|v| v.clamp(0.0, 255.0) as u8);
                u32::from_le_bytes([r, g, b, 0x80])
            })
            .collect();
        Decoded {
            width: W as u32,
            height: W as u32,
            rgba,
        }
    }

    /// The picture on a coarse palette (steps of `q`), ordered dithering.
    pub fn ordered(q: f32) -> Decoded {
        const BAYER: [f32; 16] = [
            0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.,
        ];
        texture(picture().into_iter().enumerate().map(|(i, c)| {
            let t = (BAYER[(i % W % 4) + 4 * (i / W % 4)] + 0.5) / 16.0;
            c.map(|v| (v / q + t).floor() * q)
        }))
    }

    /// The same with error diffusion (Floyd-Steinberg).
    fn diffused(q: f32) -> Decoded {
        let mut px = picture();
        for i in 0..px.len() {
            let (x, y) = (i % W, i / W);
            for c in 0..3 {
                let v = px[i][c];
                let to = (v / q).round() * q;
                px[i][c] = to;
                let e = (v - to) / 16.0;
                for (dx, dy, k) in [(1, 0, 7.0), (-1, 1, 3.0), (0, 1, 5.0), (1, 1, 1.0)] {
                    let xx = x as isize + dx;
                    if (0..W as isize).contains(&xx) && y + dy < W {
                        px[(y + dy) * W + xx as usize][c] += e * k;
                    }
                }
            }
        }
        texture(px.into_iter())
    }

    /// How rough the soft part is (mean step between neighbours), and the
    /// mean error against the picture there.
    fn roughness(d: &Decoded) -> (f32, f32) {
        let truth = picture();
        let (mut rough, mut error, mut n) = (0.0, 0.0, 0.0);
        for y in 4..66 {
            for x in (4..34).chain(46..90) {
                let i = y * W + x;
                rough += distance(d.rgba[i], d.rgba[i + 1]) as f32;
                error += (d.rgba[i].to_le_bytes()[0] as f32 - truth[i][0]).abs();
                n += 1.0;
            }
        }
        (rough / n, error / n)
    }

    #[test]
    fn dithering_goes_and_lines_and_edges_stay() {
        for (name, d) in [
            ("ordered 16", ordered(16.0)),
            ("ordered 32", ordered(32.0)),
            ("diffused 16", diffused(16.0)),
            ("diffused 32", diffused(32.0)),
        ] {
            let u = undither(&d).unwrap_or_else(|| panic!("{name}: not seen"));
            let ((r0, e0), (r1, e1)) = (roughness(&d), roughness(&u));
            println!("{name}: roughness {r0:.1} -> {r1:.1}, error {e0:.1} -> {e1:.1}");
            assert!(r1 < r0 / 3.0, "{name}: {r0} -> {r1}");
            assert!(e1 < e0, "{name}: {e0} -> {e1}");
            for y in 4..60 {
                let line = u.rgba[y * W + 40].to_le_bytes()[0];
                let side = u.rgba[y * W + 42].to_le_bytes()[0];
                assert!(line < 40 && side > 80, "{name}: {line} {side}");
            }
        }
    }

    #[test]
    fn a_picture_without_dithering_is_left_alone() {
        assert!(undither(&texture(picture().into_iter())).is_none());
        let flat = texture((0..W * W).map(|i| if i / W < 40 { [0.; 3] } else { [200.; 3] }));
        assert!(undither(&flat).is_none());
        // Drawn stripes have more contrast than dithering.
        let stripes = texture((0..W * W).map(|i| [(i % 2) as f32 * 200.0; 3]));
        assert!(undither(&stripes).is_none());
    }

    #[test]
    fn enlarging_keeps_flat_colours_and_adds_no_halo() {
        let d = texture((0..W * W).map(|i| if i % W < 48 { [50.; 3] } else { [200.; 3] }));
        let e = enlarge(&d, 4);
        assert_eq!((e.width, e.height), (4 * W as u32, 4 * W as u32));
        assert!(e.rgba.iter().all(|p| (50..=200).contains(&(p & 0xff))));
        assert_eq!((e.rgba[0], e.rgba[4 * W - 1]), (d.rgba[0], d.rgba[W - 1]));
    }

    #[test]
    fn thin_faint_strokes_survive_sharpening() {
        let cover: Vec<f32> = (0..16 * 16)
            .map(|i| if i % 16 == 8 { 0.3 } else { 0.0 })
            .collect();
        let s = sharpen(&cover, 16, 4);
        let row = &s[32 * 64..33 * 64];
        let ink: f32 = row.iter().sum::<f32>() / 4.0;
        assert!((0.2..0.4).contains(&ink), "{ink}");
        assert!(row[..28].iter().all(|v| *v == 0.0));
    }
}
