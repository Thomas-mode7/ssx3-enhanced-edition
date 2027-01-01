// ssx3-gfx: the colour grade (grade.rs), drawn on the finished 3D image just
// before the HUD. Colours are the frame's stored values (sRGB-ish 0..1); the
// alpha channel (the GS's destination alpha) is never written.

struct G {
    // The palette from its shadow to its light, then its glow.
    ramp: array<vec4<f32>, 5>,
    glow: vec4<f32>,
    // Colour taken away, palette put on, contrast of the bright end, inks.
    mixing: vec4<f32>,
    // Beat (0..1), zoom, sky strength, time in seconds.
    show: vec4<f32>,
    // Aurora, vortex, stars, 1 if `ray` is known.
    sky: vec4<f32>,
    // The camera's rays (post.rs `ao_rays`).
    ray: mat4x4<f32>,
}

@group(0) @binding(0) var<uniform> g: G;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var depth: texture_depth_2d;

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

fn palette(t: f32) -> vec3<f32> {
    let x = clamp(t, 0.0, 1.0) * 4.0;
    let i = min(u32(x), 3u);
    return mix(g.ramp[i].rgb, g.ramp[i + 1u].rgb, x - f32(i));
}

// Light added without ever leaving 0..1.
fn screen(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    return 1.0 - (1.0 - a) * (1.0 - clamp(b, vec3<f32>(0.0), vec3<f32>(1.0)));
}

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(vec3<f32>(p.xyx) * 0.1031);
    let r = q + dot(q, q.yzx + 33.33);
    return fract((r.x + r.y) * r.z);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

// Curtains that hang over the horizon and drift: the same folds, seen at
// rising heights and fading, smear into rays.
fn aurora(d: vec3<f32>, t: f32, jitter: f32) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < 16; i = i + 1) {
        let up = (f32(i) + jitter) / 16.0;
        let p = d.xy / (max(d.z, 0.0) + 0.12) * (0.8 + 0.5 * up);
        let bend = vec2<f32>(noise(p * 0.9 + t * 0.06), noise(p * 0.9 - t * 0.05 + 7.0));
        let q = p + 1.3 * bend;
        let fold = 1.0 - abs(noise(q * vec2<f32>(0.7, 1.1)) * 2.0 - 1.0);
        let rays = 0.45 + 0.55 * noise(vec2<f32>((q.x + q.y) * 6.0, t * 0.4));
        let colour = mix(g.ramp[3].rgb, g.glow.rgb, up * up);
        sum = sum + colour * pow(fold, 14.0) * rays * exp(-2.2 * up);
    }
    return sum * 0.6 * smoothstep(0.0, 0.12, d.z);
}

// Two spiral arms turning slowly around a point of the sky ahead.
fn vortex(d: vec3<f32>, t: f32) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(src));
    let ahead = (g.ray[1] + 0.5 * size.x * g.ray[2] + 0.5 * size.y * g.ray[3]).xyz;
    let flat_ahead = normalize(vec3<f32>(ahead.xy, 0.0) + vec3<f32>(1e-4, 0.0, 0.0));
    let eye = normalize(flat_ahead + vec3<f32>(0.0, 0.0, 0.42));
    let right = vec3<f32>(flat_ahead.y, -flat_ahead.x, 0.0);
    let up = cross(right, eye);
    // (Wider than high, as if seen from below.)
    let at = vec2<f32>(dot(d, right), dot(d, up) * 1.7);
    let r = length(at);
    let side = at / max(r, 1e-4);
    // (Turned by the distance from the eye, without an angle that wraps.)
    let a = 4.0 * log(r + 0.06) - t * 0.25;
    let s = vec2<f32>(side.x * cos(a) - side.y * sin(a), side.x * sin(a) + side.y * cos(a));
    let arms = pow(s.x * s.x, 1.5);
    let cloud = 0.45 + 0.55 * noise(s * 3.0 + vec2<f32>(r * 7.0, t * 0.07));
    let light = arms * cloud * smoothstep(1.3, 0.3, r) + 0.9 * exp(-r * r * 90.0);
    return mix(g.glow.rgb, g.ramp[3].rgb, smoothstep(0.05, 0.6, r)) * light
        * smoothstep(0.0, 0.1, d.z) * step(0.0, dot(d, eye));
}

