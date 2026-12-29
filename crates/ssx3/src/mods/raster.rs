// SPDX-License-Identifier: MIT
//! Draws egui's triangles into an RGBA image on the CPU.
//!
//! The published `egui-wgpu` needs an older `wgpu` than this project's, and
//! the presenter already shows an RGBA overlay: this keeps both as they are,
//! and lets the overlay be tested without a window.

use std::collections::HashMap;

use egui::epaint::{ImageDelta, Mesh, Primitive, Vertex};
use egui::{ClippedPrimitive, Color32, TextureId};

struct Texture {
    size: [usize; 2],
    pixels: Vec<Color32>,
}

#[derive(Default)]
pub struct Raster {
    textures: HashMap<TextureId, Texture>,
}

/// Sub-pixel steps per pixel.
const SUB: f32 = 256.0;

impl Raster {
    pub fn set_texture(&mut self, id: TextureId, delta: &ImageDelta) {
        let egui::ImageData::Color(image) = &delta.image;
        let [w, h] = image.resolution();
        match delta.pos {
            None => {
                self.textures.insert(
                    id,
                    Texture {
                        size: [w, h],
                        pixels: image.pixels().to_vec(),
                    },
                );
            }
            Some([x, y]) => {
                if let Some(t) = self.textures.get_mut(&id) {
                    for (row, src) in image.pixels().chunks_exact(w.max(1)).enumerate() {
                        let at = (y + row) * t.size[0] + x;
                        t.pixels[at..at + w].copy_from_slice(src);
                    }
                }
            }
        }
    }

    pub fn free_texture(&mut self, id: TextureId) {
        self.textures.remove(&id);
    }

    /// The image of `primitives`: straight (not premultiplied) alpha,
    /// `0xAABBGGRR` words.
    pub fn draw(&self, primitives: &[ClippedPrimitive], ppp: f32, w: usize, h: usize) -> Vec<u32> {
        let mut out = vec![Color32::TRANSPARENT; w * h];
        for p in primitives {
            let Primitive::Mesh(mesh) = &p.primitive else {
                continue;
            };
            let edge = |v: f32, max: usize| (v * ppp).round().clamp(0.0, max as f32) as i64;
            let clip = [
                edge(p.clip_rect.min.x, w),
                edge(p.clip_rect.min.y, h),
                edge(p.clip_rect.max.x, w),
                edge(p.clip_rect.max.y, h),
            ];
            self.mesh(mesh, ppp, clip, w, &mut out);
        }
        out.into_iter()
            .map(|c| u32::from_le_bytes(c.to_srgba_unmultiplied()))
            .collect()
    }

    fn mesh(&self, mesh: &Mesh, ppp: f32, clip: [i64; 4], w: usize, out: &mut [Color32]) {
        let Some(tex) = self.textures.get(&mesh.texture_id) else {
            return;
        };
        for t in mesh.indices.chunks_exact(3) {
            let v = [0, 1, 2].map(|i| &mesh.vertices[t[i] as usize]);
            triangle(v, tex, ppp, clip, w, out);
        }
    }
}

