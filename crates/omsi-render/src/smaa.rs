//! SMAA 1x (smaa.wgsl, post.wgsl `fs_smaa_blend`) in the place of FXAA over the
//! picture as it is presented - the Enhanced path's tone-mapped one, the plain
//! graphics' own - the settings' `post_aa=smaa`: SMAA's luma edges, the blending weights its
//! area and search textures give each edge's shape (straight, diagonal, a corner), and the
//! blend of each pixel with its neighbour by those weights. Sharper than FXAA (the
//! textures are not blurred, only the edges) for two more small passes, on any card. The reference's textures (smaa/area.bin, smaa/search.bin: SMAA's AreaTex and
//! SearchTex, MIT licence, smaa/LICENSE.txt) are made by its own scripts.

use crate::passes::PassTimers;
use crate::pipelines::common::*;
use crate::*;

const AREA_SIZE: (u32, u32) = (160, 560);
const SEARCH_SIZE: (u32, u32) = (64, 16);

/// The edges and the weights of one picture size, and the three passes' bind groups.
/// The picture read is the Enhanced path's tone-mapped one, or the plain graphics'
/// own through a view that is not sRGB (its stored values are the sRGB encoding
/// SMAA's luma edges want, as the tone-mapped one's are); `input` is that picture's
/// texture, kept to tell a new picture of the same size from the old one.
struct Targets {
    size: (u32, u32),
    input: wgpu::Texture,
    mask: wgpu::TextureView,
    edges: wgpu::TextureView,
    weights: wgpu::TextureView,
    edges_bg: wgpu::BindGroup,
    weights_bg: wgpu::BindGroup,
    blend_bg: wgpu::BindGroup,
}

pub(crate) struct Smaa {
    layout: wgpu::BindGroupLayout,
    edges: wgpu::RenderPipeline,
    weights: wgpu::RenderPipeline,
    buf: wgpu::Buffer,
    sampler: wgpu::Sampler,
    area: wgpu::TextureView,
    search: wgpu::TextureView,
    targets: Option<Targets>,
}

/// The renderer's share: the pass, made the first time it is wanted (`Missing` once the
/// driver failed on it: FXAA then, and not tried again).
#[derive(Default)]
pub(crate) enum Slot {
    #[default]
    Unmade,
    Made(Box<Smaa>),
    Missing,
}

pub(crate) fn shader_source() -> String {
    crate::shaders::hot_wgsl(include_str!("smaa.wgsl"), "smaa.wgsl").to_string()
}

fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    (w, h): (u32, u32),
    format: wgpu::TextureFormat,
    bytes: &[u8],
) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width: w,
        height: h,
        depth_or_array_layers: 1,
    };
    let tex = device.tracked_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(bytes.len() as u32 / h),
            rows_per_image: Some(h),
        },
        size,
    );
    tex.create_view(&Default::default())
}

impl Smaa {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Smaa> {
        if basic_pipelines() {
            return None;
        }
        optional_pipeline(device, "SMAA", || {
            let module = compile_shader(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("smaa"),
                    source: wgpu::ShaderSource::Wgsl(shader_source().into()),
                },
            );
            let float = |b| {
                texture_entry(
                    b,
                    wgpu::TextureSampleType::Float { filterable: true },
                    wgpu::TextureViewDimension::D2,
                )
            };
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("smaa"),
                entries: &[
                    uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                    float(1),
                    float(2),
                    float(3),
                    sampler_entry(4),
                ],
            });
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("smaa"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let edges_target = [target(wgpu::TextureFormat::Rg8Unorm, None)];
            let edges =
                no_vertex_pipeline("smaa edges", &pl, &module, "fs_smaa_edges", &edges_target)
                    .vs("vs_smaa")
                    .create(device);
            let weights_target = [target(wgpu::TextureFormat::Rgba8Unorm, None)];
            let weights = no_vertex_pipeline(
                "smaa weights",
                &pl,
                &module,
                "fs_smaa_weights",
                &weights_target,
            )
            .vs("vs_smaa")
            .create(device);
            let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("smaa"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            });
            Smaa {
                layout,
                edges,
                weights,
                buf: uniform_buffer(device, "smaa params", 16),
                sampler,
                area: upload(
                    device,
                    queue,
                    "smaa area",
                    AREA_SIZE,
                    wgpu::TextureFormat::Rg8Unorm,
                    include_bytes!("smaa/area.bin"),
                ),
                search: upload(
                    device,
                    queue,
                    "smaa search",
                    SEARCH_SIZE,
                    wgpu::TextureFormat::R8Unorm,
                    include_bytes!("smaa/search.bin"),
                ),
                targets: None,
            }
        })
    }

    fn group(&self, device: &wgpu::Device, input: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("smaa"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(input),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&self.area),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&self.search),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }
}

impl Renderer {
    /// SMAA in the place of FXAA (the settings' `post_aa=smaa`); FXAA itself stays the
    /// switch (`RenderOptions::fxaa`). Set by the game each frame.
    pub fn set_smaa(&mut self, on: bool) {
        self.smaa_on = on;
    }

