use super::fsr::{camera, difference, rails_scene, renderer};
use super::*;

fn taa_renderer(quality: TemporalQuality) -> Renderer {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    pollster::block_on(Renderer::new_with(
        &instance,
        None,
        Some(wgpu::TextureFormat::Rgba8UnormSrgb),
        RenderOptions {
            msaa: 1,
            ssao: false,
            shadow_size: 1024,
            fxaa: false,
            render_scale: 1.0,
            temporal: Some(Temporal {
                upscaler: TemporalUpscaler::Taa,
                quality,
            }),
            ..Default::default()
        },
    ))
    .expect("test renderer")
}

/// `frames` window frames of the rails through RotaSim's TAA, and its picture.
fn through_taa(quality: TemporalQuality, (w, h): (u32, u32), frames: u32) -> Vec<u8> {
    let lighting = Lighting {
        shadows: false,
        fog_density: 0.0,
        ..Default::default()
    };
    let mut r = taa_renderer(quality);
    assert_eq!(
        r.options.temporal.map(|t| t.upscaler),
        Some(TemporalUpscaler::Taa),
        "RotaSim TAA is not offered on this adapter"
    );
    let mut scene = rails_scene(&mut r);
    let tex = r.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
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
    for _ in 0..frames {
        r.render_window(&mut scene, &view, w, h, &camera(), &lighting);
    }
    for s in scopes.into_iter().rev() {
        if let Some(e) = pollster::block_on(s.pop()) {
            panic!("a device error: {e}");
        }
    }
    assert!(
        r.temporal.is_some() && !r.temporal_failed,
        "RotaSim TAA did not start, or gave up"
    );
    let px = r
        .temporal_picture(w, h)
        .expect("a picture through the TAA")
        .unwrap();
    if let Some(dir) = std::env::var_os("RENDER_SMOKE_PNG") {
        let path = std::path::PathBuf::from(dir).join(format!("taa_{}.png", quality.as_str()));
        let _ = image::RgbaImage::from_raw(w, h, px.clone()).map(|i| i.save(path));
    }
    px
}

/// The rails at `scale` times the size, averaged down to (w, h): what the edges look like
/// with as many samples per pixel as `scale` squared.
pub(super) fn supersampled((w, h): (u32, u32), scale: u32) -> Vec<u8> {
    let lighting = Lighting {
        shadows: false,
        fog_density: 0.0,
        ..Default::default()
    };
    let mut r = renderer(1.0, false);
    let mut scene = rails_scene(&mut r);
    let big = r
        .render_to_image(&mut scene, w * scale, h * scale, &camera(), &lighting)
        .unwrap();
    // (averaged in light, not in the sRGB numbers)
    let lin = |v: u8| (v as f32 / 255.0).powf(2.2);
    let enc = |v: f32| ((v.max(0.0).powf(1.0 / 2.2)) * 255.0).round() as u8;
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            for c in 0..4 {
                let mut sum = 0.0;
                for sy in 0..scale {
                    for sx in 0..scale {
                        let i = (((y * scale + sy) * w * scale + x * scale + sx) * 4 + c) as usize;
                        sum += if c == 3 {
                            big[i] as f32 / 255.0
                        } else {
                            lin(big[i])
                        };
                    }
                }
                let v = sum / (scale * scale) as f32;
                out[((y * w + x) * 4 + c) as usize] = if c == 3 {
                    (v * 255.0).round() as u8
                } else {
                    enc(v)
                };
            }
        }
    }
    out
}

/// At Native, RotaSim's TAA is anti-aliasing: once the jitter has gone round, the thin rails'
/// edges are nearer a supersampled picture's than the plain picture's stair steps are.
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn taa_smooths_the_edges_at_native() {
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
    let taa = through_taa(TemporalQuality::Native, size, 40);
    let (d_taa, d_plain) = (difference(&reference, &taa), difference(&reference, &plain));
    println!("native: TAA {d_taa:.3} from the supersampled picture, plain {d_plain:.3}");
    assert!(
        taa.chunks(4).filter(|p| p[0] > 120 && p[1] < 60).count() > 50,
        "the rails are drawn"
    );
    assert!(
        d_taa < 0.9 * d_plain,
        "the TAA's edges ({d_taa}) are not nearer the supersampled ones than the plain ({d_plain})"
    );
}

/// Below Native, RotaSim's TAA upscales: the half-sized frames gathered come nearer the
/// full-sized picture than the half-sized one stretched.
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn taa_settles_towards_the_full_sized_picture() {
    let size = (256, 160);
    let lighting = Lighting {
        shadows: false,
        fog_density: 0.0,
        ..Default::default()
    };
    let reference = supersampled(size, 4);
    let mut half = renderer(0.5, false);
    let mut scene = rails_scene(&mut half);
    let stretched = half
        .render_to_image(&mut scene, size.0, size.1, &camera(), &lighting)
        .unwrap();
    // (one renderer at a time: a software adapter keeps every pipeline it compiled)
    drop((scene, half));
    let taa = through_taa(TemporalQuality::Performance, size, 64);
    let (d_taa, d_plain) = (
        difference(&reference, &taa),
        difference(&reference, &stretched),
    );
    println!("performance: TAA {d_taa:.3} from the full-sized picture, stretched {d_plain:.3}");
    assert!(
        d_taa < 0.85 * d_plain,
        "the TAA's picture ({d_taa}) is not nearer the full-sized one than the stretched ({d_plain})"
    );
}
