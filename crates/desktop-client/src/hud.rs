//! Classic Roblox-style HUD: health bar + backpack icon.
//!
//! Assets under `content/textures/ui/`:
//!   Health-BKG-Left-Cap.png, Health-BKG-Center.png, Health-BKG-Right-Cap.png
//!   Backpack/Backpack.png

use std::path::Path;

use bytemuck::{Pod, Zeroable};
use glam::Mat4;

const UI_WGSL: &str = r#"
struct U {
    view_proj: mat4x4<f32>,
    tint: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
struct VI {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
};
struct VO {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};
@vertex
fn vs_main(i: VI) -> VO {
    var o: VO;
    o.clip = u.view_proj * vec4<f32>(i.pos, 0.0, 1.0);
    o.uv = i.uv;
    return o;
}
@fragment
fn fs_main(i: VO) -> @location(0) vec4<f32> {
    let s = textureSample(tex, samp, i.uv);
    let c = s * u.tint;
    if (c.a < 0.02) { discard; }
    return c;
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct UiVertex {
    pos: [f32; 2],
    uv: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct UiUniform {
    view_proj: [[f32; 4]; 4],
    tint: [f32; 4],
}

struct UiSprite {
    _tex: wgpu::Texture,
    bg: wgpu::BindGroup,
    ub: wgpu::Buffer,
}

pub struct Hud {
    pipeline: wgpu::RenderPipeline,
    vb: wgpu::Buffer,
    health_left: UiSprite,
    health_center: UiSprite,
    health_right: UiSprite,
    fill: UiSprite,
    backpack: UiSprite,
    /// 0.0 ..= 1.0
    pub health: f32,
}

fn load_rgba(path: &Path, fallback: [u8; 4]) -> image::RgbaImage {
    image::open(path).map(|i| i.to_rgba8()).unwrap_or_else(|_| {
        let mut img = image::RgbaImage::new(8, 8);
        for p in img.pixels_mut() {
            *p = image::Rgba(fallback);
        }
        img
    })
}

fn solid_rgba(color: [u8; 4]) -> image::RgbaImage {
    let mut img = image::RgbaImage::new(4, 4);
    for p in img.pixels_mut() {
        *p = image::Rgba(color);
    }
    img
}

fn upload_sprite(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    img: &image::RgbaImage,
    label: &str,
) -> UiSprite {
    let (w, h) = img.dimensions();
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        img.as_raw(),
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(4 * w),
            rows_per_image: Some(h),
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    let ub = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: std::mem::size_of::<UiUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: ub.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    UiSprite { _tex: tex, bg, ub }
}

impl Hud {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        content: Option<&Path>,
    ) -> Self {
        let ui_dir = content.map(|c| c.join("textures/ui"));
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui-shader"),
            source: wgpu::ShaderSource::Wgsl(UI_WGSL.into()),
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui-pl"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui-pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2],
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
        });

        let quad = [
            UiVertex {
                pos: [0.0, 0.0],
                uv: [0.0, 0.0],
            },
            UiVertex {
                pos: [1.0, 0.0],
                uv: [1.0, 0.0],
            },
            UiVertex {
                pos: [1.0, 1.0],
                uv: [1.0, 1.0],
            },
            UiVertex {
                pos: [0.0, 0.0],
                uv: [0.0, 0.0],
            },
            UiVertex {
                pos: [1.0, 1.0],
                uv: [1.0, 1.0],
            },
            UiVertex {
                pos: [0.0, 1.0],
                uv: [0.0, 1.0],
            },
        ];
        let vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui-quad"),
            size: (quad.len() * 16) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&vb, 0, bytemuck::cast_slice(&quad));

        let ui = ui_dir.as_deref();
        let left_img = ui
            .map(|d| load_rgba(&d.join("Health-BKG-Left-Cap.png"), [40, 40, 40, 220]))
            .unwrap_or_else(|| solid_rgba([40, 40, 40, 220]));
        let center_img = ui
            .map(|d| load_rgba(&d.join("Health-BKG-Center.png"), [40, 40, 40, 220]))
            .unwrap_or_else(|| solid_rgba([40, 40, 40, 220]));
        let right_img = ui
            .map(|d| load_rgba(&d.join("Health-BKG-Right-Cap.png"), [40, 40, 40, 220]))
            .unwrap_or_else(|| solid_rgba([40, 40, 40, 220]));
        let pack_img = ui
            .map(|d| load_rgba(&d.join("Backpack/Backpack.png"), [200, 180, 60, 255]))
            .unwrap_or_else(|| solid_rgba([200, 180, 60, 255]));

