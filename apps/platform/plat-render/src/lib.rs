// SPDX-License-Identifier: AGPL-3.0-only
//! wgpu renderer shared by the applications (PLAN-GLOBAL.md §4.1).
//!
//! Built "3D-ready" from day one (rule R8, ADR-019):
//! - the [`Camera`] uses a general perspective projection, with **reverse-Z** and an
//!   **infinite far plane** (depth 1.0 at the near plane, 0.0 at infinity), which keeps
//!   depth precision usable from street level to country scale;
//! - a depth buffer ([`DEPTH_FORMAT`]) is always attached, cleared to 0.0 and tested with
//!   `Greater`;
//! - [`render_offscreen`] renders without a window, for golden-image tests in CI.
//!
//! The current content is a colored cube ([`CubeRenderer`]), the G0 smoke test.
//!
//! Camera math uses `glam` until `geom-linalg` exists (milestone J2); it will then move
//! to the kernel types (rule R3).

use std::fmt;

use glam::camera::rh::{proj::directx, view::look_at_mat4};
use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

/// Depth buffer format used by every render pass.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Depth value the depth buffer is cleared to. With reverse-Z, 0.0 is infinitely far away.
pub const DEPTH_CLEAR: f32 = 0.0;

/// Background color of the scene.
pub const CLEAR_COLOR: wgpu::Color = wgpu::Color {
    r: 0.02,
    g: 0.03,
    b: 0.06,
    a: 1.0,
};

/// Perspective camera with reverse-Z and an infinite far plane (ADR-019).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// Position of the eye, in world coordinates.
    pub eye: Vec3,
    /// Point the camera looks at.
    pub target: Vec3,
    /// Up direction.
    pub up: Vec3,
    /// Vertical field of view, in radians.
    pub fov_y: f32,
    /// Width divided by height of the viewport.
    pub aspect: f32,
    /// Distance to the near plane (strictly positive).
    pub z_near: f32,
}

impl Camera {
    /// A camera looking at the origin from `eye`, with a 45° field of view.
    pub fn looking_at_origin(eye: Vec3, aspect: f32) -> Self {
        Self {
            eye,
            target: Vec3::ZERO,
            up: Vec3::Y,
            fov_y: 45f32.to_radians(),
            aspect,
            z_near: 0.1,
        }
    }

    /// View matrix (world to camera space, right-handed).
    pub fn view(&self) -> Mat4 {
        look_at_mat4(self.eye, self.target, self.up)
    }

    /// Projection matrix: perspective, reverse-Z, infinite far plane, in the WebGPU clip-space
    /// convention (depth in [0, 1], Y up).
    pub fn projection(&self) -> Mat4 {
        directx::perspective_infinite_reverse(self.fov_y, self.aspect, self.z_near)
    }

    /// Projection times view.
    pub fn view_projection(&self) -> Mat4 {
        self.projection() * self.view()
    }
}

/// Aspect ratio of a viewport, safe for zero-sized windows (minimized, not yet laid out).
pub fn aspect_ratio(width: u32, height: u32) -> f32 {
    width.max(1) as f32 / height.max(1) as f32
}

/// Model-view-projection matrix of the demo scene at time `seconds`.
pub fn cube_scene_matrix(seconds: f32, aspect: f32) -> Mat4 {
    let camera = Camera::looking_at_origin(Vec3::new(2.2, 1.8, 3.2), aspect);
    let model = Mat4::from_rotation_y(seconds * 0.9) * Mat4::from_rotation_x(seconds * 0.4);
    camera.view_projection() * model
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    position: [f32; 3],
    color: [f32; 3],
}

const fn vertex(position: [f32; 3], color: [f32; 3]) -> Vertex {
    Vertex { position, color }
}

