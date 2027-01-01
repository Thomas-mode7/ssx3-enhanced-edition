//! A fish-eye: the finished 3D image curved, just before the HUD (after any
//! other pass that needs the camera's rays or the depth to match it). Nothing
//! is drawn unless a front end asks for it with [`set`].

use std::sync::atomic::{AtomicU32, Ordering};

static CURVE: AtomicU32 = AtomicU32::new(0);

/// Curve the next frames by `curve`: 0 is the image as drawn, 1 the full
/// fish-eye. The edges come from the image itself: it is for the front end to
/// draw a wider view.
pub fn set(curve: f32) {
    let curve = if curve > 0.0 { curve.min(1.0) } else { 0.0 };
    CURVE.store(curve.to_bits(), Ordering::Relaxed);
}

pub(crate) fn current() -> Option<f32> {
    Some(f32::from_bits(CURVE.load(Ordering::Relaxed))).filter(|c| *c > 0.001)
}

/// How far the camera sees to each side and up (tangents), from its rays
/// (`post::ao_rays`) across a `w`×`h` image.
fn half_view(rays: &[[f32; 4]; 4], w: u32, h: u32) -> Option<[f32; 2]> {
    let (w, h) = (w as f32, h as f32);
    let length = |v: [f32; 3]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let [_, corner, dx, dy] = rays;
    let ahead = length(std::array::from_fn(|i| {
        corner[i] + dx[i] * w / 2.0 + dy[i] * h / 2.0
    }));
    let side = |d: &[f32; 4], n: f32| length([d[0], d[1], d[2]]) * n / 2.0 / ahead;
    let half = [side(dx, w), side(dy, h)];
    half.iter()
        .all(|t| t.is_finite() && (0.01..20.0).contains(t))
        .then_some(half)
}

/// The pass and what it needs on the GPU.
pub(crate) struct Pass {
    module: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
    pipe: Option<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    samp: wgpu::Sampler,
    uniforms: wgpu::Buffer,
}

