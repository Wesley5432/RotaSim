// RotaSim's 3D-guided enhancement (enhance3d.rs, the settings' `enhance_3d`): a last pass
// over the lit picture, before its glow and tone curve, that the scene's own depth guides -
// what a neural renderer adds to a finished frame, done here with plain arithmetic on any
// graphics card:
//   - contact shadows: the sun's light kept off the narrow gaps the shadow map is too coarse
//     for (a kerb's foot, a bus's wheel arch, the seam under a sill), marched along the
//     depth prepass towards the sun;
//   - light through leaves: green, saturated surfaces seen against the sun glow a little in
//     its colour, as thin leaves and grass do;
//   - softer skin: skin tones close by bleed their red a little into each other, as light
//     under the skin does;
//   - a little local contrast, guided by the depth so it never makes halos round an edge.
// Nothing is drawn where the depth prepass has nothing (the sky, beyond its reach) or on
// the screens and the LED panels (the screen mask).
struct Enh {
    inv_proj: mat4x4<f32>,
    proj: mat4x4<f32>,
    // xyz the direction to the sun in view space, w how much it shines (0 at night)
    sun: vec4<f32>,
    // rgb the sun's colour (its largest channel 1)
    sun_col: vec4<f32>,
    // x the strength (0 off .. 2), y z the picture's size, w unused
    a: vec4<f32>,
    // x the contact shadows' steps (the card's tier, enhance3d.rs `Tier`), y a pixel's angle
    // (radians: the depth one pixel spans, for the march's bias), z where the contact
    // shadows have faded out (m), w unused
    b: vec4<f32>,
};
@group(0) @binding(0) var<uniform> p: Enh;
// the lit picture as it was before this pass (a copy: the pass draws into the picture)
@group(0) @binding(1) var t_pic: texture_2d<f32>;
@group(0) @binding(2) var t_depth: texture_depth_2d;
@group(0) @binding(3) var t_mask: texture_2d<f32>;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
};

@vertex
fn vs_enh(@builtin(vertex_index) i: u32) -> VsOut {
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i >> 1u) * 4 - 1);
    var out: VsOut;
    out.clip = vec4<f32>(x, y, 0.0, 1.0);
    return out;
}

fn enh_size() -> vec2<i32> {
    return vec2<i32>(i32(p.a.y), i32(p.a.z));
}

fn enh_clamp(px: vec2<i32>) -> vec2<i32> {
    return clamp(px, vec2<i32>(0), enh_size() - vec2<i32>(1));
}

fn enh_depth(px: vec2<i32>) -> f32 {
    return textureLoad(t_depth, enh_clamp(px), 0);
}

fn enh_pic(px: vec2<i32>) -> vec3<f32> {
    return textureLoad(t_pic, enh_clamp(px), 0).rgb;
}

// view-space position of a pixel at raw depth `d` (reversed Z: 0 at the far plane)
fn enh_view(px: vec2<i32>, d: f32) -> vec3<f32> {
    let ndc = vec2<f32>(
        (f32(px.x) + 0.5) / p.a.y * 2.0 - 1.0,
        1.0 - (f32(px.y) + 0.5) / p.a.z * 2.0,
    );
    let h = p.inv_proj * vec4<f32>(ndc, d, 1.0);
    return h.xyz / h.w;
}

// view-space z (negative, metres) of a raw depth value
fn enh_lin(d: f32) -> f32 {
    let h = p.inv_proj[2].zw * d + p.inv_proj[3].zw;
    return h.x / h.y;
}

