use super::fsr::{camera, difference, rails_scene, renderer};
use super::taa::supersampled;
use super::*;

/// The rails drawn with the anti-aliasing pass on, SMAA in FXAA's place when `smaa`.
fn anti_aliased(smaa: bool, (w, h): (u32, u32)) -> Vec<u8> {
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
            fxaa: true,
            render_scale: 1.0,
            ..Default::default()
        },
    ))
    .expect("test renderer");
    r.set_smaa(smaa);
    let mut scene = rails_scene(&mut r);
    let px = r
        .render_to_image(&mut scene, w, h, &camera(), &lighting)
        .unwrap();
    if smaa {
        assert!(
            matches!(r.smaa, crate::smaa::Slot::Made(_)),
            "SMAA was not made on this adapter"
        );
    }
    px
}

/// SMAA smooths the thin rails' stair steps: its picture is nearer a supersampled one than
/// the plain picture is, and it keeps the rails' colour (it blends across edges only).
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn smaa_smooths_the_edges() {
    let size = (256, 160);
    let lighting = Lighting {
        shadows: false,
        fog_density: 0.0,
        ..Default::default()
    };
    let mut plain_r = renderer(1.0, false);
    let mut scene = rails_scene(&mut plain_r);
    let plain = plain_r
        .render_to_image(&mut scene, size.0, size.1, &camera(), &lighting)
        .unwrap();
    drop((scene, plain_r));
    let reference = supersampled(size, 4);
    let smaa = anti_aliased(true, size);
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
        "smaa: {d_smaa:.3} from the supersampled picture, plain {d_plain:.3}, {changed} pixels changed"
    );
    assert!(
        smaa.chunks(4).filter(|p| p[0] > 120 && p[1] < 60).count() > 50,
        "the rails are drawn"
    );
    assert!(changed > 20, "SMAA left the picture as it was");
    assert!(
        d_smaa < d_plain,
        "SMAA's edges ({d_smaa}) are not nearer the supersampled ones than the plain ({d_plain})"
    );
}