impl Pass {
    pub fn new(dev: &wgpu::Device) -> Pass {
        let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ssx3-gfx fisheye"),
            source: wgpu::ShaderSource::Wgsl(include_str!("fisheye.wgsl").into()),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let texture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ssx3-gfx fisheye"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(1, texture),
                entry(
                    2,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let samp = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ssx3-gfx fisheye"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let uniforms = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ssx3-gfx fisheye"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Pass {
            module,
            layout,
            pipe: None,
            samp,
            uniforms,
        }
    }

    fn pipe(&mut self, dev: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
        if let Some((f, p)) = &self.pipe
            && *f == format
        {
            return p.clone();
        }
        let layout = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ssx3-gfx fisheye"),
            bind_group_layouts: &[Some(&self.layout)],
            immediate_size: 0,
        });
        let p = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ssx3-gfx fisheye"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &self.module,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.module,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        self.pipe = Some((format, p.clone()));
        p
    }

    /// Curve `f.color` (once a frame: there is one uniform buffer). `rays`:
    /// the camera's; without them nothing is known of the view and it stays.
    pub fn run(
        &mut self,
        dev: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        f: &crate::post::Frame,
        curve: f32,
        rays: Option<[[f32; 4]; 4]>,
    ) {
        let Some([x, y]) = rays.and_then(|r| half_view(&r, f.w, f.h)) else {
            return;
        };
        let uniforms: Vec<u8> = [x, y, 1.0 - 0.5 * curve, 0.0]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        queue.write_buffer(&self.uniforms, 0, &uniforms);
        enc.copy_texture_to_texture(
            f.color.as_image_copy(),
            f.snapshot.as_image_copy(),
            f.color.size(),
        );
        let pipe = self.pipe(dev, f.color.format());
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let bind = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let src = view(f.snapshot);
        let group = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ssx3-gfx fisheye"),
            layout: &self.layout,
            entries: &[
                bind(0, self.uniforms.as_entire_binding()),
                bind(1, wgpu::BindingResource::TextureView(&src)),
                bind(2, wgpu::BindingResource::Sampler(&self.samp)),
            ],
        });
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ssx3-gfx fisheye"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view(f.color),
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&pipe);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block_on<F: Future>(f: F) -> F::Output {
        let mut f = std::pin::pin!(f);
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        loop {
            match f.as_mut().poll(&mut cx) {
                std::task::Poll::Ready(v) => return v,
                std::task::Poll::Pending => std::thread::yield_now(),
            }
        }
    }

    fn gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = block_on(instance.request_adapter(&Default::default())).ok()?;
        block_on(adapter.request_device(&Default::default())).ok()
    }

    /// A camera that sees `half` to each side and up.
    fn rays(w: u32, h: u32, [x, y]: [f32; 2]) -> [[f32; 4]; 4] {
        [
            [0.0; 4],
            [x, 1.0, y, 0.0],
            [-2.0 * x / w as f32, 0.0, 0.0, 0.0],
            [0.0, 0.0, -2.0 * y / h as f32, 0.0],
        ]
    }

    #[test]
    fn the_view_is_read_from_the_rays() {
        let [x, y] = half_view(&rays(640, 360, [1.6, 0.9]), 640, 360).unwrap();
        assert!((x - 1.6).abs() < 1e-3 && (y - 0.9).abs() < 1e-3);
        assert_eq!(half_view(&[[0.0; 4]; 4], 640, 360), None);
    }

    fn curved(w: u32, h: u32, px: &[u8], curve: f32) -> Option<Vec<u8>> {
        let (dev, queue) = gpu()?;
        let size = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        use wgpu::TextureUsages as Use;
        let texture = || {
            dev.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: Use::RENDER_ATTACHMENT
                    | Use::TEXTURE_BINDING
                    | Use::COPY_SRC
                    | Use::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let (color, snapshot) = (texture(), texture());
        let rows = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * w),
            rows_per_image: Some(h),
        };
        queue.write_texture(color.as_image_copy(), px, rows, size);
        let frame = crate::post::Frame {
            color: &color,
            snapshot: &snapshot,
            depth: &color,
            zsnap: &color,
            w,
            h,
        };
        let mut enc = dev.create_command_encoder(&Default::default());
        let view = Some(rays(w, h, [1.8, 1.8 * h as f32 / w as f32]));
        Pass::new(&dev).run(&dev, &queue, &mut enc, &frame, curve, view);
        let pitch = (4 * w).next_multiple_of(256);
        let out = dev.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (pitch * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let layout = wgpu::TexelCopyBufferLayout {
            bytes_per_row: Some(pitch),
            ..rows
        };
        enc.copy_texture_to_buffer(
            color.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &out,
                layout,
            },
            size,
        );
        queue.submit([enc.finish()]);
        out.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        dev.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = out.slice(..).get_mapped_range().unwrap();
        let row = |r: &[u8]| r[..4 * w as usize].to_vec();
        Some(data.chunks(pitch as usize).flat_map(row).collect())
    }

    /// A grid of dark lines, with the alpha following the columns.
    fn grid(w: u32, h: u32) -> Vec<u8> {
        (0..w * h)
            .flat_map(|i| {
                let (x, y) = (i % w, i / w);
                let v = if x % 16 < 2 || y % 16 < 2 { 20 } else { 220 };
                [v, v, 60, x as u8]
            })
            .collect()
    }

    /// (Skipped without a GPU adapter.)
    #[test]
    fn the_centre_grows_and_the_corners_and_alpha_stay() {
        let (w, h) = (256, 128);
        let px = grid(w, h);
        let Some(out) = curved(w, h, &px, 1.0) else {
            return eprintln!("no GPU adapter, skipped");
        };
        let alpha = |p: &[u8]| p.iter().skip(3).step_by(4).copied().collect::<Vec<_>>();
        assert_eq!(alpha(&out), alpha(&px));
        // Nowhere black: every pixel comes from the image.
        assert!(out.chunks(4).all(|p| p[2] > 50));
        // Fewer lines across the middle than before: it is magnified there.
        let lines = |p: &[u8]| {
            let row = &p[4 * (w * (h / 2 + 8)) as usize..][4 * 64..4 * 192];
            let dark: Vec<bool> = row.chunks(4).map(|p| p[0] < 120).collect();
            dark.windows(2).filter(|d| !d[0] && d[1]).count()
        };
        assert!(lines(&out) < lines(&px), "{} {}", lines(&out), lines(&px));
        let same = curved(w, h, &px, 0.0).unwrap();
        let far = same.iter().zip(&px).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(far <= Some(2), "no curve, no change: {far:?}");
    }

    /// `SSX3_FISHEYE_IMAGE=<RGBA png> SSX3_FISHEYE_OUT=<png>` curves a
    /// picture, to judge it without the game.
    #[test]
    fn a_given_picture_is_curved() {
        let Ok(path) = std::env::var("SSX3_FISHEYE_IMAGE") else {
            return;
        };
        let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
        let mut reader = png::Decoder::new(file).read_info().unwrap();
        let mut px = vec![0; reader.output_buffer_size().unwrap()];
        let (w, h) = (reader.info().width, reader.info().height);
        reader.next_frame(&mut px).unwrap();
        let out = curved(w, h, &px, 1.0).expect("a GPU adapter");
        let file = std::fs::File::create(std::env::var("SSX3_FISHEYE_OUT").unwrap()).unwrap();
        let mut enc = png::Encoder::new(file, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.write_header().unwrap().write_image_data(&out).unwrap();
    }
}