    /// Whether this frame's anti-aliasing is SMAA: asked for, and its pass made (the first
    /// time it is asked for).
    pub(crate) fn smaa_ready(&mut self) -> bool {
        if !self.smaa_on {
            return false;
        }
        if matches!(self.smaa, Slot::Unmade) {
            self.smaa = match Smaa::new(&self.device, &self.queue) {
                Some(s) => Slot::Made(Box::new(s)),
                None => Slot::Missing,
            };
        }
        matches!(self.smaa, Slot::Made(_))
    }

    /// Readies SMAA for a picture of (w, h): its edges and weights targets and the bind
    /// groups over that size's tone-mapped picture. Whether this frame can have it.
    pub(crate) fn prepare_smaa(&mut self, (w, h): (u32, u32)) -> bool {
        let Some(hdr) = self.targets.hdr_targets.get(&(w, h)) else {
            return false;
        };
        let (ldr, mask) = (hdr.ldr.clone(), hdr.mask.clone());
        self.prepare_smaa_on(&ldr, &mask, (w, h))
    }

    /// The same over a picture given as it stands (the plain graphics', read through
    /// a view that is not sRGB), with the screen mask the blend leaves alone - the
    /// black texture where the path has no mask, as the plain graphics have none.
    pub(crate) fn prepare_smaa_on(
        &mut self,
        input: &wgpu::TextureView,
        mask: &wgpu::TextureView,
        (w, h): (u32, u32),
    ) -> bool {
        let Slot::Made(s) = &mut self.smaa else {
            return false;
        };
        let fits = s
            .targets
            .as_ref()
            .is_some_and(|t| t.size == (w, h) && t.input == *input.texture() && t.mask == *mask);
        if !fits {
            let make = |label: &str, format: wgpu::TextureFormat| {
                self.device
                    .tracked_texture(&wgpu::TextureDescriptor {
                        label: Some(label),
                        size: wgpu::Extent3d {
                            width: w,
                            height: h,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                            | wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            };
            let edges = make("smaa edges", wgpu::TextureFormat::Rg8Unorm);
            let weights = make("smaa weights", wgpu::TextureFormat::Rgba8Unorm);
            let edges_bg = s.group(&self.device, input);
            let weights_bg = s.group(&self.device, &edges);
            let view = wgpu::BindingResource::TextureView;
            let blend_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("smaa blend"),
                layout: &self.tone.post_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.tone.post_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: view(input),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.tone.post_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: view(mask),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: view(&weights),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: view(&self.black_texture.view),
                    },
                ],
            });
            s.targets = Some(Targets {
                size: (w, h),
                input: input.texture().clone(),
                mask: mask.clone(),
                edges,
                weights,
                edges_bg,
                weights_bg,
                blend_bg,
            });
        }
        let metrics = [1.0 / w as f32, 1.0 / h as f32, w as f32, h as f32];
        self.queue
            .write_buffer(&s.buf, 0, bytemuck::cast_slice(&metrics));
        true
    }

    /// SMAA's edges and weights passes over the picture `prepare_smaa` readied (after
    /// it has been drawn), and the bind group of its blend (post.wgsl `fs_smaa_blend`).
    pub(crate) fn encode_smaa(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        timers: &mut PassTimers,
    ) -> Option<&wgpu::BindGroup> {
        let Slot::Made(s) = &self.smaa else {
            return None;
        };
        let t = s.targets.as_ref()?;
        for (view, pipeline, bg, label) in [
            (&t.edges, &s.edges, &t.edges_bg, "smaa edges"),
            (&t.weights, &s.weights, &t.weights_bg, "smaa weights"),
        ] {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: if label == "smaa weights" {
                    pass_timer(timers.set.as_ref(), &mut timers.timed, "smaa")
                } else {
                    None
                },
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bg, &[]);
            pass.draw(0..3, 0..1);
        }
        Some(&t.blend_bg)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_textures_are_the_references_size() {
        assert_eq!(
            include_bytes!("smaa/area.bin").len(),
            (super::AREA_SIZE.0 * super::AREA_SIZE.1 * 2) as usize
        );
        assert_eq!(
            include_bytes!("smaa/search.bin").len(),
            (super::SEARCH_SIZE.0 * super::SEARCH_SIZE.1) as usize
        );
    }
}

#[cfg(test)]
mod gpu_tests {
    /// The SMAA passes are made on a plain device (what the driver says if not).
    #[test]
    #[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
    fn smaa_is_made() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter =
            pollster::block_on(instance.request_adapter(&Default::default())).expect("adapter");
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).expect("device");
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let made = super::Smaa::new(&device, &queue);
        let error = pollster::block_on(scope.pop());
        assert!(error.is_none(), "{error:?}");
        assert!(made.is_some(), "SMAA was not made (basic pipelines?)");
    }
}