/// Cube corners, each with its own color.
const CUBE_VERTICES: [Vertex; 8] = [
    vertex([-0.5, -0.5, -0.5], [0.10, 0.10, 0.10]),
    vertex([0.5, -0.5, -0.5], [0.95, 0.20, 0.20]),
    vertex([0.5, 0.5, -0.5], [0.95, 0.85, 0.20]),
    vertex([-0.5, 0.5, -0.5], [0.20, 0.85, 0.20]),
    vertex([-0.5, -0.5, 0.5], [0.20, 0.30, 0.95]),
    vertex([0.5, -0.5, 0.5], [0.85, 0.25, 0.90]),
    vertex([0.5, 0.5, 0.5], [0.95, 0.95, 0.95]),
    vertex([-0.5, 0.5, 0.5], [0.20, 0.85, 0.90]),
];

/// Two counter-clockwise triangles per face, seen from outside.
const CUBE_INDICES: [u16; 36] = [
    4, 5, 6, 4, 6, 7, // +Z
    1, 0, 3, 1, 3, 2, // -Z
    5, 1, 2, 5, 2, 6, // +X
    0, 4, 7, 0, 7, 3, // -X
    7, 6, 2, 7, 2, 3, // +Y
    0, 1, 5, 0, 5, 4, // -Y
];

const SHADER: &str = r"
struct Uniforms {
    mvp: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> uniforms: Uniforms;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
};

@vertex
fn vs_main(@location(0) position: vec3<f32>, @location(1) color: vec3<f32>) -> VertexOutput {
    var out: VertexOutput;
    out.position = uniforms.mvp * vec4<f32>(position, 1.0);
    out.color = color;
    return out;
}

// 1.0 when the render target is not sRGB: the shader then encodes colors itself (see
// `needs_srgb_encoding`), so that the output looks the same on every backend.
override ENCODE_SRGB: f32 = 0.0;

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let low = c * 12.92;
    let high = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    if ENCODE_SRGB > 0.5 {
        return vec4<f32>(linear_to_srgb(in.color), 1.0);
    }
    return vec4<f32>(in.color, 1.0);
}
";

/// Whether colors must be sRGB-encoded by the renderer itself: true when the render target
/// format is not an sRGB format (typical of GLES surfaces and browser canvases).
pub fn needs_srgb_encoding(format: wgpu::TextureFormat) -> bool {
    format.remove_srgb_suffix() == format
}

/// sRGB transfer function (IEC 61966-2-1), for one linear component in [0, 1].
pub fn linear_to_srgb(c: f64) -> f64 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// [`CLEAR_COLOR`] as it must be written into a target of `format`.
pub fn clear_color_for(format: wgpu::TextureFormat) -> wgpu::Color {
    if needs_srgb_encoding(format) {
        wgpu::Color {
            r: linear_to_srgb(CLEAR_COLOR.r),
            g: linear_to_srgb(CLEAR_COLOR.g),
            b: linear_to_srgb(CLEAR_COLOR.b),
            a: CLEAR_COLOR.a,
        }
    } else {
        CLEAR_COLOR
    }
}

/// Draws the demo cube, with its own depth buffer.
#[derive(Debug)]
pub struct CubeRenderer {
    pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    depth_view: wgpu::TextureView,
    clear_color: wgpu::Color,
    size: (u32, u32),
}

