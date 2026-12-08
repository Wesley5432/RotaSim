// SMAA 1x, its first two passes (smaa.rs; the third, the neighbourhood blending, is post.wgsl
// `fs_smaa_blend`): a port of the reference SMAA.hlsl by Jorge Jimenez, Jose I. Echevarria,
// Belen Masia, Fernando Navarro and Diego Gutierrez (MIT licence, smaa/LICENSE.txt), at its
// High preset: luma edges, 16 search steps, the diagonal patterns (8 steps) and the corners'
// rounding. The area and search textures are the reference's, made by its own scripts.
//
// The picture read is the tone-mapped one in its sRGB encoding, as SMAA's luma edges want.
// Texture coordinates run from the top left, as in Direct3D.

const SMAA_THRESHOLD: f32 = 0.1;
const SMAA_MAX_SEARCH_STEPS: i32 = 16;
const SMAA_MAX_SEARCH_STEPS_DIAG: i32 = 8;
const SMAA_CORNER_ROUNDING_NORM: f32 = 0.25;
const SMAA_LOCAL_CONTRAST_ADAPTATION_FACTOR: f32 = 2.0;
const SMAA_AREATEX_MAX_DISTANCE: f32 = 16.0;
const SMAA_AREATEX_MAX_DISTANCE_DIAG: f32 = 20.0;
const SMAA_AREATEX_PIXEL_SIZE: vec2<f32> = vec2<f32>(1.0 / 160.0, 1.0 / 560.0);
const SMAA_AREATEX_SUBTEX_SIZE: f32 = 1.0 / 7.0;
const SMAA_SEARCHTEX_SIZE: vec2<f32> = vec2<f32>(66.0, 33.0);
const SMAA_SEARCHTEX_PACKED_SIZE: vec2<f32> = vec2<f32>(64.0, 16.0);

struct SmaaParams {
    // 1 / width, 1 / height, width, height
    metrics: vec4<f32>,
};
@group(0) @binding(0) var<uniform> sp: SmaaParams;
// the edges pass: the tone-mapped picture; the weights pass: the edges
@group(0) @binding(1) var t_in: texture_2d<f32>;
@group(0) @binding(2) var t_area: texture_2d<f32>;
@group(0) @binding(3) var t_search: texture_2d<f32>;
@group(0) @binding(4) var s_lin: sampler;

struct SmaaVsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_smaa(@builtin(vertex_index) i: u32) -> SmaaVsOut {
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i >> 1u) * 4 - 1);
    var out: SmaaVsOut;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

// --- First pass: luma edge detection

fn smaa_luma(px: vec2<i32>) -> f32 {
    let q = clamp(px, vec2<i32>(0), vec2<i32>(sp.metrics.zw) - vec2<i32>(1));
    return dot(textureLoad(t_in, q, 0).rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
}

@fragment
fn fs_smaa_edges(in: SmaaVsOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.pos.xy);
    let l = smaa_luma(px);
    let l_left = smaa_luma(px + vec2<i32>(-1, 0));
    let l_top = smaa_luma(px + vec2<i32>(0, -1));
    let delta_xy = abs(l - vec2<f32>(l_left, l_top));
    var edges = step(vec2<f32>(SMAA_THRESHOLD), delta_xy);
    if (dot(edges, vec2<f32>(1.0)) == 0.0) {
        discard;
    }
    let l_right = smaa_luma(px + vec2<i32>(1, 0));
    let l_bottom = smaa_luma(px + vec2<i32>(0, 1));
    var max_delta = max(delta_xy, abs(l - vec2<f32>(l_right, l_bottom)));
    let l_leftleft = smaa_luma(px + vec2<i32>(-2, 0));
    let l_toptop = smaa_luma(px + vec2<i32>(0, -2));
    max_delta = max(max_delta, abs(vec2<f32>(l_left, l_top) - vec2<f32>(l_leftleft, l_toptop)));
    let final_delta = max(max_delta.x, max_delta.y);
    // local contrast adaptation
    edges = edges * step(vec2<f32>(final_delta), SMAA_LOCAL_CONTRAST_ADAPTATION_FACTOR * delta_xy);
    return vec4<f32>(edges, 0.0, 0.0);
}

// --- Second pass: blending weights

fn smaa_e(uv: vec2<f32>) -> vec2<f32> {
    return textureSampleLevel(t_in, s_lin, uv, 0.0).rg;
}

fn smaa_e_off(uv: vec2<f32>, off: vec2<f32>) -> vec2<f32> {
    return textureSampleLevel(t_in, s_lin, uv + off * sp.metrics.xy, 0.0).rg;
}

