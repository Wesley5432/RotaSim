use super::fsr::{camera, difference, rails_scene};
use super::taa::supersampled;
use super::*;

/// The rails drawn as the window is (the anti-aliasing pass is the window's own): with FXAA's
/// pass on when `aa`, SMAA in its place when `smaa`.
fn window_picture(aa: bool, smaa: bool, (w, h): (u32, u32)) -> Vec<u8> {
    let lighting = Lighting {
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
            msaa: 1,
            ssao: false,
            shadow_size: 1024,
            fxaa: aa,
            render_scale: 1.0,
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
    if smaa {
        assert!(
            matches!(r.smaa, crate::smaa::Slot::Made(_)),
            "SMAA was not made on this adapter"
        );
    }
    let px = r.read_texture(&tex, wgpu::TextureAspect::All).unwrap();
    if let Some(dir) = std::env::var_os("RENDER_SMOKE_PNG") {
        let name = if smaa { "smaa" } else { "no_aa" };
        let path = std::path::PathBuf::from(dir).join(format!("{name}.png"));
        let _ = image::RgbaImage::from_raw(w, h, px.clone()).map(|i| i.save(path));
    }
    px
}

/// SMAA smooths the thin rails' stair steps: its picture is nearer a supersampled one than
/// the picture without anti-aliasing is, and it changes only a share of the pixels (it blends
/// across edges, the rest is left as it was).
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn smaa_smooths_the_edges() {
    let size = (256, 160);
    let plain = window_picture(false, false, size);
    let smaa = window_picture(true, true, size);
    let reference = supersampled(size, 4);
    let (d_smaa, d_plain) = (
        difference(&reference, &smaa),
        difference(&reference, &plain),
    );
    let changed = smaa
        .chunks(4)
        .zip(plain.chunks(4))
        .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 8))
        .count();
    println!(
        "smaa: {d_smaa:.3} from the supersampled picture, without {d_plain:.3}, {changed} pixels changed"
    );
    assert!(
        smaa.chunks(4).filter(|p| p[0] > 120 && p[1] < 60).count() > 50,
        "the rails are drawn"
    );
    assert!(changed > 20, "SMAA left the picture as it was");
    assert!(
        changed < (size.0 * size.1 / 4) as usize,
        "SMAA changed more than the edges ({changed} pixels)"
    );
    assert!(
        d_smaa < d_plain,
        "SMAA's edges ({d_smaa}) are not nearer the supersampled ones than without ({d_plain})"
    );
}
