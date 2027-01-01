// ssx3-gfx: the fish-eye (fisheye.rs), drawn on the finished 3D image just
// before the HUD. The alpha channel (the GS's destination alpha) is never
// written.

struct L {
    // The view from its centre to its edges: the tangents, across and up.
    half: vec2<f32>,
    // 1: straight (the image as it is); 0.5: a stereographic fish-eye.
    power: f32,
    pad: f32,
}

@group(0) @binding(0) var<uniform> l: L;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VOut {
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: VOut;
    o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(xy.x, 1.0 - xy.y);
    return o;
}

// Catmull-Rom in nine linear taps: the centre is magnified, and would be soft
// with one. Held between the four texels around, so that edges get no halo.
fn sharp(uv: vec2<f32>) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(src));
    let at = uv * size;
    let t1 = floor(at - 0.5) + 0.5;
    let f = at - t1;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let x = vec3<f32>(t1.x - 1.0, t1.x + w2.x / w12.x, t1.x + 2.0) / size.x;
    let y = vec3<f32>(t1.y - 1.0, t1.y + w2.y / w12.y, t1.y + 2.0) / size.y;
    let wx = vec3<f32>(w0.x, w12.x, w3.x);
    let wy = vec3<f32>(w0.y, w12.y, w3.y);
    var c = vec3<f32>(0.0);
    for (var j = 0; j < 3; j = j + 1) {
        for (var i = 0; i < 3; i = i + 1) {
            c = c + textureSampleLevel(src, samp, vec2<f32>(x[i], y[j]), 0.0).rgb * wx[i] * wy[j];
        }
    }
    var lo = vec3<f32>(1.0);
    var hi = vec3<f32>(0.0);
    for (var k = 0; k < 4; k = k + 1) {
        let p = (t1 + vec2<f32>(f32(k & 1), f32(k >> 1u))) / size;
        let n = textureSampleLevel(src, samp, p, 0.0).rgb;
        lo = min(lo, n);
        hi = max(hi, n);
    }
    return clamp(c, lo, hi);
}

// Where a pixel of the curved image is in the straight one. The corners stay
// in place: the image is filled to its edges.
@fragment
fn fs(v: VOut) -> @location(0) vec4<f32> {
    let p = v.uv - 0.5;
    let corner = length(l.half);
    let widest = tan(l.power * atan(corner));
    let r = length(p * 2.0 * l.half) / corner;
    var k = widest / (l.power * corner);
    if (r > 1e-4) {
        k = tan(atan(r * widest) / l.power) / (r * corner);
    }
    return vec4<f32>(sharp(0.5 + p * k), 1.0);
}