fn enh_luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// the surface's normal from the depth: of the two neighbours on each axis, the one on the
// same surface (the nearer in depth), so an edge does not bend it
fn enh_normal(px: vec2<i32>, pos: vec3<f32>) -> vec3<f32> {
    let r = enh_view(px + vec2<i32>(1, 0), enh_depth(px + vec2<i32>(1, 0)));
    let l = enh_view(px - vec2<i32>(1, 0), enh_depth(px - vec2<i32>(1, 0)));
    let u = enh_view(px - vec2<i32>(0, 1), enh_depth(px - vec2<i32>(0, 1)));
    let d = enh_view(px + vec2<i32>(0, 1), enh_depth(px + vec2<i32>(0, 1)));
    let dx = select(pos - l, r - pos, abs(r.z - pos.z) < abs(pos.z - l.z));
    let dy = select(pos - d, u - pos, abs(u.z - pos.z) < abs(pos.z - d.z));
    let n = cross(dx, dy);
    let len = length(n);
    if (len < 1e-12) {
        return vec3<f32>(0.0, 0.0, 1.0);
    }
    return n / len;
}

// where the march's steps start: interleaved gradient noise, plain arithmetic (a table
// indexed per pixel lands in scratch memory on some AMD and Intel drivers)
fn enh_dither(px: vec2<i32>) -> f32 {
    let f = vec2<f32>(px);
    return fract(52.982919 * fract(dot(f, vec2<f32>(0.06711056, 0.00583715))));
}

// the most steps a tier marches (a constant bound the compilers can unroll; the tier's own
// count breaks out before it)
const ENH_STEPS: i32 = 10;

// How much of the sun a contact shadow takes off the point (0 .. 1): a short march towards
// the sun through the depth prepass, which finds a surface in front of the ray within a
// thin slab. Short (tens of centimetres near, a metre far) and faded out by 80 m: the
// shadow map does the rest.
fn enh_contact(px: vec2<i32>, pos: vec3<f32>, n: vec3<f32>) -> f32 {
    let l = p.sun.xyz;
    let dist = -pos.z;
    let fade = p.b.z;
    if (p.sun.w <= 0.0 || dot(n, l) <= 0.02 || dist > fade) {
        return 0.0;
    }
    // the depth one pixel spans here: across a surface seen edge on (a road towards the
    // horizon) metres, and a step landing a pixel off would find the same surface "ahead"
    let facing = max(abs(dot(n, normalize(-pos))), 0.08);
    let span = dist * p.b.y / facing;
    let reach = clamp(dist * 0.02, 0.15, 1.0);
    let bias = 0.01 + dist * 0.002 + span * 1.5;
    let thick = max(0.08, reach * 0.6);
    if (bias >= thick) {
        return 0.0;
    }
    let start = pos + n * (0.01 + dist * 0.002);
    let jitter = enh_dither(px);
    let s = p.a.yz;
    let steps = i32(p.b.x);
    var occ = 0.0;
    for (var i = 0; i < ENH_STEPS; i = i + 1) {
        if (i >= steps) {
            break;
        }
        let t = (f32(i) + jitter) / f32(steps);
        let q = start + l * (reach * t);
        let c = p.proj * vec4<f32>(q, 1.0);
        if (c.w <= 1e-4) {
            break;
        }
        let ndc = c.xy / c.w;
        let at = vec2<i32>(vec2<f32>((ndc.x * 0.5 + 0.5) * s.x, (0.5 - ndc.y * 0.5) * s.y));
        if (any(at < vec2<i32>(0)) || any(at >= enh_size())) {
            break;
        }
        // (still on the pixel it started from: nothing to find yet)
        if (all(at == px)) {
            continue;
        }
        let dq = enh_depth(at);
        if (dq <= 0.0) {
            continue;
        }
        // in front of the ray (nearer the camera), but not by more than the slab
        let ahead = enh_lin(dq) - q.z;
        if (ahead > bias && ahead < thick) {
            occ = 1.0 - t * 0.6;
            break;
        }
    }
    return occ * (1.0 - smoothstep(fade * 0.5, fade, dist));
}