fn smaa_decode_diag2(e_in: vec2<f32>) -> vec2<f32> {
    var e = e_in;
    e.x = e.x * abs(5.0 * e.x - 5.0 * 0.75);
    return round(e);
}

fn smaa_decode_diag4(e_in: vec4<f32>) -> vec4<f32> {
    var e = e_in;
    let rb = vec2<f32>(e.x, e.z) * abs(5.0 * vec2<f32>(e.x, e.z) - 5.0 * 0.75);
    e.x = rb.x;
    e.z = rb.y;
    return round(e);
}

struct SmaaDiag {
    // xy: the search's coord.zw (its length, whether it ended on an edge)
    d: vec2<f32>,
    end: vec2<f32>,
};

fn smaa_search_diag1(uv: vec2<f32>, dir: vec2<f32>) -> SmaaDiag {
    var coord = vec4<f32>(uv, -1.0, 1.0);
    let t = vec3<f32>(sp.metrics.xy, 1.0);
    var e = vec2<f32>(0.0);
    while (coord.z < f32(SMAA_MAX_SEARCH_STEPS_DIAG - 1) && coord.w > 0.9) {
        let xyz = t * vec3<f32>(dir, 1.0) + coord.xyz;
        coord = vec4<f32>(xyz, coord.w);
        e = smaa_e(coord.xy);
        coord.w = dot(e, vec2<f32>(0.5));
    }
    return SmaaDiag(coord.zw, e);
}

fn smaa_search_diag2(uv: vec2<f32>, dir: vec2<f32>) -> SmaaDiag {
    var coord = vec4<f32>(uv, -1.0, 1.0);
    coord.x = coord.x + 0.25 * sp.metrics.x;
    let t = vec3<f32>(sp.metrics.xy, 1.0);
    var e = vec2<f32>(0.0);
    while (coord.z < f32(SMAA_MAX_SEARCH_STEPS_DIAG - 1) && coord.w > 0.9) {
        let xyz = t * vec3<f32>(dir, 1.0) + coord.xyz;
        coord = vec4<f32>(xyz, coord.w);
        e = smaa_decode_diag2(smaa_e(coord.xy));
        coord.w = dot(e, vec2<f32>(0.5));
    }
    return SmaaDiag(coord.zw, e);
}

fn smaa_area_diag(dist: vec2<f32>, e: vec2<f32>, offset: f32) -> vec2<f32> {
    var tc = vec2<f32>(SMAA_AREATEX_MAX_DISTANCE_DIAG) * e + dist;
    tc = SMAA_AREATEX_PIXEL_SIZE * tc + 0.5 * SMAA_AREATEX_PIXEL_SIZE;
    tc.x = tc.x + 0.5;
    tc.y = tc.y + SMAA_AREATEX_SUBTEX_SIZE * offset;
    return textureSampleLevel(t_area, s_lin, tc, 0.0).rg;
}

fn smaa_diag_weights(uv: vec2<f32>, e: vec2<f32>) -> vec2<f32> {
    var weights = vec2<f32>(0.0);
    var d = vec4<f32>(0.0);
    if (e.x > 0.0) {
        let s = smaa_search_diag1(uv, vec2<f32>(-1.0, 1.0));
        d.x = s.d.x + f32(s.end.y > 0.9);
        d.z = s.d.y;
    }
    let s1 = smaa_search_diag1(uv, vec2<f32>(1.0, -1.0));
    d.y = s1.d.x;
    d.w = s1.d.y;
    if (d.x + d.y > 2.0) {
        let coords = vec4<f32>(-d.x + 0.25, d.x, d.y, -d.y - 0.25) * sp.metrics.xyxy + uv.xyxy;
        let raw = vec4<f32>(smaa_e_off(coords.xy, vec2<f32>(-1.0, 0.0)), smaa_e_off(coords.zw, vec2<f32>(1.0, 0.0)));
        // (c.yxwz = decode(c.xyzw))
        let dec = smaa_decode_diag4(raw);
        let c = vec4<f32>(dec.y, dec.x, dec.w, dec.z);
        var cc = 2.0 * vec2<f32>(c.x, c.z) + vec2<f32>(c.y, c.w);
        cc = select(cc, vec2<f32>(0.0), vec2<f32>(d.z, d.w) >= vec2<f32>(0.9));
        weights = weights + smaa_area_diag(d.xy, cc, 0.0);
    }
    let s2 = smaa_search_diag2(uv, vec2<f32>(-1.0, -1.0));
    d.x = s2.d.x;
    d.z = s2.d.y;
    if (smaa_e_off(uv, vec2<f32>(1.0, 0.0)).x > 0.0) {
        let s3 = smaa_search_diag2(uv, vec2<f32>(1.0, 1.0));
        d.y = s3.d.x + f32(s3.end.y > 0.9);
        d.w = s3.d.y;
    } else {
        d.y = 0.0;
        d.w = 0.0;
    }
    if (d.x + d.y > 2.0) {
        let coords = vec4<f32>(-d.x, -d.x, d.y, d.y) * sp.metrics.xyxy + uv.xyxy;
        let gr = smaa_e_off(coords.zw, vec2<f32>(1.0, 0.0));
        let c = vec4<f32>(
            smaa_e_off(coords.xy, vec2<f32>(-1.0, 0.0)).y,
            smaa_e_off(coords.xy, vec2<f32>(0.0, -1.0)).x,
            gr.y,
            gr.x,
        );
        var cc = 2.0 * vec2<f32>(c.x, c.z) + vec2<f32>(c.y, c.w);
        cc = select(cc, vec2<f32>(0.0), vec2<f32>(d.z, d.w) >= vec2<f32>(0.9));
        weights = weights + smaa_area_diag(d.xy, cc, 0.0).yx;
    }
    return weights;
}

