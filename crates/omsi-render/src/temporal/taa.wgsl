// RotaSim's own temporal anti-aliasing (taa.rs): the jittered frames the upscalers take,
// gathered into a history of the window's size, on any graphics card. At Native it is
// anti-aliasing alone (as DLAA); below, the history fills in the pixels the frame did not
// draw (a temporal upscaler).
//
// Per pixel of the output:
//   - this frame's colour at the pixel's centre, from the 3 x 3 drawn pixels round it,
//     weighted by their distance (a Blackman-Harris-like gaussian), the jitter taken off;
//   - the motion of the nearest of those nine (so an edge brings its own motion with it);
//   - last frame's history at where the pixel was (Catmull-Rom from five bilinear taps),
//     clipped to the box the nine pixels' colours span (their mean and spread, YCoCg) so
//     what was uncovered or changed does not ghost;
//   - the two blended, the history the more the nearer a drawn pixel lay to this one, both
//     weighted down by their brightness (no flicker on a lamp's edge), the transparency
//     mask (glass, rain on it) leaning on this frame.
// The colours are the tone-mapped, sRGB-encoded numbers: what the eye sees, where the
// blend and the box behave best.
struct Taa {
    // xy the drawn frame's size, zw the output's
    size: vec4<f32>,
    // xy the jitter (drawn pixels, right and down), z 1 = no history (a cut, the first frame),
    // w unused
    j: vec4<f32>,
};
@group(0) @binding(0) var<uniform> p: Taa;
@group(0) @binding(1) var t_color: texture_2d<f32>;
@group(0) @binding(2) var t_depth: texture_depth_2d;
@group(0) @binding(3) var t_motion: texture_2d<f32>;
@group(0) @binding(4) var t_mask: texture_2d<f32>;
@group(0) @binding(5) var t_hist: texture_2d<f32>;
@group(0) @binding(6) var s_lin: sampler;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
};

@vertex
fn vs_taa(@builtin(vertex_index) i: u32) -> VsOut {
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i >> 1u) * 4 - 1);
    var out: VsOut;
    out.clip = vec4<f32>(x, y, 0.0, 1.0);
    return out;
}

struct TaaOut {
    @location(0) picture: vec4<f32>,
    @location(1) history: vec4<f32>,
};

fn to_ycocg(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        0.25 * c.r + 0.5 * c.g + 0.25 * c.b,
        0.5 * c.r - 0.5 * c.b,
        -0.25 * c.r + 0.5 * c.g - 0.25 * c.b,
    );
}

fn from_ycocg(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z);
}

// last frame's history at `uv`: Catmull-Rom from five bilinear taps (the corners' four
// dropped: their weight is a few per cent), sharper than a bilinear one, which would blur
// the picture a little more each frame
fn history_at(uv: vec2<f32>) -> vec3<f32> {
    let size = p.size.zw;
    let pos = uv * size;
    let c1 = floor(pos - 0.5) + 0.5;
    let f = pos - c1;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let tc0 = (c1 - 1.0) / size;
    let tc3 = (c1 + 2.0) / size;
    let tc12 = (c1 + w2 / w12) / size;
    var sum = textureSampleLevel(t_hist, s_lin, vec2<f32>(tc12.x, tc0.y), 0.0).rgb * (w12.x * w0.y);
    sum += textureSampleLevel(t_hist, s_lin, vec2<f32>(tc0.x, tc12.y), 0.0).rgb * (w0.x * w12.y);
    sum += textureSampleLevel(t_hist, s_lin, vec2<f32>(tc12.x, tc12.y), 0.0).rgb * (w12.x * w12.y);
    sum += textureSampleLevel(t_hist, s_lin, vec2<f32>(tc3.x, tc12.y), 0.0).rgb * (w3.x * w12.y);
    sum += textureSampleLevel(t_hist, s_lin, vec2<f32>(tc12.x, tc3.y), 0.0).rgb * (w12.x * w3.y);
    let wsum = w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    return max(sum / wsum, vec3<f32>(0.0));
}

// `h` taken towards `mean` until it lies in the box of half-size `ext` round it
fn clip_box(h: vec3<f32>, mean: vec3<f32>, ext: vec3<f32>) -> vec3<f32> {
    let d = h - mean;
    let r = abs(d) / max(ext, vec3<f32>(1e-4));
    let m = max(r.x, max(r.y, r.z));
    return select(h, mean + d / m, m > 1.0);
}

@fragment
fn fs_taa(in: VsOut) -> TaaOut {
    let rs = p.size.xy;
    let uv = in.clip.xy / p.size.zw;
    // where the pixel's centre lies in the drawn (jittered) frame, in its pixels
    let pr = uv * rs + p.j.xy;
    let base = vec2<i32>(floor(pr));
    let top = vec2<i32>(rs) - vec2<i32>(1);
    var m1 = vec3<f32>(0.0);
    var m2 = vec3<f32>(0.0);
    var cur = vec3<f32>(0.0);
    var wsum = 0.0;
    var wmax = 0.0;
    var nearest = -1.0;
    var at = base;
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            let q = clamp(base + vec2<i32>(dx, dy), vec2<i32>(0), top);
            let c = to_ycocg(textureLoad(t_color, q, 0).rgb);
            m1 += c;
            m2 += c * c;
            let off = vec2<f32>(q) + 0.5 - pr;
            let w = exp(-2.29 * dot(off, off));
            cur += c * w;
            wsum += w;
            wmax = max(wmax, w);
            // (reversed depth: the larger the nearer)
            let d = textureLoad(t_depth, q, 0);
            if (d > nearest) {
                nearest = d;
                at = q;
            }
        }
    }
    cur = cur / max(wsum, 1e-5);
    let mv = textureLoad(t_motion, at, 0).xy;
    let prev_uv = uv + mv / rs;
    let gone = any(prev_uv < vec2<f32>(0.0)) || any(prev_uv > vec2<f32>(1.0));
    let mask = clamp(textureLoad(t_mask, clamp(base, vec2<i32>(0), top), 0).r, 0.0, 1.0);
    var out_c = cur;
    if (p.j.z < 0.5 && !gone) {
        let mean = m1 / 9.0;
        let sigma = sqrt(max(m2 / 9.0 - mean * mean, vec3<f32>(0.0)));
        // a tighter box the faster the picture moves there (more ghosting, less to keep)
        let speed = length(mv);
        let gamma = mix(1.25, 0.8, clamp(speed / 6.0, 0.0, 1.0));
        let hist = clip_box(to_ycocg(history_at(prev_uv)), mean, sigma * gamma + vec3<f32>(0.004));
        // this frame's share: more where a drawn pixel lay close to this one (at Native all
        // of them do), more under glass
        var alpha = mix(0.04, 0.12, wmax);
        alpha = max(alpha, mask * 0.85);
        let wc = alpha / (1.0 + cur.x);
        let wh = (1.0 - alpha) / (1.0 + hist.x);
        out_c = (cur * wc + hist * wh) / (wc + wh);
    }
    let rgb = clamp(from_ycocg(out_c), vec3<f32>(0.0), vec3<f32>(1.0));
    var out: TaaOut;
    out.picture = vec4<f32>(rgb, 1.0);
    out.history = vec4<f32>(rgb, 1.0);
    return out;
}
