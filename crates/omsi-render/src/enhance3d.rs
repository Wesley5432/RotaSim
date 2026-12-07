//! Enhanced graphics: the 3D-guided enhancement (enhance3d.wgsl, the settings'
//! `enhance_3d`). A last pass over the lit picture, before its glow and tone curve, guided by
//! the depth prepass: contact shadows in the gaps the shadow map is too coarse for, light
//! through leaves seen against the sun, softer skin close by and a little local contrast.
//! What a neural renderer adds to a finished frame, done with plain arithmetic on any card:
//! about a millisecond at 1080p. Off - the strength at 0, Vanilla, no prepass, OpenGL - the
//! picture is as before, and the pipeline is never made.

use crate::passes::{FrameCtx, PassTimers};
use crate::pipelines::common::*;
use crate::*;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Enhance3dUniform {
    pub(crate) inv_proj: [[f32; 4]; 4],
    pub(crate) proj: [[f32; 4]; 4],
    pub(crate) sun: [f32; 4],
    pub(crate) sun_col: [f32; 4],
    pub(crate) a: [f32; 4],
    pub(crate) b: [f32; 4],
}

/// How much the pass does on a card (the contact shadows' march is its cost): the same
/// picture on each, with fewer steps and a shorter reach where the time is scarcer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tier {
    /// Steps of the contact shadows' march (the shader's `ENH_STEPS` at most).
    pub(crate) steps: u32,
    /// Where the contact shadows have faded out (m).
    pub(crate) fade: f32,
}

/// The shader's `ENH_STEPS`.
const MOST_STEPS: u32 = 10;

/// The tier for a card: a discrete one (GeForce, Radeon, Arc) marches all its steps, fewer
/// over a 4K picture; Apple's chips (memory shared, but wide and fast) a few fewer; an
/// integrated chip (Intel's UHD and Iris Xe, AMD's APUs), a phone's or a software one
/// marches half as far, as near - the shadow map has the rest.
pub(crate) fn tier(card: (wgpu::DeviceType, wgpu::Backend), pixels: u32) -> Tier {
    use wgpu::{Backend, DeviceType};
    let big = pixels > 3_000_000;
    match card.0 {
        DeviceType::DiscreteGpu if !cfg!(target_os = "android") => Tier {
            steps: if big { 8 } else { MOST_STEPS },
            fade: 80.0,
        },
        DeviceType::IntegratedGpu if card.1 == Backend::Metal => Tier {
            steps: if big { 6 } else { 8 },
            fade: 60.0,
        },
        _ => Tier {
            steps: if big { 4 } else { 5 },
            fade: 40.0,
        },
    }
}

/// The copy of the picture the pass reads (it draws into the picture itself), and the bind
/// group over it, the depth and the screen mask.
struct Source {
    size: (u32, u32),
    depth: wgpu::Texture,
    mask: wgpu::TextureView,
    tex: wgpu::Texture,
    bg: wgpu::BindGroup,
}

pub(crate) struct Enhance3d {
    layout: wgpu::BindGroupLayout,
    buf: wgpu::Buffer,
    pipeline: wgpu::RenderPipeline,
    source: Option<Source>,
    /// The card's type and backend, for its `tier`.
    card: (wgpu::DeviceType, wgpu::Backend),
}

/// The renderer's share: the strength the game sets each frame, and the pass, made the first
/// time it is wanted (`Missing` once the driver failed on it: not tried again).
#[derive(Default)]
pub(crate) enum Slot {
    #[default]
    Unmade,
    Made(Box<Enhance3d>),
    Missing,
}

pub(crate) fn shader_source() -> String {
    crate::shaders::hot_wgsl(include_str!("enhance3d.wgsl"), "enhance3d.wgsl").to_string()
}