impl CubeRenderer {
    /// Creates the pipeline for render targets of format `color_format`, of size
    /// `width` × `height`.
    pub fn new(
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cube shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cube uniforms layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cube pipeline layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
        };

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cube pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(vertex_layout)],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                // Reverse-Z: nearer fragments have a greater depth.
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &[(
                        "ENCODE_SRGB",
                        if needs_srgb_encoding(color_format) {
                            1.0
                        } else {
                            0.0
                        },
                    )],
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cube vertices"),
            contents: bytemuck::cast_slice(&CUBE_VERTICES),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cube indices"),
            contents: bytemuck::cast_slice(&CUBE_INDICES),
            usage: wgpu::BufferUsages::INDEX,
        });
        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cube uniforms"),
            contents: bytemuck::cast_slice(&Mat4::IDENTITY.to_cols_array()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cube uniforms"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        let depth_view = create_depth_view(device, width, height);
        Self {
            pipeline,
            vertex_buffer,
            index_buffer,
            uniform_buffer,
            bind_group,
            depth_view,
            clear_color: clear_color_for(color_format),
            size: (width.max(1), height.max(1)),
        }
    }

    /// Recreates the depth buffer when the render target changes size.
    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let size = (width.max(1), height.max(1));
        if size != self.size {
            self.depth_view = create_depth_view(device, size.0, size.1);
            self.size = size;
        }
    }

    /// Records and submits the commands drawing the scene at time `seconds` into `target`.
    pub fn render(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        seconds: f32,
    ) -> Option<wgpu::SubmissionIndex> {
        let mvp = cube_scene_matrix(seconds, aspect_ratio(self.size.0, self.size.1));
        queue.write_buffer(
            &self.uniform_buffer,
            0,
            bytemuck::cast_slice(&mvp.to_cols_array()),
        );

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("cube frame"),
        });
        self.encode(&mut encoder, target);
        queue.submit(Some(encoder.finish()))
    }

    fn encode(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cube pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(self.clear_color),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(DEPTH_CLEAR),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
        pass.draw_indexed(0..CUBE_INDICES.len() as u32, 0, 0..1);
    }
}

fn create_depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("depth buffer"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

/// Device limits every application asks for: the WebGL2 baseline, raised to the adapter's
/// texture resolution. This keeps the same code path valid on low-end Android (GLES) and in
/// browsers without WebGPU.
pub fn portable_limits(adapter: &wgpu::Adapter) -> wgpu::Limits {
    wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits())
}

