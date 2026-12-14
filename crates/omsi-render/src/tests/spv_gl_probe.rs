//! TEMPORARY diagnosis (frente 5): which OpenGL rewrite of the scene shader makes naga's
//! SPIR-V writer panic ("Expression is not cached"). Removed once the cause is fixed.

use super::*;

fn spv_panics(src: &str) -> Vec<String> {
    let module = naga::front::wgsl::parse_str(src).expect("parse");
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .expect("valid");
    let (module, info) = naga::back::pipeline_constants::process_overrides(
        &module,
        &info,
        None,
        &Default::default(),
    )
    .expect("overrides");
    let (module, info) = (module.into_owned(), info.into_owned());
    let mut bad = Vec::new();
    for entry in &module.entry_points {
        if !entry.name.starts_with("fs_enhanced") && entry.name != "fs_puddle_vehicle" {
            continue;
        }
        let pipeline = naga::back::spv::PipelineOptions {
            shader_stage: entry.stage,
            entry_point: entry.name.clone(),
        };
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            naga::back::spv::write_vec(&module, &info, &Default::default(), Some(&pipeline))
        }));
        if !matches!(r, Ok(Ok(_))) {
            bad.push(entry.name.clone());
        }
    }
    bad
}

fn stub(src: &str, head: &str, value: &str) -> String {
    let Some(start) = src.find(head) else {
        return format!("{src}\n// stub head not found: {head}");
    };
    let open = start + head.len();
    let mut depth = 1;
    let mut end = open;
    for (i, c) in src[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = open + i;
                    break;
                }
            }
            _ => {}
        }
    }
    format!("{}\n    return {value};\n{}", &src[..open], &src[end..])
}

#[test]
fn which_gl_rewrite_breaks_spirv() {
    let base = crate::shaders::scene_shader_for(false, ArrayPath::VertexTextures);
    let full_gl = crate::shaders::scene_shader_for(true, ArrayPath::VertexTextures);
    let clamped = |t: &str, bias: &str| {
        format!(
            "textureSampleBias({t}, s_diffuse, clamp(uv, 0.5 / vec2<f32>(textureDimensions({t})), \
             vec2<f32>(1.0) - 0.5 / vec2<f32>(textureDimensions({t}))), {bias})"
        )
    };
    let edits: Vec<(&str, Box<dyn Fn(&str) -> String>)> = vec![
        (
            "tree_card_fade",
            Box::new(|s: &str| stub(s, "fn tree_card_fade(world: vec3<f32>) -> f32 {", "1.0")),
        ),
        (
            "tree_crown_normal",
            Box::new(|s: &str| {
                stub(
                    s,
                    "fn tree_crown_normal(local: vec3<f32>, m: mat4x4<f32>, up: vec3<f32>) -> vec3<f32> {",
                    "up",
                )
            }),
        ),
        (
            "t_trans",
            Box::new(move |s: &str| {
                s.replace(
                    "textureSampleBias(t_trans, s_tile, uv, bias)",
                    &clamped("t_trans", "bias"),
                )
            }),
        ),
        (
            "t_night",
            Box::new(move |s: &str| {
                s.replace(
                    "textureSampleBias(t_night, s_tile, uv, camera.lod.x)",
                    &clamped("t_night", "camera.lod.x"),
                )
            }),
        ),
        (
            "ao",
            Box::new(|s: &str| s.replace("ao = ao_at(in.clip.xy, in.world);", "ao = 1.0;")),
        ),
        (
            "ag",
            Box::new(|s: &str| {
                s.replace(
                    "let ag = ao_gi_at(in.clip.xy, in.world, surface_rt);",
                    "let ag = vec4<f32>(1.0, 0.0, 0.0, 0.0);",
                )
            }),
        ),
        (
            "rt_at",
            Box::new(|s: &str| {
                s.replace(
                    "rt_at(in.clip.xy, in.world)",
                    "vec4<f32>(1.0, 0.0, -1.0, 0.0)",
                )
            }),
        ),
        (
            "gi_at",
            Box::new(|s: &str| {
                s.replace(
                    "gi_at(in.clip.xy, in.world)",
                    "vec4<f32>(0.0, 0.0, 0.0, -1.0)",
                )
            }),
        ),
    ];
    let mut report = vec![
        format!("base (Vulkan form): {:?}", spv_panics(&base)),
        format!("full GL form: {:?}", spv_panics(&full_gl)),
    ];
    for (name, edit) in &edits {
        let one = edit(&base);
        report.push(format!(
            "only {name} (changed: {}): {:?}",
            one != base,
            spv_panics(&one)
        ));
    }
    for (skip, _) in &edits {
        let mut s = base.clone();
        for (name, edit) in &edits {
            if name != skip {
                s = edit(&s);
            }
        }
        report.push(format!("all but {skip}: {:?}", spv_panics(&s)));
    }
    let diff: Vec<String> = full_gl
        .lines()
        .zip(base.lines())
        .filter(|(a, b)| a != b)
        .take(40)
        .map(|(a, b)| format!("GL  {a}\nVK  {b}"))
        .collect();
    report.push(format!("first differing lines:\n{}", diff.join("\n")));
    panic!("PROBE\n{}", report.join("\n"));
}
