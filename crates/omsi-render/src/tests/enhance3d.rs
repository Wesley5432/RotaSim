use super::*;

fn block(renderer: &mut Renderer, scene: &mut Scene, c: Vec3, h: Vec3, rgba: [f32; 4]) {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    for axis in 0..3 {
        for sign in [-1.0f32, 1.0] {
            let mut n = Vec3::ZERO;
            n[axis] = sign;
            let (u, v) = match axis {
                0 => (Vec3::Y, Vec3::Z),
                1 => (Vec3::Z, Vec3::X),
                _ => (Vec3::X, Vec3::Y),
            };
            let base = positions.len() as u32;
            for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                positions.push(c + n * h + u * h * a + v * h * b);
                normals.push(n);
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    let count = indices.len() as u32;
    let mesh = renderer.add_mesh(
        scene,
        &MeshData {
            uvs: vec![glam::Vec2::ZERO; positions.len()],
            positions,
            normals,
            ranges: vec![(0, count, 0)],
            indices,
            one_sided: false,
        },
    );
    let mat = renderer.add_material(scene, None, AlphaMode::Opaque, rgba, false);
    renderer.add_instance(scene, mesh, DVec3::ZERO, Mat4::IDENTITY, vec![mat]);
}

/// The window's picture of a sunlit street corner (a red wall, a green hedge, a grey ground)
/// with the 3D enhancement at `strength`, and the device's errors.
fn picture(strength: f32) -> (Vec<u8>, Vec<String>) {
    let adapter = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let mut renderer = pollster::block_on(Renderer::new_with(
        &adapter,
        None,
        Some(wgpu::TextureFormat::Rgba8UnormSrgb),
        RenderOptions {
            msaa: 1,
            ssao: true,
            shadow_size: 1024,
            fxaa: false,
            render_scale: 1.0,
            no_enhanced: false,
            ..Default::default()
        },
    ))
    .expect("test renderer");
    let mut scene = renderer.new_scene();
    block(
        &mut renderer,
        &mut scene,
        Vec3::new(0.0, 0.0, -0.5),
        Vec3::new(60.0, 60.0, 0.5),
        [0.5, 0.5, 0.5, 1.0],
    );
    block(
        &mut renderer,
        &mut scene,
        Vec3::new(3.0, 12.0, 2.0),
        Vec3::new(3.0, 0.5, 2.0),
        [0.8, 0.2, 0.1, 1.0],
    );
    block(
        &mut renderer,
        &mut scene,
        Vec3::new(-3.0, 9.0, 0.6),
        Vec3::new(2.0, 0.6, 0.6),
        [0.15, 0.45, 0.1, 1.0],
    );
    let camera = Camera {
        position: DVec3::new(0.0, 0.0, 1.8),
        yaw: 0.0,
        pitch: -6.0,
        roll: 0.0,
        fov_deg: 70.0,
        near: 0.1,
        far: 1000.0,
    };
    let lighting = Lighting {
        enhanced: true,
        shadows: true,
        sun_dir: Vec3::new(0.3, 0.8, 0.5).normalize(),
        ..Default::default()
    };
    renderer.set_enhance_3d(strength);
    let (w, h) = (256, 144);
    let tex = renderer.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("3d enhancement test"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&Default::default());
    let scopes = [
        renderer
            .device
            .push_error_scope(wgpu::ErrorFilter::Validation),
        renderer
            .device
            .push_error_scope(wgpu::ErrorFilter::Internal),
    ];
    for _ in 0..4 {
        renderer.render_window(&mut scene, &view, w, h, &camera, &lighting);
    }
    let mut errors = Vec::new();
    for s in scopes.into_iter().rev() {
        if let Some(e) = pollster::block_on(s.pop()) {
            errors.push(e.to_string());
        }
    }
    let px = renderer
        .read_texture(&tex, wgpu::TextureAspect::All)
        .expect("readback");
    if let Some(dir) = std::env::var_os("RENDER_SMOKE_PNG") {
        let path = std::path::PathBuf::from(dir).join(format!("enhance3d_{strength}.png"));
        let _ = image::RgbaImage::from_raw(w, h, px.clone()).map(|i| i.save(path));
    }
    (px, errors)
}

/// The 3D enhancement draws on the window's Enhanced picture without a device error, and
/// changes it a little - not the whole picture over.
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn the_3d_enhancement_touches_up_the_picture() {
    let (off, errors_off) = picture(0.0);
    let (on, errors_on) = picture(1.0);
    assert!(errors_off.is_empty(), "off: {errors_off:?}");
    assert!(errors_on.is_empty(), "on: {errors_on:?}");
    let (mut changed, mut sum) = (0usize, 0u64);
    for (a, b) in off.chunks(4).zip(on.chunks(4)) {
        let d: u32 = (0..3).map(|k| a[k].abs_diff(b[k]) as u32).sum();
        sum += d as u64;
        if d > 3 {
            changed += 1;
        }
    }
    let n = off.len() / 4;
    let mean = sum as f64 / n as f64;
    println!("changed {changed} of {n} pixels, mean difference {mean:.2}");
    assert!(
        changed > n / 100,
        "the enhancement changed nothing ({changed} of {n})"
    );
    assert!(
        mean < 25.0,
        "the enhancement made another picture (mean {mean:.2})"
    );
}