impl Enhance3d {
    fn new(
        device: &wgpu::Device,
        card: (wgpu::DeviceType, wgpu::Backend),
        hdr_format: wgpu::TextureFormat,
    ) -> Option<Enhance3d> {
        if GL_BACKEND.load(std::sync::atomic::Ordering::Relaxed) || basic_pipelines() {
            return None;
        }
        optional_pipeline(device, "the 3D enhancement", || {
            log::info!("renderer: compiling the 3D enhancement shader");
            let module = compile_shader(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("3d enhancement"),
                    source: wgpu::ShaderSource::Wgsl(shader_source().into()),
                },
            );
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("3d enhancement"),
                entries: &[
                    uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                    texture_entry(
                        1,
                        wgpu::TextureSampleType::Float { filterable: false },
                        wgpu::TextureViewDimension::D2,
                    ),
                    texture_entry(
                        2,
                        wgpu::TextureSampleType::Depth,
                        wgpu::TextureViewDimension::D2,
                    ),
                    texture_entry(
                        3,
                        wgpu::TextureSampleType::Float { filterable: false },
                        wgpu::TextureViewDimension::D2,
                    ),
                ],
            });
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("3d enhancement"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let targets = [target(hdr_format, None)];
            let pipeline = no_vertex_pipeline("3d enhancement", &pl, &module, "fs_enh", &targets)
                .vs("vs_enh")
                .create(device);
            let buf = uniform_buffer(
                device,
                "3d enhancement params",
                std::mem::size_of::<Enhance3dUniform>() as u64,
            );
            Enhance3d {
                layout,
                buf,
                pipeline,
                source: None,
                card,
            }
        })
    }

    /// The picture's copy and the bind group for this size, depth prepass and screen mask.
    fn ensure_source(
        &mut self,
        device: &wgpu::Device,
        size: (u32, u32),
        format: wgpu::TextureFormat,
        depth: (&wgpu::Texture, &wgpu::TextureView),
        mask: &wgpu::TextureView,
    ) {
        if self
            .source
            .as_ref()
            .is_some_and(|s| s.size == size && s.depth == *depth.0 && s.mask == *mask)
        {
            return;
        }
        let tex = device.tracked_texture(&wgpu::TextureDescriptor {
            label: Some("3d enhancement source"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("3d enhancement"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(depth.1),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(mask),
                },
            ],
        });
        self.source = Some(Source {
            size,
            depth: depth.0.clone(),
            mask: mask.clone(),
            tex,
            bg,
        });
    }
}

/// The uniform for a frame: the projection the depth prepass was drawn with, the sun in view
/// space and how much it shines, and the strength.
pub(crate) fn uniform(f: &FrameCtx, strength: f32, tier: Tier) -> Enhance3dUniform {
    let camera = f.camera;
    let proj = f.projection.unwrap_or_else(|| {
        Mat4::perspective_rh(
            camera.fov_deg.to_radians(),
            f.aspect,
            camera.depth_far(),
            camera.near,
        )
    });
    let l = f.lighting;
    let dir = l.sun_dir.normalize_or_zero();
    let sun_view = Vec3::new(
        dir.dot(camera.right()),
        dir.dot(camera.up()),
        -dir.dot(camera.forward()),
    )
    .normalize_or_zero();
    let sun_up = crate::atmosphere::smoothstep(-0.02, 0.15, dir.z);
    let shines = if l.sun_intensity > 0.0 {
        sun_up * (1.0 - 0.85 * l.cloud_density.clamp(0.0, 1.0))
    } else {
        0.0
    };
    let c = l.sun_color;
    let top = c.x.max(c.y).max(c.z).max(1e-6);
    Enhance3dUniform {
        inv_proj: proj.inverse().to_cols_array_2d(),
        proj: proj.to_cols_array_2d(),
        sun: [sun_view.x, sun_view.y, sun_view.z, shines],
        sun_col: [c.x / top, c.y / top, c.z / top, 0.0],
        a: [
            strength.clamp(0.0, 2.0),
            f.width as f32,
            f.height as f32,
            0.0,
        ],
        b: [
            tier.steps.min(MOST_STEPS) as f32,
            // (the projection's vertical scale: 2 tan(fov / 2) over the picture's height)
            2.0 / (proj.y_axis.y.abs().max(1e-6) * f.height.max(1) as f32),
            tier.fade,
            0.0,
        ],
    }
}