/// Error raised while setting up the GPU or reading a frame back.
#[derive(Debug)]
pub enum RenderError {
    /// No GPU adapter matches the request (no driver, headless machine without software Vulkan…).
    NoAdapter(wgpu::RequestAdapterError),
    /// The adapter refused to create a device.
    Device(wgpu::RequestDeviceError),
    /// The window surface could not be created or configured.
    Surface(String),
    /// Reading the rendered image back from the GPU failed.
    Readback(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAdapter(e) => write!(f, "no suitable GPU adapter: {e}"),
            Self::Device(e) => write!(f, "GPU device request failed: {e}"),
            Self::Surface(e) => write!(f, "surface error: {e}"),
            Self::Readback(e) => write!(f, "frame readback failed: {e}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// An RGBA8 image (sRGB), row-major, without row padding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

impl Image {
    /// Color of the pixel at (`x`, `y`), or `None` outside the image.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = ((y * self.width + x) * 4) as usize;
        self.rgba.get(i..i + 4)?.try_into().ok()
    }
}

/// Renders the demo scene at time `seconds` into an offscreen `width` × `height` image.
///
/// Creates its own GPU instance and device: meant for tests and tools, not for frame loops.
///
/// # Errors
///
/// [`RenderError::NoAdapter`] when no GPU (or software rasterizer) is available,
/// [`RenderError::Device`] or [`RenderError::Readback`] on GPU failures.
pub async fn render_offscreen(width: u32, height: u32, seconds: f32) -> Result<Image, RenderError> {
    let (width, height) = (width.max(1), height.max(1));
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions::default())
        .await
        .map_err(RenderError::NoAdapter)?;
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("offscreen device"),
            required_limits: portable_limits(&adapter),
            ..Default::default()
        })
        .await
        .map_err(RenderError::Device)?;

    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen target"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());

    // Rows copied out of a texture must be aligned to COPY_BYTES_PER_ROW_ALIGNMENT.
    let unpadded_row = width * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_row = unpadded_row.div_ceil(align) * align;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("offscreen readback"),
        size: u64::from(padded_row) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let renderer = CubeRenderer::new(&device, format, width, height);
    let mvp = cube_scene_matrix(seconds, aspect_ratio(width, height));
    queue.write_buffer(
        &renderer.uniform_buffer,
        0,
        bytemuck::cast_slice(&mvp.to_cols_array()),
    );
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("offscreen frame"),
    });
    renderer.encode(&mut encoder, &view);
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &target,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));

    let (sender, receiver) = std::sync::mpsc::channel();
    readback.map_async(wgpu::MapMode::Read, .., move |result| {
        // The receiver outlives the poll below; a send error cannot happen in practice.
        let _ = sender.send(result);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| RenderError::Readback(e.to_string()))?;
    receiver
        .recv()
        .map_err(|e| RenderError::Readback(e.to_string()))?
        .map_err(|e| RenderError::Readback(e.to_string()))?;

    let mut rgba = Vec::with_capacity((unpadded_row * height) as usize);
    {
        let mapped = readback
            .get_mapped_range(..)
            .map_err(|e| RenderError::Readback(e.to_string()))?;
        for row in mapped.chunks(padded_row as usize) {
            rgba.extend_from_slice(&row[..unpadded_row as usize]);
        }
    }
    readback.unmap();
    Ok(Image {
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverse_z_maps_near_plane_to_one_and_far_to_zero() {
        let camera = Camera::looking_at_origin(Vec3::new(0.0, 0.0, 5.0), 1.0);
        let proj = camera.projection();
        let near = proj.project_point3(Vec3::new(0.0, 0.0, -camera.z_near));
        let far = proj.project_point3(Vec3::new(0.0, 0.0, -1.0e7));
        assert!((near.z - 1.0).abs() < 1e-5, "near plane depth = {}", near.z);
        assert!(far.z > 0.0 && far.z < 1e-6, "far depth = {}", far.z);
    }

    #[test]
    fn srgb_encoding_matches_reference_values() {
        assert!(linear_to_srgb(0.0).abs() < 1e-12);
        assert!((linear_to_srgb(1.0) - 1.0).abs() < 1e-12);
        // Mid-grey: linear 0.214 is sRGB 0.5 (128/255).
        assert!((linear_to_srgb(0.214_041) - 0.5).abs() < 1e-4);
        assert!(needs_srgb_encoding(wgpu::TextureFormat::Rgba8Unorm));
        assert!(!needs_srgb_encoding(wgpu::TextureFormat::Bgra8UnormSrgb));
    }

    #[test]
    fn aspect_ratio_never_divides_by_zero() {
        assert!((aspect_ratio(0, 0) - 1.0).abs() < f32::EPSILON);
        assert!((aspect_ratio(1920, 1080) - 16.0 / 9.0).abs() < 1e-6);
    }

    /// Golden-image smoke test: the cube is drawn in the middle, the corners show the
    /// background. If the depth setup were wrong (e.g. `Less` with a 0.0 clear), nothing
    /// would pass the depth test and the center would be background too.
    #[test]
    fn offscreen_frame_shows_the_cube_over_the_background() {
        let image = match pollster::block_on(render_offscreen(128, 96, 0.7)) {
            Ok(image) => image,
            Err(RenderError::NoAdapter(e))
                if std::env::var_os("PLAT_RENDER_REQUIRE_GPU").is_none() =>
            {
                eprintln!(
                    "skipped: no GPU adapter ({e}); set PLAT_RENDER_REQUIRE_GPU=1 to fail instead"
                );
                return;
            }
            Err(e) => panic!("offscreen render failed: {e}"),
        };
        if let Some(dir) = std::env::var_os("PLAT_RENDER_SNAPSHOT_DIR") {
            write_png(&image, &std::path::Path::new(&dir).join("cube.png"));
        }

        let background = image.pixel(0, 0).expect("corner pixel");
        let corner = image
            .pixel(image.width - 1, image.height - 1)
            .expect("corner pixel");
        let center = image
            .pixel(image.width / 2, image.height / 2)
            .expect("center pixel");
        assert_eq!(background, corner, "both corners show the background");
        assert_ne!(
            center, background,
            "the cube covers the center of the frame"
        );
        assert_eq!(center[3], 255, "opaque output");
    }

    fn write_png(image: &Image, path: &std::path::Path) {
        let file = std::fs::File::create(path).expect("create snapshot file");
        let mut encoder =
            png::Encoder::new(std::io::BufWriter::new(file), image.width, image.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        writer.write_image_data(&image.rgba).expect("png data");
    }
}
