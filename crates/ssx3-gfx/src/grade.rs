//! A colour grade of the 3D image, just before the HUD: its brightness read
//! in a palette, and lights added to the sky. Nothing is drawn unless a front
//! end asks for it with [`set`]; the HUD is never touched.

use std::sync::Mutex;

pub type Rgb = [f32; 3];

/// What the grade does this frame. Strengths go from 0 (nothing) to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grade {
    /// The palette from its shadow to its light, at even steps of brightness.
    pub ramp: [Rgb; 5],
    /// The colour of the lights added (beat, sky).
    pub glow: Rgb,
    /// How much of the game's own colours is taken away.
    pub drain: f32,
    /// How much of the palette is put on.
    pub tint: f32,
    /// More contrast at the bright end, where the snow is.
    pub relief: f32,
    /// Four flat colours (the palette's 0, 1, 3 and 4) instead of a ramp.
    pub inks: f32,
    /// The beat: swells the highlights.
    pub beat: f32,
    /// Part of the image cut off by zooming in (0.02: 2%).
    pub zoom: f32,
    pub aurora: f32,
    pub vortex: f32,
    pub stars: f32,
    /// Strength of everything added to the sky.
    pub sky: f32,
    /// Seconds, for what moves in the sky.
    pub time: f32,
}

static GRADE: Mutex<Option<Grade>> = Mutex::new(None);

/// Grade the next frames this way; `None`: the image as the game draws it.
pub fn set(g: Option<Grade>) {
    *GRADE.lock().unwrap_or_else(|e| e.into_inner()) = g;
}