// a neighbour's colour times its weight (rgb) and the weight (a): how near it is in depth
// to the pixel's own surface
fn enh_near(q: vec2<i32>, z: f32, tol: f32) -> vec4<f32> {
    let dq = enh_depth(q);
    let w = select(0.0, exp(-abs(enh_lin(dq) - z) / tol), dq > 0.0);
    return vec4<f32>(enh_pic(q) * w, w);
}

@fragment
fn fs_enh(in: VsOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.clip.xy);
    let src = textureLoad(t_pic, enh_clamp(px), 0);
    var c = src.rgb;
    let s = clamp(p.a.x, 0.0, 2.0);
    let d = enh_depth(px);
    // the sky, beyond the prepass, the screens and the LED panels: as they are
    if (s <= 0.0 || d <= 0.0 || textureLoad(t_mask, enh_clamp(px), 0).g > 0.004) {
        return src;
    }
    let pos = enh_view(px, d);
    let dist = -pos.z;
    let n = enh_normal(px, pos);
    // the four neighbours two pixels away, weighted by how near they are in depth (the same
    // surface): the local mean the contrast and the skin's softness are taken from
    let tol = 0.02 * dist + 0.05;
    let n0 = enh_near(px + vec2<i32>(2, 0), pos.z, tol);
    let n1 = enh_near(px - vec2<i32>(2, 0), pos.z, tol);
    let n2 = enh_near(px + vec2<i32>(0, 2), pos.z, tol);
    let n3 = enh_near(px - vec2<i32>(0, 2), pos.z, tol);
    let sum = n0.rgb + n1.rgb + n2.rgb + n3.rgb;
    let wsum = n0.a + n1.a + n2.a + n3.a;
    let mean = select(c, sum / max(wsum, 1e-6), wsum > 0.05);
    let mx = max(c.r, max(c.g, c.b));
    let mn = min(c.r, min(c.g, c.b));
    let sat = (mx - mn) / max(mx, 1e-6);
    // softer skin: a skin tone close by takes in its neighbours' red (light under the skin)
    let rg = c.r / max(c.g, 1e-6);
    let gb = c.g / max(c.b, 1e-6);
    let skin = smoothstep(1.08, 1.25, rg) * (1.0 - smoothstep(1.9, 2.4, rg))
        * smoothstep(1.0, 1.12, gb) * (1.0 - smoothstep(2.0, 2.6, gb))
        * smoothstep(0.1, 0.2, sat) * (1.0 - smoothstep(0.7, 0.85, sat))
        * (1.0 - smoothstep(6.0, 15.0, dist));
    let soft = skin * 0.5 * min(s, 1.0);
    c = vec3<f32>(mix(c.r, max(c.r, mean.r), soft), mix(c.g, mean.g, soft * 0.4), c.b);
    // local contrast in the brightness (not where the skin was softened)
    let l0 = enh_luma(c);
    let lm = enh_luma(mean);
    let detail = clamp((l0 - lm) / max(lm, 1e-6), -0.5, 0.5);
    c = c * (1.0 + detail * 0.3 * s * (1.0 - skin));
    // light through leaves: green and saturated, seen towards the sun
    let view_dir = normalize(pos);
    let fwd = max(dot(view_dir, p.sun.xyz), 0.0);
    let back = fwd * fwd * fwd;
    let leaf = smoothstep(1.03, 1.25, c.g / max(max(c.r, c.b), 1e-6)) * smoothstep(0.15, 0.35, sat);
    let glow = back * leaf * p.sun.w * s * 0.5;
    c = c * (vec3<f32>(1.0) + glow * mix(vec3<f32>(1.0), p.sun_col.rgb, 0.5));
    // contact shadows: off the sunlit side only (what faces away is in shade already)
    let lit = smoothstep(0.05, 0.3, dot(n, p.sun.xyz));
    let occ = enh_contact(px, pos, n);
    c = c * (1.0 - occ * lit * p.sun.w * 0.4 * min(s, 1.5));
    return vec4<f32>(max(c, vec3<f32>(0.0)), src.a);
}
