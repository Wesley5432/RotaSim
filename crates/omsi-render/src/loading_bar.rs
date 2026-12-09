//! The window's loading bar while the renderer's own pipelines are built (see the app's
//! `drive_window_start`): one tiny pipeline, ready in a few milliseconds even where the
//! game's hundred-odd ones take half a minute, so that the window shows a moving bar and
//! not a plain dark picture.

const SHADER: &str = r#"
struct U { t: f32, progress: f32, w: f32, h: f32 };
@group(0) @binding(0) var<uniform> u: U;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let bg = vec3<f32>(0.006, 0.006, 0.006);
    let bar_w = min(u.w * 0.4, 520.0);
    let bar_h = max(round(u.h * 0.008), 4.0);
    let x0 = (u.w - bar_w) * 0.5;
    let y0 = u.h * 0.72;
    let fx = (p.x - x0) / bar_w;
    let fy = (p.y - y0) / bar_h;
    if (fx < 0.0 || fx > 1.0 || fy < 0.0 || fy > 1.0) {
        return vec4<f32>(bg, 1.0);
    }
    // the track, the filled part, and a light that runs along the filled part
    var c = vec3<f32>(0.03, 0.03, 0.03);
    if (fx <= u.progress) {
        let run = fract(u.t * 0.6);
        let d = abs(fx / max(u.progress, 0.001) - run);
        let shine = exp(-d * d * 120.0) * 0.6;
        c = vec3<f32>(0.08, 0.35, 0.85) + vec3<f32>(shine);
    }
    return vec4<f32>(c, 1.0);
}
"#;

/// The bar's pipeline and its four numbers (time, progress, the picture's size).
pub struct LoadingBar {
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

impl LoadingBar {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("loading bar"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("loading bar"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("loading bar"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("loading bar"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("loading bar"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("loading bar"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Self {
            pipeline,
            uniform,
            bind,
        }
    }

    /// How far the bar is after `secs` of a start that takes about `expected` seconds: it
    /// fills quickly at first and slows down near the end, never quite reaching it.
    pub fn progress(secs: f32, expected: f32) -> f32 {
        (1.0 - (-secs / expected.max(0.1) * 1.6).exp()).min(0.97)
    }

    /// Record the bar into `view` (the whole picture, cleared to the dark background).
    pub fn draw(
        &self,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        size: (u32, u32),
        secs: f32,
        progress: f32,
    ) {
        let data = [secs, progress, size.0 as f32, size.1 as f32];
        let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
        queue.write_buffer(&self.uniform, 0, &bytes);
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("loading bar"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::{LoadingBar, SHADER};

    #[test]
    fn the_shader_is_valid_wgsl() {
        let module = naga::front::wgsl::parse_str(SHADER).expect("loading bar WGSL must parse");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .expect("loading bar WGSL must validate");
    }

    #[test]
    fn the_bar_fills_and_never_ends_by_itself() {
        assert_eq!(LoadingBar::progress(0.0, 8.0), 0.0);
        let half = LoadingBar::progress(4.0, 8.0);
        assert!(half > 0.4 && half < 0.97);
        assert!(LoadingBar::progress(1000.0, 8.0) <= 0.97);
        assert!(LoadingBar::progress(5.0, 8.0) > LoadingBar::progress(4.0, 8.0));
    }
}