// Cells of the direction's own cube face, so that stars stay in the sky.
fn stars(d: vec3<f32>) -> f32 {
    let a = abs(d);
    var p = d.xy / max(a.z, 1e-4);
    var face = 0.0;
    if (a.x > a.y && a.x > a.z) {
        p = d.yz / a.x;
        face = 19.0 + sign(d.x);
    } else if (a.y > a.z) {
        p = d.xz / a.y;
        face = 47.0 + sign(d.y);
    }
    let q = p * 45.0;
    let cell = floor(q) + face * 101.0;
    let at = vec2<f32>(hash(cell), hash(cell + 31.7)) * 0.6 + 0.2;
    let size = 0.05 + 0.1 * hash(cell + 5.1);
    return step(0.72, hash(cell + 77.3)) * smoothstep(size, 0.0, distance(fract(q), at));
}

@fragment
fn fs(v: VOut) -> @location(0) vec4<f32> {
    let uv = 0.5 + (v.uv - 0.5) * (1.0 - g.show.y);
    let size = vec2<f32>(textureDimensions(src));
    let base = textureSampleLevel(src, samp, uv, 0.0).rgb;
    let light = dot(base, vec3<f32>(0.299, 0.587, 0.114));
    // Snow fills the bright end of the picture: the contrast there keeps the
    // slopes readable in the palette.
    let t = pow(clamp(light, 0.0, 1.0), 0.8 * (1.0 + g.mixing.z));
    let edge = clamp(fwidth(t), 0.004, 0.03);
    let ink = 0.25 * smoothstep(0.25 - edge, 0.25 + edge, t)
        + 0.5 * smoothstep(0.5 - edge, 0.5 + edge, t)
        + 0.25 * smoothstep(0.75 - edge, 0.75 + edge, t);

    var c = mix(base, vec3<f32>(light), g.mixing.x);
    c = mix(c, palette(mix(t, ink, g.mixing.w)), g.mixing.y);

    let px = clamp(vec2<i32>(uv * size), vec2<i32>(0), vec2<i32>(size) - vec2<i32>(1));
    // (Nothing drawn in the depth buffer: the sky.)
    if (g.sky.w > 0.0 && g.show.z > 0.0 && textureLoad(depth, px, 0) <= 1e-6) {
        let q = uv * size;
        let d = normalize(g.ray[1].xyz + q.x * g.ray[2].xyz + q.y * g.ray[3].xyz);
        // The sky darkens away from the horizon, for its lights to show.
        let lit = max(g.sky.x, g.sky.y) * g.show.z;
        c = c * (1.0 - 0.6 * lit * smoothstep(0.0, 0.3, d.z));
        var s = vec3<f32>(0.0);
        if (g.sky.x > 0.0) {
            s = s + g.sky.x * aurora(d, g.show.w, hash(floor(v.pos.xy)));
        }
        if (g.sky.y > 0.0) {
            s = s + g.sky.y * vortex(d, g.show.w);
        }
        // Stars show where the sky is dark.
        s = s + g.sky.z * stars(d) * (1.0 - smoothstep(0.3, 0.7, light)) * g.ramp[4].rgb;
        c = screen(c, s * g.show.z * (1.0 + 0.4 * g.show.x));
    }
    // The beat swells the bright end, in the palette's glow.
    c = screen(c, g.glow.rgb * g.show.x * 0.25 * smoothstep(0.45, 1.0, t));
    return vec4<f32>(c, 1.0);
}
