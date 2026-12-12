use super::fsr::{camera, rails_scene};
use super::*;

/// The rails drawn as the window is (the anti-aliasing pass is the window's own): with FXAA's
/// pass on when `aa`, SMAA in its place when `smaa`, in Enhanced or the plain graphics.
fn window_picture(aa: bool, smaa: bool, enhanced: bool, msaa: u32, (w, h): (u32, u32)) -> Vec<u8> {
    let lighting = Lighting {
        enhanced,
        shadows: false,
        fog_density: 0.0,
        ..Default::default()
    };
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let mut r = pollster::block_on(Renderer::new_with(
        &instance,
        None,
        Some(wgpu::TextureFormat::Rgba8UnormSrgb),
        RenderOptions {
            msaa,
            ssao: false,
            shadow_size: 1024,
            fxaa: aa,
            render_scale: 1.0,
            no_enhanced: false,
            ..Default::default()
        },
    ))
    .expect("test renderer");
    r.set_smaa(smaa);
    let mut scene = rails_scene(&mut r);
    let tex = r.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("smaa test"),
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
        r.device.push_error_scope(wgpu::ErrorFilter::Validation),
        r.device.push_error_scope(wgpu::ErrorFilter::Internal),
    ];
    // (a few frames: the exposure settles the same way with and without SMAA)
    for _ in 0..4 {
        r.render_window(&mut scene, &view, w, h, &camera(), &lighting);
    }
    for s in scopes.into_iter().rev() {
        if let Some(e) = pollster::block_on(s.pop()) {
            panic!("a device error: {e}");
        }
    }
    if smaa && (enhanced || !crate::gl_backend()) {
        assert!(
            matches!(r.smaa, crate::smaa::Slot::Made(_)),
            "SMAA was not made on this adapter"
        );
    }
    let px = r.read_texture(&tex, wgpu::TextureAspect::All).unwrap();
    if let Some(dir) = std::env::var_os("RENDER_SMOKE_PNG") {
        let name = format!("{}_msaa{msaa}", if smaa { "smaa" } else { "no_aa" });
        let path = std::path::PathBuf::from(dir).join(format!("{name}.png"));
        let _ = image::RgbaImage::from_raw(w, h, px.clone()).map(|i| i.save(path));
    }
    px
}

/// SMAA smooths the thin rails' stair steps and nothing else: it changes some pixels, all of
/// them on an edge of the picture without anti-aliasing, and each changed pixel is a mix of
/// its neighbours there (it blends across edges, it does not blur or sharpen).
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn smaa_smooths_the_edges() {
    let (w, h) = (256, 160);
    let plain = window_picture(false, false, true, 1, (w, h));
    let smaa = window_picture(true, true, true, 1, (w, h));
    let at = |px: &[u8], x: i32, y: i32, c: usize| {
        let (x, y) = (x.clamp(0, w as i32 - 1), y.clamp(0, h as i32 - 1));
        px[((y as u32 * w + x as u32) * 4) as usize + c]
    };
    let (mut changed, mut off_edge, mut outside) = (0, 0, 0);
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let moved = (0..3).any(|c| at(&smaa, x, y, c).abs_diff(at(&plain, x, y, c)) > 8);
            if !moved {
                continue;
            }
            changed += 1;
            let mut contrast = 0u8;
            for c in 0..3 {
                let around: Vec<u8> = (-1..=1)
                    .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
                    .map(|(dx, dy)| at(&plain, x + dx, y + dy, c))
                    .collect();
                let (lo, hi) = (*around.iter().min().unwrap(), *around.iter().max().unwrap());
                contrast = contrast.max(hi - lo);
                let v = at(&smaa, x, y, c);
                if v + 6 < lo || v > hi.saturating_add(6) {
                    outside += 1;
                }
            }
            if contrast < 16 {
                off_edge += 1;
            }
        }
    }
    println!(
        "smaa: {changed} pixels changed, {off_edge} off an edge, {outside} channels outside their neighbours"
    );
    assert!(
        smaa.chunks(4).filter(|p| p[0] > 120 && p[1] < 60).count() > 50,
        "the rails are drawn"
    );
    assert!(changed > 20, "SMAA left the picture as it was");
    assert!(
        changed < (w * h / 4) as usize,
        "SMAA changed more than the edges ({changed} pixels)"
    );
    assert!(
        off_edge * 20 <= changed,
        "SMAA changed {off_edge} pixels off the edges"
    );
    assert!(
        outside * 20 <= changed,
        "{outside} channels are not a mix of their neighbours"
    );
}

/// With MSAA, SMAA still runs: it smooths what multisampling leaves, and the
/// picture stays as the multisampled one away from the edges.
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn smaa_runs_with_msaa() {
    let size = (256, 160);
    let msaa = window_picture(false, false, true, 4, size);
    let both = window_picture(true, true, true, 4, size);
    let changed = both
        .chunks(4)
        .zip(msaa.chunks(4))
        .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 4))
        .count();
    println!("smaa with msaa 4x: {changed} pixels changed");
    assert!(changed > 0, "SMAA did not run with MSAA");
    assert!(
        changed < (size.0 * size.1 / 8) as usize,
        "SMAA changed more than the edges with MSAA ({changed} pixels)"
    );
}

/// The plain graphics (Vanilla+, as Medium starts: 2x MSAA, SMAA asked for) get
/// SMAA itself, not the bare multisampled picture and not FXAA in its place:
/// some pixels move, only on edges, as in Enhanced. (On OpenGL the plain
/// graphics fall back to FXAA, which also moves edge pixels; the count alone
/// cannot tell them apart there, and the decision table's test can.)
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn smaa_runs_in_the_plain_graphics_with_msaa() {
    let size = (256, 160);
    let plain = window_picture(false, false, false, 2, size);
    let smaa = window_picture(true, true, false, 2, size);
    let changed = smaa
        .chunks(4)
        .zip(plain.chunks(4))
        .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 4))
        .count();
    println!("classic smaa with msaa 2x: {changed} pixels changed");
    assert!(changed > 0, "SMAA did not run in the plain graphics");
    assert!(
        changed < (size.0 * size.1 / 8) as usize,
        "SMAA changed more than the edges in the plain graphics ({changed} pixels)"
    );
}

/// FXAA asked for runs beside MSAA too, in both paths: multisampling alone no
/// longer takes the post pass away.
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn fxaa_runs_with_msaa() {
    let size = (256, 160);
    for enhanced in [false, true] {
        let plain = window_picture(false, false, enhanced, 4, size);
        let fxaa = window_picture(true, false, enhanced, 4, size);
        let changed = fxaa
            .chunks(4)
            .zip(plain.chunks(4))
            .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 4))
            .count();
        println!("fxaa with msaa 4x (enhanced {enhanced}): {changed} pixels changed");
        assert!(
            changed > 0,
            "FXAA did not run with MSAA (enhanced {enhanced})"
        );
    }
}