        let health_left = upload_sprite(device, queue, &bgl, &sampler, &left_img, "hp-left");
        let health_center = upload_sprite(device, queue, &bgl, &sampler, &center_img, "hp-center");
        let health_right = upload_sprite(device, queue, &bgl, &sampler, &right_img, "hp-right");
        let fill = upload_sprite(
            device,
            queue,
            &bgl,
            &sampler,
            &solid_rgba([40, 200, 60, 230]),
            "hp-fill",
        );
        let backpack = upload_sprite(device, queue, &bgl, &sampler, &pack_img, "backpack");

        log::info!("HUD loaded (health bar + backpack)");

        Self {
            pipeline,
            vb,
            health_left,
            health_center,
            health_right,
            fill,
            backpack,
            health: 1.0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_sprite<'a>(
        &'a self,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass<'a>,
        sprite: &'a UiSprite,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        screen_w: f32,
        screen_h: f32,
        tint: [f32; 4],
    ) {
        // Pixel coords: origin top-left, Y down → NDC-ish via ortho
        let proj = Mat4::orthographic_rh(0.0, screen_w, screen_h, 0.0, -1.0, 1.0);
        let model = Mat4::from_translation(glam::Vec3::new(x, y, 0.0))
            * Mat4::from_scale(glam::Vec3::new(w, h, 1.0));
        let u = UiUniform {
            view_proj: (proj * model).to_cols_array_2d(),
            tint,
        };
        queue.write_buffer(&sprite.ub, 0, bytemuck::bytes_of(&u));
        pass.set_bind_group(0, &sprite.bg, &[]);
        pass.set_vertex_buffer(0, self.vb.slice(..));
        pass.draw(0..6, 0..1);
    }

    pub fn draw<'a>(
        &'a self,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass<'a>,
        screen_w: f32,
        screen_h: f32,
    ) {
        pass.set_pipeline(&self.pipeline);

        let bar_h = 22.0f32;
        let bar_w = 220.0f32;
        let margin = 16.0f32;
        let cap_w = 12.0f32;
        let x0 = margin;
        let y0 = margin;

        // Background: left | center | right
        self.draw_sprite(
            queue,
            pass,
            &self.health_left,
            x0,
            y0,
            cap_w,
            bar_h,
            screen_w,
            screen_h,
            [1.0, 1.0, 1.0, 1.0],
        );
        self.draw_sprite(
            queue,
            pass,
            &self.health_center,
            x0 + cap_w,
            y0,
            bar_w - 2.0 * cap_w,
            bar_h,
            screen_w,
            screen_h,
            [1.0, 1.0, 1.0, 1.0],
        );
        self.draw_sprite(
            queue,
            pass,
            &self.health_right,
            x0 + bar_w - cap_w,
            y0,
            cap_w,
            bar_h,
            screen_w,
            screen_h,
            [1.0, 1.0, 1.0, 1.0],
        );

        // Fill inside bar (inset)
        let pad = 3.0;
        let fill_max = bar_w - 2.0 * pad;
        let fill_w = fill_max * self.health.clamp(0.0, 1.0);
        let t = self.health.clamp(0.0, 1.0);
        let fill_tint = [1.0 - t * 0.2, 0.25 + t * 0.75, 0.2, 0.95];
        if fill_w > 0.5 {
            self.draw_sprite(
                queue,
                pass,
                &self.fill,
                x0 + pad,
                y0 + pad,
                fill_w,
                bar_h - 2.0 * pad,
                screen_w,
                screen_h,
                fill_tint,
            );
        }

        // Backpack bottom-right
        let icon = 48.0;
        let bx = screen_w - margin - icon;
        let by = screen_h - margin - icon;
        self.draw_sprite(
            queue,
            pass,
            &self.backpack,
            bx,
            by,
            icon,
            icon,
            screen_w,
            screen_h,
            [1.0, 1.0, 1.0, 1.0],
        );
    }
}