fn smaa_search_length(e: vec2<f32>, offset: f32) -> f32 {
    var scale = SMAA_SEARCHTEX_SIZE * vec2<f32>(0.5, -1.0);
    var bias = SMAA_SEARCHTEX_SIZE * vec2<f32>(offset, 1.0);
    scale = scale + vec2<f32>(-1.0, 1.0);
    bias = bias + vec2<f32>(0.5, -0.5);
    scale = scale / SMAA_SEARCHTEX_PACKED_SIZE;
    bias = bias / SMAA_SEARCHTEX_PACKED_SIZE;
    return textureSampleLevel(t_search, s_lin, scale * e + bias, 0.0).r;
}

fn smaa_search_x_left(uv_in: vec2<f32>, end: f32) -> f32 {
    var uv = uv_in;
    var e = vec2<f32>(0.0, 1.0);
    while (uv.x > end && e.y > 0.8281 && e.x == 0.0) {
        e = smaa_e(uv);
        uv = -vec2<f32>(2.0, 0.0) * sp.metrics.xy + uv;
    }
    let offset = -(255.0 / 127.0) * smaa_search_length(e, 0.0) + 3.25;
    return sp.metrics.x * offset + uv.x;
}

fn smaa_search_x_right(uv_in: vec2<f32>, end: f32) -> f32 {
    var uv = uv_in;
    var e = vec2<f32>(0.0, 1.0);
    while (uv.x < end && e.y > 0.8281 && e.x == 0.0) {
        e = smaa_e(uv);
        uv = vec2<f32>(2.0, 0.0) * sp.metrics.xy + uv;
    }
    let offset = -(255.0 / 127.0) * smaa_search_length(e, 0.5) + 3.25;
    return -sp.metrics.x * offset + uv.x;
}

fn smaa_search_y_up(uv_in: vec2<f32>, end: f32) -> f32 {
    var uv = uv_in;
    var e = vec2<f32>(1.0, 0.0);
    while (uv.y > end && e.x > 0.8281 && e.y == 0.0) {
        e = smaa_e(uv);
        uv = -vec2<f32>(0.0, 2.0) * sp.metrics.xy + uv;
    }
    let offset = -(255.0 / 127.0) * smaa_search_length(e.yx, 0.0) + 3.25;
    return sp.metrics.y * offset + uv.y;
}

fn smaa_search_y_down(uv_in: vec2<f32>, end: f32) -> f32 {
    var uv = uv_in;
    var e = vec2<f32>(1.0, 0.0);
    while (uv.y < end && e.x > 0.8281 && e.y == 0.0) {
        e = smaa_e(uv);
        uv = vec2<f32>(0.0, 2.0) * sp.metrics.xy + uv;
    }
    let offset = -(255.0 / 127.0) * smaa_search_length(e.yx, 0.5) + 3.25;
    return -sp.metrics.y * offset + uv.y;
}

fn smaa_area(dist: vec2<f32>, e1: f32, e2: f32, offset: f32) -> vec2<f32> {
    var tc = vec2<f32>(SMAA_AREATEX_MAX_DISTANCE) * round(4.0 * vec2<f32>(e1, e2)) + dist;
    tc = SMAA_AREATEX_PIXEL_SIZE * tc + 0.5 * SMAA_AREATEX_PIXEL_SIZE;
    tc.y = SMAA_AREATEX_SUBTEX_SIZE * offset + tc.y;
    return textureSampleLevel(t_area, s_lin, tc, 0.0).rg;
}