impl Renderer {
    /// The 3D enhancement's strength (0 = off, up to 2). Set by the game each frame; the
    /// renderer's default keeps views that never set it unchanged.
    pub fn set_enhance_3d(&mut self, strength: f32) {
        self.enhance_3d = if strength.is_finite() {
            strength.clamp(0.0, 2.0)
        } else {
            0.0
        };
    }

    /// The 3D enhancement over this frame's picture, before its glow and tone curve: the
    /// window's own Enhanced view with the depth prepass of its size only (a mirror, a photo
    /// and a headset eye stay as they were).
    pub(crate) fn encode_enhance_3d(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        f: &FrameCtx,
        puddles_on: bool,
        timers: &mut PassTimers,
    ) {
        let (w, h) = (f.width, f.height);
        if self.enhance_3d <= 0.0
            || !f.enhanced
            || !f.main_view
            || !f.with_overlays
            || !f.prepass_on
            || f.xr_view
            || puddles_on
        {
            return;
        }
        let (Some(ao), Some(hdr)) = (
            self.targets.ao.as_ref().filter(|a| a.size == (w, h)),
            self.targets.hdr_targets.get(&(w, h)),
        ) else {
            return;
        };
        if matches!(self.enhance3d, Slot::Unmade) {
            let card =
                self.adapter
                    .as_ref()
                    .map_or((wgpu::DeviceType::Other, wgpu::Backend::Noop), |a| {
                        let info = a.get_info();
                        (info.device_type, info.backend)
                    });
            self.enhance3d =
                match Enhance3d::new(&self.device, card, wgpu::TextureFormat::Rgba16Float) {
                    Some(e) => Slot::Made(Box::new(e)),
                    None => Slot::Missing,
                };
        }
        let Slot::Made(e) = &mut self.enhance3d else {
            return;
        };
        let pic = hdr.view.texture();
        e.ensure_source(
            &self.device,
            (w, h),
            pic.format(),
            (&ao.depth_tex, &ao.depth_view),
            &hdr.mask,
        );
        let u = uniform(f, self.enhance_3d, tier(e.card, w * h));
        self.queue.write_buffer(&e.buf, 0, bytemuck::bytes_of(&u));
        let src = e.source.as_ref().unwrap();
        encoder.copy_texture_to_texture(
            pic.as_image_copy(),
            src.tex.as_image_copy(),
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("3d enhancement"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &hdr.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: pass_timer(timers.set.as_ref(), &mut timers.timed, "3d enhancement"),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&e.pipeline);
        pass.set_bind_group(0, &src.bg, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_uniform_matches_the_shader() {
        assert_eq!(
            std::mem::size_of::<Enhance3dUniform>(),
            4 * 4 * 4 * 2 + 4 * 16
        );
    }

    fn card(t: wgpu::DeviceType, b: wgpu::Backend) -> (wgpu::DeviceType, wgpu::Backend) {
        (t, b)
    }

    #[test]
    fn a_discrete_card_marches_most_and_an_integrated_one_least() {
        use wgpu::{Backend, DeviceType};
        let hd = 1920 * 1080;
        let discrete = tier(card(DeviceType::DiscreteGpu, Backend::Vulkan), hd);
        let apple = tier(card(DeviceType::IntegratedGpu, Backend::Metal), hd);
        let igpu = tier(card(DeviceType::IntegratedGpu, Backend::Dx12), hd);
        let cpu = tier(card(DeviceType::Cpu, Backend::Vulkan), hd);
        if !cfg!(target_os = "android") {
            assert_eq!(discrete.steps, MOST_STEPS);
        }
        assert!(apple.steps < MOST_STEPS && apple.steps > igpu.steps);
        assert_eq!(igpu, cpu);
        // (a 4K picture: fewer steps on the same card)
        let uhd = tier(card(DeviceType::DiscreteGpu, Backend::Dx12), 3840 * 2160);
        assert!(uhd.steps < discrete.steps || cfg!(target_os = "android"));
    }
}
