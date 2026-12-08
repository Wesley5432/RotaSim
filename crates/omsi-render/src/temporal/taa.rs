//! RotaSim's own temporal anti-aliasing (taa.wgsl): the upscalers' jittered frames, motion,
//! depth and transparency mask gathered into a history of the window's size by one fullscreen
//! pass, on any graphics card and system the temporal frames run on (Vulkan, DirectX 12,
//! Metal). At Native it is anti-aliasing alone; below, a temporal upscaler.

use super::{FrameConstants, Inputs};
use crate::pipelines::common::*;
use crate::*;
use anyhow::Result;

/// How much the window's picture is sharpened after it (`upscale.wgsl`'s RCAS), as DLSS's
/// default: the history's blend softens a little.
pub(crate) const TAA_SHARPEN: f32 = 0.3;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct TaaUniform {
    pub(crate) size: [f32; 4],
    pub(crate) j: [f32; 4],
}

/// The two histories (one drawn while the other is read) and their bind groups, for one set of
/// the upscaler's inputs.
struct State {
    inputs: [wgpu::Texture; 5],
    history: [wgpu::TextureView; 2],
    bind: [wgpu::BindGroup; 2],
    output: wgpu::TextureView,
    /// The history `bind[k]` draws into next.
    k: usize,
    /// Whether the history read next holds a frame.
    valid: bool,
}

pub struct Upscaler {
    device: wgpu::Device,
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    buf: wgpu::Buffer,
    state: Option<State>,
}

const HISTORY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

pub(crate) fn shader_source() -> String {
    crate::shaders::hot_wgsl(include_str!("taa.wgsl"), "temporal/taa.wgsl").to_string()
}

impl Upscaler {
    pub(crate) fn wait(&mut self) {}

    pub fn load(device: &wgpu::Device) -> Result<Upscaler> {
        if GL_BACKEND.load(std::sync::atomic::Ordering::Relaxed) {
            anyhow::bail!("RotaSim TAA needs Vulkan, DirectX 12 or Metal");
        }
        optional_pipeline(device, "RotaSim TAA", || {
            let module = compile_shader(
                device,
                wgpu::ShaderModuleDescriptor {
                    label: Some("taa"),
                    source: wgpu::ShaderSource::Wgsl(shader_source().into()),
                },
            );
            let float = |b| {
                texture_entry(
                    b,
                    wgpu::TextureSampleType::Float { filterable: false },
                    wgpu::TextureViewDimension::D2,
                )
            };
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("taa"),
                entries: &[
                    uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                    float(1),
                    texture_entry(
                        2,
                        wgpu::TextureSampleType::Depth,
                        wgpu::TextureViewDimension::D2,
                    ),
                    float(3),
                    float(4),
                    texture_entry(
                        5,
                        wgpu::TextureSampleType::Float { filterable: true },
                        wgpu::TextureViewDimension::D2,
                    ),
                    sampler_entry(6),
                ],
            });
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("taa"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let targets = [
                target(super::frame::TEMPORAL_OUTPUT_FORMAT, None),
                target(HISTORY_FORMAT, None),
            ];
            let pipeline = no_vertex_pipeline("taa", &pl, &module, "fs_taa", &targets)
                .vs("vs_taa")
                .create(device);
            let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("taa history"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            });
            let buf = uniform_buffer(
                device,
                "taa params",
                std::mem::size_of::<TaaUniform>() as u64,
            );
            Upscaler {
                device: device.clone(),
                layout,
                pipeline,
                sampler,
                buf,
                state: None,
            }
        })
        .ok_or_else(|| anyhow::anyhow!("the driver failed on RotaSim TAA's pipeline"))
    }

    fn ensure_state(&mut self, inputs: &Inputs) {
        let now = [
            inputs.color.clone(),
            inputs.depth.clone(),
            inputs.motion.clone(),
            inputs.mask.clone(),
            inputs.output.clone(),
        ];
        if self.state.as_ref().is_some_and(|s| s.inputs == now) {
            return;
        }
        let (w, h) = inputs.output_size;
        let history = [0, 1].map(|_| {
            self.device
                .tracked_texture(&wgpu::TextureDescriptor {
                    label: Some("taa history"),
                    size: wgpu::Extent3d {
                        width: w.max(1),
                        height: h.max(1),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: HISTORY_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        });
        let [color, depth, motion, mask, output] = inputs.views;
        // (bind[k] draws into history[k] and reads the other one)
        fn entry(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::TextureView(view),
            }
        }
        let bind = [0, 1].map(|k| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("taa"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.buf.as_entire_binding(),
                    },
                    entry(1, color),
                    entry(2, depth),
                    entry(3, motion),
                    entry(4, mask),
                    entry(5, &history[1 - k]),
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            })
        });
        self.state = Some(State {
            inputs: now,
            history,
            bind,
            output: output.clone(),
            k: 0,
            valid: false,
        });
    }

    pub fn upscale(
        &mut self,
        queue: &wgpu::Queue,
        inputs: &Inputs,
        c: &FrameConstants,
    ) -> Result<()> {
        self.ensure_state(inputs);
        let s = self.state.as_mut().expect("taa state");
        let u = TaaUniform {
            size: [
                inputs.render_size.0 as f32,
                inputs.render_size.1 as f32,
                inputs.output_size.0 as f32,
                inputs.output_size.1 as f32,
            ],
            j: [
                c.jitter[0],
                c.jitter[1],
                if c.reset || !s.valid { 1.0 } else { 0.0 },
                0.0,
            ],
        };
        queue.write_buffer(&self.buf, 0, bytemuck::bytes_of(&u));
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("taa") });
        {
            let attach = |view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("taa"),
                color_attachments: &[attach(&s.output), attach(&s.history[s.k])],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &s.bind[s.k], &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit(Some(encoder.finish()));
        s.k = 1 - s.k;
        s.valid = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_uniform_is_two_vectors() {
        assert_eq!(std::mem::size_of::<super::TaaUniform>(), 32);
    }
}