fn smaa_corner_h(w: vec2<f32>, tc: vec4<f32>, d: vec2<f32>) -> vec2<f32> {
    let left_right = step(d.xy, d.yx);
    var rounding = (1.0 - SMAA_CORNER_ROUNDING_NORM) * left_right;
    rounding = rounding / (left_right.x + left_right.y);
    var factor = vec2<f32>(1.0);
    factor.x = factor.x - rounding.x * smaa_e_off(tc.xy, vec2<f32>(0.0, 1.0)).x;
    factor.x = factor.x - rounding.y * smaa_e_off(tc.zw, vec2<f32>(1.0, 1.0)).x;
    factor.y = factor.y - rounding.x * smaa_e_off(tc.xy, vec2<f32>(0.0, -2.0)).x;
    factor.y = factor.y - rounding.y * smaa_e_off(tc.zw, vec2<f32>(1.0, -2.0)).x;
    return w * clamp(factor, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn smaa_corner_v(w: vec2<f32>, tc: vec4<f32>, d: vec2<f32>) -> vec2<f32> {
    let left_right = step(d.xy, d.yx);
    var rounding = (1.0 - SMAA_CORNER_ROUNDING_NORM) * left_right;
    rounding = rounding / (left_right.x + left_right.y);
    var factor = vec2<f32>(1.0);
    factor.x = factor.x - rounding.x * smaa_e_off(tc.xy, vec2<f32>(1.0, 0.0)).y;
    factor.x = factor.x - rounding.y * smaa_e_off(tc.zw, vec2<f32>(1.0, 1.0)).y;
    factor.y = factor.y - rounding.x * smaa_e_off(tc.xy, vec2<f32>(-2.0, 0.0)).y;
    factor.y = factor.y - rounding.y * smaa_e_off(tc.zw, vec2<f32>(-2.0, 1.0)).y;
    return w * clamp(factor, vec2<f32>(0.0), vec2<f32>(1.0));
}

@fragment
fn fs_smaa_weights(in: SmaaVsOut) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let pixcoord = uv * sp.metrics.zw;
    // (the searches' starts between the edges, to fetch four at once, and their ends)
    let off0 = sp.metrics.xyxy * vec4<f32>(-0.25, -0.125, 1.25, -0.125) + uv.xyxy;
    let off1 = sp.metrics.xyxy * vec4<f32>(-0.125, -0.25, -0.125, 1.25) + uv.xyxy;
    let off2 = sp.metrics.xxyy * vec4<f32>(-2.0, 2.0, -2.0, 2.0) * f32(SMAA_MAX_SEARCH_STEPS)
        + vec4<f32>(off0.x, off0.z, off1.y, off1.w);
    var weights = vec4<f32>(0.0);
    var e = smaa_e(uv);
    if (e.y > 0.0) {
        // edge at the north: diagonals first, which have a west edge as well
        let diag = smaa_diag_weights(uv, e);
        weights = vec4<f32>(diag, weights.zw);
        if (diag.x == -diag.y) {
            var coords = vec3<f32>(0.0);
            coords.x = smaa_search_x_left(off0.xy, off2.x);
            coords.y = off1.y;
            var d = vec2<f32>(coords.x, 0.0);
            let e1 = smaa_e(coords.xy).x;
            coords.z = smaa_search_x_right(off0.zw, off2.y);
            d.y = coords.z;
            d = abs(round(sp.metrics.zz * d - pixcoord.xx));
            let e2 = smaa_e_off(coords.zy, vec2<f32>(1.0, 0.0)).x;
            var w = smaa_area(sqrt(d), e1, e2, 0.0);
            coords.y = uv.y;
            w = smaa_corner_h(w, coords.xyzy, d);
            weights = vec4<f32>(w, weights.zw);
        } else {
            // (a diagonal: no vertical search)
            e.x = 0.0;
        }
    }
    if (e.x > 0.0) {
        // edge at the west
        var coords = vec3<f32>(0.0);
        coords.y = smaa_search_y_up(off1.xy, off2.z);
        coords.x = off0.x;
        var d = vec2<f32>(coords.y, 0.0);
        let e1 = smaa_e(coords.xy).y;
        coords.z = smaa_search_y_down(off1.zw, off2.w);
        d.y = coords.z;
        d = abs(round(sp.metrics.ww * d - pixcoord.yy));
        let e2 = smaa_e_off(coords.xz, vec2<f32>(0.0, 1.0)).y;
        var w = smaa_area(sqrt(d), e1, e2, 0.0);
        coords.x = uv.x;
        w = smaa_corner_v(w, coords.xyxz, d);
        weights = vec4<f32>(weights.xy, w);
    }
    return weights;
}