/// One triangle, by edge functions on a 1/256 pixel grid. A pixel centre on
/// an edge shared by two triangles belongs to exactly one of them.
fn triangle(
    mut v: [&Vertex; 3],
    tex: &Texture,
    ppp: f32,
    clip: [i64; 4],
    w: usize,
    out: &mut [Color32],
) {
    let fix = |p: egui::Pos2| {
        [
            (p.x * ppp * SUB).round() as i64,
            (p.y * ppp * SUB).round() as i64,
        ]
    };
    let mut p = v.map(|v| fix(v.pos));
    let cross = |a: [i64; 2], b: [i64; 2], c: [i64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let mut area = cross(p[0], p[1], p[2]);
    if area == 0 {
        return;
    }
    if area < 0 {
        v.swap(1, 2);
        p.swap(1, 2);
        area = -area;
    }
    let sub = SUB as i64;
    let min = |i: usize| p[0][i].min(p[1][i]).min(p[2][i]).div_euclid(sub);
    let max = |i: usize| p[0][i].max(p[1][i]).max(p[2][i]).div_euclid(sub) + 1;
    let (x0, x1) = (min(0).max(clip[0]), max(0).min(clip[2]));
    let (y0, y1) = (min(1).max(clip[1]), max(1).min(clip[3]));
    // Edge i is opposite to vertex i.
    let edges = [(1, 2), (2, 0), (0, 1)];
    let bias = edges.map(|(a, b)| {
        let (dx, dy) = (p[b][0] - p[a][0], p[b][1] - p[a][1]);
        let top_left = dy < 0 || (dy == 0 && dx > 0);
        if top_left { 0 } else { -1 }
    });
    let flat = v[0].color == v[1].color && v[1].color == v[2].color;
    let one_uv = v[0].uv == v[1].uv && v[1].uv == v[2].uv;
    for y in y0..y1 {
        for x in x0..x1 {
            let at = [x * sub + sub / 2, y * sub + sub / 2];
            let e = edges.map(|(a, b)| cross(p[a], p[b], at));
            if (0..3).any(|i| e[i] + bias[i] < 0) {
                continue;
            }
            let k = e.map(|e| e as f32 / area as f32);
            let colour = if flat {
                v[0].color
            } else {
                let c = v.map(|v| v.color.to_array());
                let mix = |i: usize| {
                    (k[0] * f32::from(c[0][i])
                        + k[1] * f32::from(c[1][i])
                        + k[2] * f32::from(c[2][i]))
                    .round() as u8
                };
                Color32::from_rgba_premultiplied(mix(0), mix(1), mix(2), mix(3))
            };
            let uv = if one_uv {
                v[0].uv
            } else {
                egui::pos2(
                    k[0] * v[0].uv.x + k[1] * v[1].uv.x + k[2] * v[2].uv.x,
                    k[0] * v[0].uv.y + k[1] * v[1].uv.y + k[2] * v[2].uv.y,
                )
            };
            let src = multiply(sample(tex, uv), colour);
            let dst = &mut out[y as usize * w + x as usize];
            *dst = over(src, *dst);
        }
    }
}

/// The texture at `uv`, linearly filtered, clamped at the borders.
fn sample(t: &Texture, uv: egui::Pos2) -> Color32 {
    let [w, h] = t.size;
    let axis = |v: f32, n: usize| {
        let p = (v * n as f32 - 0.5).clamp(0.0, (n - 1) as f32);
        let i = p as usize;
        (i, (i + 1).min(n - 1), p - i as f32)
    };
    let (x0, x1, fx) = axis(uv.x, w);
    let (y0, y1, fy) = axis(uv.y, h);
    let texel = |x: usize, y: usize| t.pixels[y * w + x].to_array().map(f32::from);
    let c = [texel(x0, y0), texel(x1, y0), texel(x0, y1), texel(x1, y1)];
    let [r, g, b, a] = [0, 1, 2, 3].map(|i| {
        let top = c[0][i] + (c[1][i] - c[0][i]) * fx;
        let bottom = c[2][i] + (c[3][i] - c[2][i]) * fx;
        (top + (bottom - top) * fy).round() as u8
    });
    Color32::from_rgba_premultiplied(r, g, b, a)
}

fn mul255(a: u8, b: u8) -> u8 {
    ((u32::from(a) * u32::from(b) + 127) / 255) as u8
}

fn multiply(a: Color32, b: Color32) -> Color32 {
    let (a, b) = (a.to_array(), b.to_array());
    let [r, g, bl, al] = [0, 1, 2, 3].map(|i| mul255(a[i], b[i]));
    Color32::from_rgba_premultiplied(r, g, bl, al)
}

/// `src` over `dst`, both premultiplied.
fn over(src: Color32, dst: Color32) -> Color32 {
    let (s, d) = (src.to_array(), dst.to_array());
    let keep = 255 - s[3];
    let [r, g, b, a] = [0, 1, 2, 3].map(|i| s[i].saturating_add(mul255(d[i], keep)));
    Color32::from_rgba_premultiplied(r, g, b, a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Rect, pos2};

    /// Two triangles sharing a diagonal: a half-transparent square must be
    /// even, without a seam or a doubled line.
    #[test]
    fn a_translucent_square_is_even() {
        let mut r = Raster::default();
        r.textures.insert(
            TextureId::default(),
            Texture {
                size: [1, 1],
                pixels: vec![Color32::WHITE],
            },
        );
        let colour = Color32::from_rgba_premultiplied(100, 50, 0, 128);
        let mut mesh = Mesh::default();
        mesh.add_colored_rect(Rect::from_min_max(pos2(2.0, 1.0), pos2(9.0, 8.0)), colour);
        let clip = Rect::from_min_max(pos2(0.0, 0.0), pos2(6.0, 10.0));
        let px = r.draw(
            &[ClippedPrimitive {
                clip_rect: clip,
                primitive: Primitive::Mesh(mesh),
            }],
            1.0,
            10,
            10,
        );
        let inside = u32::from_le_bytes(colour.to_srgba_unmultiplied());
        for y in 0..10 {
            for x in 0..10 {
                let want = (2..6).contains(&x) && (1..8).contains(&y);
                assert_eq!(px[y * 10 + x], if want { inside } else { 0 }, "{x},{y}");
            }
        }
    }
}