pub(crate) fn current() -> Option<Grade> {
    *GRADE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Floats of `G` in grade.wgsl.
const FLOATS: usize = 52;

impl Grade {
    fn bytes(&self, rays: Option<[[f32; 4]; 4]>) -> Vec<u8> {
        let mut w = Vec::with_capacity(FLOATS);
        for c in self.ramp.iter().chain([&self.glow]) {
            w.extend([c[0], c[1], c[2], 0.0]);
        }
        w.extend([self.drain, self.tint, self.relief, self.inks]);
        w.extend([self.beat, self.zoom, self.sky, self.time]);
        let known = if rays.is_some() { 1.0 } else { 0.0 };
        w.extend([self.aurora, self.vortex, self.stars, known]);
        w.extend(rays.unwrap_or_default().iter().flatten());
        debug_assert_eq!(w.len(), FLOATS);
        w.iter().flat_map(|v| v.to_le_bytes()).collect()
    }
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
            label: Some("ssx3-gfx grade"),
            source: wgpu::ShaderSource::Wgsl(include_str!("grade.wgsl").into()),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let texture = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ssx3-gfx grade"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    texture(wgpu::TextureSampleType::Float { filterable: true }),
                ),
                entry(
                    2,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
                entry(3, texture(wgpu::TextureSampleType::Depth)),
            ],
        });
        let samp = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ssx3-gfx grade"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let uniforms = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ssx3-gfx grade"),
            size: 4 * FLOATS as u64,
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
            label: Some("ssx3-gfx grade"),
            bind_group_layouts: &[Some(&self.layout)],
            immediate_size: 0,
        });
        let p = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ssx3-gfx grade"),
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

    /// Grade `f.color` (once a frame: there is one uniform buffer).
    /// `rays`: the camera's (`post::ao_rays`), without which the sky gets
    /// only the palette.
    pub fn run(
        &mut self,
        dev: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        f: &crate::post::Frame,
        grade: &Grade,
        rays: Option<[[f32; 4]; 4]>,
    ) {
        queue.write_buffer(&self.uniforms, 0, &grade.bytes(rays));
        enc.copy_texture_to_texture(
            f.color.as_image_copy(),
            f.snapshot.as_image_copy(),
            f.color.size(),
        );
        let pipe = self.pipe(dev, f.color.format());
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let bind = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let (src, depth) = (view(f.snapshot), view(f.depth));
        let group = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ssx3-gfx grade"),
            layout: &self.layout,
            entries: &[
                bind(0, self.uniforms.as_entire_binding()),
                bind(1, wgpu::BindingResource::TextureView(&src)),
                bind(2, wgpu::BindingResource::Sampler(&self.samp)),
                bind(3, wgpu::BindingResource::TextureView(&depth)),
            ],
        });
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ssx3-gfx grade"),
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

    /// A camera at the horizon, 45 degrees up and down, z up.
    fn rays(w: u32, h: u32) -> [[f32; 4]; 4] {
        let (w, h) = (w as f32, h as f32);
        let aspect = w / h;
        [
            [0.0; 4],
            [1.0, aspect, 1.0, 0.0],
            [0.0, -2.0 * aspect / w, 0.0, 0.0],
            [0.0, 0.0, -2.0 / h, 0.0],
        ]
    }

    /// Grade a picture; its transparent pixels are the sky (the depth buffer
    /// is empty there).
    fn graded(w: u32, h: u32, px: &[u8], g: &Grade) -> Option<Vec<u8>> {
        let (dev, queue) = gpu()?;
        let size = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let texture = |format, usage| {
            dev.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        use wgpu::TextureUsages as Use;
        let colour = || {
            texture(
                wgpu::TextureFormat::Rgba8Unorm,
                Use::RENDER_ATTACHMENT | Use::TEXTURE_BINDING | Use::COPY_SRC | Use::COPY_DST,
            )
        };
        let (color, snapshot) = (colour(), colour());
        let depth = texture(
            wgpu::TextureFormat::Depth32Float,
            Use::RENDER_ATTACHMENT | Use::TEXTURE_BINDING,
        );
        let rows = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * w),
            rows_per_image: Some(h),
        };
        queue.write_texture(color.as_image_copy(), px, rows, size);
        // The depth: near where the picture is opaque.
        let mask = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(
                "@group(0) @binding(0) var t: texture_2d<f32>;
                 @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
                   let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
                   return vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0); }
                 @fragment fn fs(@builtin(position) p: vec4<f32>) -> @builtin(frag_depth) f32 {
                   return step(0.5, textureLoad(t, vec2<i32>(p.xy), 0).a) * 0.5; }"
                    .into(),
            ),
        });
        let pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &mask,
                entry_point: None,
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &mask,
                entry_point: None,
                targets: &[],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let group = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipe.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(
                    &color.create_view(&Default::default()),
                ),
            }],
        });
        let mut enc = dev.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth.create_view(&Default::default()),
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        let frame = crate::post::Frame {
            color: &color,
            snapshot: &snapshot,
            depth: &depth,
            zsnap: &depth,
            w,
            h,
        };
        Pass::new(&dev).run(&dev, &queue, &mut enc, &frame, g, Some(rays(w, h)));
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

    fn violet(tint: f32) -> Grade {
        Grade {
            ramp: [
                [0.05, 0.0, 0.1],
                [0.2, 0.05, 0.4],
                [0.5, 0.2, 0.8],
                [0.8, 0.6, 1.0],
                [1.0, 0.9, 1.0],
            ],
            glow: [1.0, 0.7, 0.3],
            drain: tint,
            tint,
            relief: 0.5,
            ..Grade::default()
        }
    }

    /// Greys from black to white over a transparent (sky) top half.
    fn greys() -> Vec<u8> {
        (0..32u32 * 64)
            .flat_map(|i| {
                let v = (i % 64 * 4) as u8;
                [v, v, v, if i < 16 * 64 { 0 } else { 200 }]
            })
            .collect()
    }

    /// (Skipped without a GPU adapter.)
    #[test]
    fn brightness_follows_the_palette_and_alpha_stays() {
        let px = greys();
        let Some(out) = graded(64, 32, &px, &violet(1.0)) else {
            return eprintln!("no GPU adapter, skipped");
        };
        let row = &out[4 * 64 * 24..4 * 64 * 25];
        let light = |x: usize| (0..3).map(|k| row[4 * x + k] as i32).sum::<i32>();
        assert!(
            (1..64).all(|x| light(x) >= light(x - 1)),
            "brighter stays brighter"
        );
        assert!(light(0) < 50 && light(63) > 600);
        assert!(row[4 * 32] < row[4 * 32 + 2], "violet, not grey");
        let alpha = |p: &[u8]| p.iter().skip(3).step_by(4).copied().collect::<Vec<_>>();
        assert_eq!(alpha(&out), alpha(&px));
        // At no strength the picture is the game's.
        assert_eq!(graded(64, 32, &px, &violet(0.0)).unwrap(), px);
    }

    #[test]
    fn lights_are_added_to_the_sky_alone() {
        let px = [20, 20, 30, 0].repeat(64 * 16);
        let px = [px, [20, 20, 30, 255].repeat(64 * 16)].concat();
        let sky = Grade {
            glow: [1.0; 3],
            aurora: 1.0,
            vortex: 1.0,
            stars: 1.0,
            sky: 1.0,
            ramp: [[1.0; 3]; 5],
            ..Grade::default()
        };
        let Some(out) = graded(64, 32, &px, &sky) else {
            return eprintln!("no GPU adapter, skipped");
        };
        let (above, below) = out.split_at(4 * 64 * 16);
        assert!(above.chunks(4).any(|p| p[0] > 60));
        assert_eq!(below, &px[4 * 64 * 16..]);
    }

    /// `SSX3_GRADE_IMAGE=<png, transparent sky> SSX3_GRADE=<29 floats>
    /// SSX3_GRADE_OUT=<png>` grades a picture, to judge a palette without the
    /// game. The floats are [`Grade`]'s fields in order.
    #[test]
    fn a_given_picture_is_graded() {
        let Ok(path) = std::env::var("SSX3_GRADE_IMAGE") else {
            return;
        };
        let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
        let mut reader = png::Decoder::new(file).read_info().unwrap();
        let mut px = vec![0; reader.output_buffer_size().unwrap()];
        let (w, h) = (reader.info().width, reader.info().height);
        reader.next_frame(&mut px).unwrap();
        let text = std::env::var("SSX3_GRADE").unwrap();
        let v: Vec<f32> = text.split(' ').map(|f| f.parse().unwrap()).collect();
        let rgb = |i: usize| [v[3 * i], v[3 * i + 1], v[3 * i + 2]];
        let g = Grade {
            ramp: std::array::from_fn(rgb),
            glow: rgb(5),
            drain: v[18],
            tint: v[19],
            relief: v[20],
            inks: v[21],
            beat: v[22],
            zoom: v[23],
            aurora: v[24],
            vortex: v[25],
            stars: v[26],
            sky: v[27],
            time: v[28],
        };
        let mut out = graded(w, h, &px, &g).expect("a GPU adapter");
        out.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        let out_file = std::fs::File::create(std::env::var("SSX3_GRADE_OUT").unwrap()).unwrap();
        let mut enc = png::Encoder::new(out_file, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.write_header().unwrap().write_image_data(&out).unwrap();
    }
}
