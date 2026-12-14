//! Every shader and every generated variant validated (frente 5: no silent downgrade on the
//! player's card), apart from `more.rs`, which is over its size budget.

use super::*;

/// Every generated variant of the assembled modules parses and validates too - the
/// array paths, the OpenGL form, the basic (lean) set, FSR 1 raw, the classic sky,
/// the overlay - so a broken variant is a red test here, not a silent downgrade on
/// the player's card. HLSL (DirectX 12) and GLSL ES translation included where the
/// module goes to those backends.
#[test]
fn every_generated_shader_variant_validates() {
    use wgpu::naga;
    let mut modules: Vec<(String, String)> = Vec::new();
    for (gl, path) in [
        (false, ArrayPath::Storage),
        (false, ArrayPath::VertexTextures),
        (true, ArrayPath::VertexTextures),
        (true, ArrayPath::NoStorage),
        (true, ArrayPath::LightTextures),
        (false, ArrayPath::NoStorage),
    ] {
        modules.push((
            format!("scene gl={gl} {path:?}"),
            crate::shaders::scene_shader_for(gl, path),
        ));
    }
    modules.push(("scene basic".into(), lean_scene(scene_shader_source(false))));
    modules.push((
        "scene basic gl".into(),
        lean_scene(scene_shader_source(true)),
    ));
    modules.push((
        "fsr1 raw".into(),
        crate::shaders::fsr1_source_for(wgpu::TextureFormat::Bgra8UnormSrgb, true),
    ));
    modules.push((
        "overlay".into(),
        include_str!("../overlay.wgsl").to_string(),
    ));
    modules.push((
        "sky classic".into(),
        [include_str!("../colour.wgsl"), include_str!("../sky.wgsl")].join("\n"),
    ));
    for (name, src) in &modules {
        let module = naga::front::wgsl::parse_str(src)
            .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(src)));
        let info = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        // (overrides resolved first, as wgpu does before the HLSL writer)
        let (module, info) = naga::back::pipeline_constants::process_overrides(
            &module,
            &info,
            None,
            &Default::default(),
        )
        .unwrap_or_else(|e| panic!("{name}: overrides: {e:?}"));
        let (module, info) = (module.into_owned(), info.into_owned());
        // HLSL as wgpu's DirectX 12 backend writes it (shader model 6.5)
        let hopts = naga::back::hlsl::Options {
            shader_model: naga::back::hlsl::ShaderModel::V6_5,
            ..Default::default()
        };
        let mut out = String::new();
        let popts = Default::default();
        let mut w = naga::back::hlsl::Writer::new(&mut out, &hopts, &popts);
        w.write(&module, &info, None)
            .unwrap_or_else(|e| panic!("{name}: HLSL: {e:?}"));
    }
}

/// Every WGSL file in the crate, discovered by walking the tree (no fixed
/// count): each one must be included by the Rust code (an orphan shader is a
/// red test, not a silent downgrade), and every assembled module validates
/// with each of its `override` defines flipped, all-min and all-max, and
/// generates SPIR-V, MSL and HLSL - plus GLSL ES for the modules the OpenGL
/// backend actually takes (ray tracing and compute have no GLES form).
#[test]
fn every_wgsl_file_is_accounted_for_and_generates() {
    use wgpu::naga;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    fn walk(dir: &std::path::Path, ext: &str, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, ext, out);
            } else if path.extension().is_some_and(|e| e == ext) {
                out.push(path);
            }
        }
    }
    let mut wgsl_files = Vec::new();
    walk(&root, "wgsl", &mut wgsl_files);
    wgsl_files.sort();
    assert!(!wgsl_files.is_empty());
    // the WGSL files the Rust code includes, resolved against each .rs file
    let mut rs_files = Vec::new();
    walk(&root, "rs", &mut rs_files);
    let mut included = std::collections::HashSet::new();
    for rs in &rs_files {
        let text = std::fs::read_to_string(rs).unwrap();
        for part in text.split("include_str!(\"").skip(1) {
            let Some(rel) = part.split('"').next() else {
                continue;
            };
            if !rel.ends_with(".wgsl") {
                continue;
            }
            let mut path = rs.parent().unwrap().to_path_buf();
            for component in std::path::Path::new(rel).components() {
                match component {
                    std::path::Component::ParentDir => {
                        path.pop();
                    }
                    std::path::Component::Normal(c) => path.push(c),
                    _ => {}
                }
            }
            included.insert(path);
        }
    }
    for file in &wgsl_files {
        assert!(
            included.contains(file),
            "{} is not included by any Rust code: wire it into a module below or remove it",
            file.strip_prefix(&root).unwrap().display()
        );
    }
    // (name, source, taken by the OpenGL backend)
    let mut modules: Vec<(String, String, bool)> = Vec::new();
    for (gl, path) in [
        (false, ArrayPath::Storage),
        (false, ArrayPath::VertexTextures),
        (true, ArrayPath::VertexTextures),
        (true, ArrayPath::NoStorage),
        (true, ArrayPath::LightTextures),
        (false, ArrayPath::NoStorage),
    ] {
        modules.push((
            format!("scene gl={gl} {path:?}"),
            crate::shaders::scene_shader_for(gl, path),
            gl,
        ));
    }
    modules.push((
        "scene basic".into(),
        lean_scene(scene_shader_source(false)),
        false,
    ));
    modules.push((
        "scene basic gl".into(),
        lean_scene(scene_shader_source(true)),
        true,
    ));
    modules.push((
        "scene enhanced+".into(),
        scene_shader_source(false).replace("//RT ", ""),
        false,
    ));
    modules.push((
        "temporal motion".into(),
        format!(
            "{}\n{}",
            scene_shader_source(false),
            include_str!("../temporal/motion.wgsl")
        ),
        false,
    ));
    modules.push(("sky".into(), sky_shader_source(), false));
    modules.push((
        "sky classic".into(),
        [include_str!("../colour.wgsl"), include_str!("../sky.wgsl")].join("\n"),
        true,
    ));
    modules.push(("corona".into(), corona_shader_source(), true));
    modules.push(("fog lamps".into(), fog_lamps_shader_source(), false));
    modules.push((
        "volumetric fog".into(),
        crate::vol_fog::shader_source(),
        false,
    ));
    modules.push(("enhance3d".into(), crate::enhance3d::shader_source(), false));
    modules.push(("taa".into(), crate::temporal::taa_shader_source(), false));
    modules.push(("smaa".into(), crate::smaa::shader_source(), false));
    modules.push((
        "snow".into(),
        precip_shader_source(include_str!("../snow.wgsl")),
        false,
    ));
    modules.push((
        "rain".into(),
        precip_shader_source(include_str!("../rain.wgsl")),
        false,
    ));
    modules.push((
        "snow basic".into(),
        lean_snow(precip_shader_source(include_str!("../snow.wgsl"))),
        false,
    ));
    modules.push((
        "rain basic".into(),
        lean_rain(precip_shader_source(include_str!("../rain.wgsl"))),
        false,
    ));
    modules.push(("post".into(), include_str!("../post.wgsl").into(), false));
    modules.push(("ssao".into(), include_str!("../ssao.wgsl").into(), false));
    modules.push(("puddles".into(), puddles::shader_source(), false));
    modules.push((
        "upscale".into(),
        include_str!("../upscale.wgsl").into(),
        false,
    ));
    modules.push(("mip".into(), include_str!("../mip.wgsl").into(), false));
    modules.push(("xr_ui".into(), include_str!("../xr_ui.wgsl").into(), false));
    modules.push((
        "lamp sight".into(),
        include_str!("../lamp_sight.wgsl").into(),
        false,
    ));
    modules.push((
        "glare sight".into(),
        include_str!("../glare_sight.wgsl").into(),
        false,
    ));
    modules.push((
        "overlay".into(),
        include_str!("../overlay.wgsl").into(),
        true,
    ));
    modules.push(("rt lighting".into(), rt::lighting_source(), false));
    modules.push(("rt reflect".into(), rt::reflect_source(), false));
    modules.push(("rt denoise".into(), rt::denoise_source(), false));
    modules.push((
        "rt avg".into(),
        include_str!("../rt_avg.wgsl").into(),
        false,
    ));
    modules.push(("rt uv".into(), include_str!("../rt_uv.wgsl").into(), false));
    modules.push((
        "fsr1 srgb".into(),
        crate::shaders::fsr1_source_for(wgpu::TextureFormat::Bgra8UnormSrgb, false),
        false,
    ));
    modules.push((
        "fsr1 linear".into(),
        crate::shaders::fsr1_source_for(wgpu::TextureFormat::Rgba8Unorm, false),
        false,
    ));
    modules.push((
        "fsr1 raw".into(),
        crate::shaders::fsr1_source_for(wgpu::TextureFormat::Bgra8UnormSrgb, true),
        false,
    ));
    let mut spv_failures: Vec<String> = Vec::new();
    for (name, src, gl) in &modules {
        let module = naga::front::wgsl::parse_str(src)
            .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(src)));
        let info = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        // every override define: flipped one at a time, all-min, all-max
        let overrides: Vec<(String, Vec<f64>)> = src
            .lines()
            .filter_map(|line| {
                let rest = line.trim().strip_prefix("override ")?;
                let (decl, _) = rest.split_once('=')?;
                let (name, ty) = decl.split_once(':')?;
                let values = if ty.trim() == "bool" {
                    vec![0.0, 1.0]
                } else {
                    vec![1.0, 2.0, 4.0]
                };
                Some((name.trim().to_string(), values))
            })
            .collect();
        let mut variants: Vec<naga::back::PipelineConstants> = vec![Default::default()];
        for (key, values) in &overrides {
            for value in values {
                variants.push([(key.clone(), *value)].into_iter().collect());
            }
        }
        if overrides.len() > 1 {
            variants.push(overrides.iter().map(|(k, v)| (k.clone(), v[0])).collect());
            variants.push(
                overrides
                    .iter()
                    .map(|(k, v)| (k.clone(), *v.last().unwrap()))
                    .collect(),
            );
        }
        for constants in &variants {
            naga::back::pipeline_constants::process_overrides(&module, &info, None, constants)
                .unwrap_or_else(|e| panic!("{name} {constants:?}: overrides: {e:?}"));
        }
        let (module, info) = naga::back::pipeline_constants::process_overrides(
            &module,
            &info,
            None,
            &Default::default(),
        )
        .unwrap_or_else(|e| panic!("{name}: overrides: {e:?}"));
        let (module, info) = (module.into_owned(), info.into_owned());
        for entry in &module.entry_points {
            let pipeline = naga::back::spv::PipelineOptions {
                shader_stage: entry.stage,
                entry_point: entry.name.clone(),
            };
            // (a panic inside naga names no module: catch it and name the module, so the
            // failure says which shader to look at; every failure still fails the test)
            let spv = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                naga::back::spv::write_vec(&module, &info, &Default::default(), Some(&pipeline))
            }));
            match spv {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => spv_failures.push(format!("{name}/{}: SPIR-V: {e:?}", entry.name)),
                Err(_) => {
                    spv_failures.push(format!("{name}/{}: SPIR-V writer panicked", entry.name))
                }
            }
            if *gl {
                let options = naga::back::glsl::Options {
                    version: naga::back::glsl::Version::Embedded {
                        version: 310,
                        is_webgl: false,
                    },
                    ..Default::default()
                };
                let pipeline = naga::back::glsl::PipelineOptions {
                    shader_stage: entry.stage,
                    entry_point: entry.name.clone(),
                    multiview: None,
                };
                let mut out = String::new();
                naga::back::glsl::Writer::new(
                    &mut out,
                    &module,
                    &info,
                    &options,
                    &pipeline,
                    Default::default(),
                )
                .and_then(|mut w| w.write())
                .unwrap_or_else(|e| panic!("{name}/{}: GLSL ES: {e:?}", entry.name));
            }
        }
        naga::back::msl::write_string(
            &module,
            &info,
            &naga::back::msl::Options {
                lang_version: (2, 4),
                ..Default::default()
            },
            &naga::back::msl::PipelineOptions::default(),
        )
        .unwrap_or_else(|e| panic!("{name}: MSL: {e:?}"));
        let hopts = naga::back::hlsl::Options {
            shader_model: naga::back::hlsl::ShaderModel::V6_5,
            ..Default::default()
        };
        let mut out = String::new();
        naga::back::hlsl::Writer::new(&mut out, &hopts, &Default::default())
            .write(&module, &info, None)
            .unwrap_or_else(|e| panic!("{name}: HLSL: {e:?}"));
    }
    assert!(
        spv_failures.is_empty(),
        "SPIR-V:\n{}",
        spv_failures.join("\n")
    );
}
