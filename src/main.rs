//! GoreCore native window: winit window + wgpu renderer (the Rust port of
//! the Blood `main.blood` app). Linux only: native Vulkan via wgpu —
//! there is no web/wasm target anywhere in this project.
//!
//! Shows the first Gore Core scene — a 32x32 grid on the height-0 plane
//! with a cube resting at the origin — through a freecam:
//!
//! * **click** the window to capture the mouse (real OS pointer lock via
//!   winit cursor grab; the Blood ui host had no pointer lock, so its
//!   capture was logical only); **Esc** releases it, **Esc** again quits.
//! * **WASD** fly while held, **Q/E** down/up, **arrow keys** look,
//!   **wheel** sets fly speed, **Space** toggles the cube spin, **R**
//!   resets the camera to the home view.
//!
//! Movement input is held-key state integrated every frame (the Blood
//! version's fix for auto-repeat-dependent movement, kept): full speed
//! while a key is down, clean stop on release. The frame loop runs in
//! `about_to_wait` with a clamped delta time.

use std::sync::Arc;
use std::time::Instant;

use gorecore::math3::Vec3;
use gorecore::render;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{
    DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowAttributes, WindowId};
use wgpu::util::DeviceExt;

/// Initial window size in logical pixels: the Blood viewport's 880x560.
const WINDOW_W: f64 = 880.0;
const WINDOW_H: f64 = 560.0;
/// Cube spin speed in rad/s (the Blood tick drove it 0.012 rad per 16 ms).
const SPIN_RATE: f32 = 0.75;
/// Mouse-look sensitivity in radians per motion count (Blood's factor).
const LOOK_SENS: f32 = 0.005;
/// Arrow-key look rates in rad/s. Blood applied fixed steps per key repeat
/// event; held rates feel the same but are frame-rate independent.
const ARROW_YAW_RATE: f32 = 2.4;
const ARROW_PITCH_RATE: f32 = 1.2;
/// Fly-speed limits for the wheel (Blood values), and the default speed.
const SPEED_MIN: f32 = 0.5;
const SPEED_MAX: f32 = 24.0;
/// Movement bounds on height (Blood values).
const MIN_Y: f32 = -20.0;
const MAX_Y: f32 = 100.0;

const SHADER: &str = r#"
struct Uniforms {
    mvp: mat4x4<f32>,
};

@group(0)
@binding(0)
var<uniform> uniforms: Uniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) color: vec3<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec3<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.color = input.color;
    out.clip_position = uniforms.mvp * vec4<f32>(input.position, 1.0);
    return out;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(input.color, 1.0);
}
"#;

/// `position` at offset 0, `color` at offset 12 (after the [f32; 3]).
const VERTEX_ATTRIBUTES: &[wgpu::VertexAttribute] = &[
    wgpu::VertexAttribute {
        offset: 0,
        shader_location: 0,
        format: wgpu::VertexFormat::Float32x3,
    },
    wgpu::VertexAttribute {
        offset: 12,
        shader_location: 1,
        format: wgpu::VertexFormat::Float32x3,
    },
];

fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<render::Vert>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: VERTEX_ATTRIBUTES,
    }
}

/// Freecam + scene-animation state (the Blood `State`, minus the tick
/// plumbing it needed for its message loop).
struct CamState {
    pos: Vec3,
    yaw: f32,
    pitch: f32,
    angle: f32,
    spinning: bool,
    speed: f32,
    capturing: bool,
    held_w: bool,
    held_a: bool,
    held_s: bool,
    held_d: bool,
    held_q: bool,
    held_e: bool,
    held_arrow_left: bool,
    held_arrow_right: bool,
    held_arrow_up: bool,
    held_arrow_down: bool,
}

impl CamState {
    fn new() -> Self {
        Self {
            pos: render::HOME_POS,
            yaw: render::HOME_YAW,
            pitch: render::HOME_PITCH,
            angle: 0.6,
            spinning: false,
            speed: 6.0,
            capturing: false,
            held_w: false,
            held_a: false,
            held_s: false,
            held_d: false,
            held_q: false,
            held_e: false,
            held_arrow_left: false,
            held_arrow_right: false,
            held_arrow_up: false,
            held_arrow_down: false,
        }
    }

    /// Back to the home view (position/yaw/pitch), keys cleared — the Blood
    /// version's ResetView (spin, angle, and speed are kept).
    fn reset_view(&mut self) {
        self.pos = render::HOME_POS;
        self.yaw = render::HOME_YAW;
        self.pitch = render::HOME_PITCH;
        self.clear_held();
    }

    /// Clears every held movement/look key (used on capture release, so a
    /// key still physically down does not keep flying you after Esc).
    fn clear_held(&mut self) {
        self.held_w = false;
        self.held_a = false;
        self.held_s = false;
        self.held_d = false;
        self.held_q = false;
        self.held_e = false;
        self.held_arrow_left = false;
        self.held_arrow_right = false;
        self.held_arrow_up = false;
        self.held_arrow_down = false;
    }
}

/// The GPU side: surface, device, pipelines, and the per-frame MVP uniform.
struct Gpu {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    line_pipeline: wgpu::RenderPipeline,
    tri_pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uniform_buffer: wgpu::Buffer,
    // Kept alive for its view's lifetime; recreated on resize.
    _depth_texture: wgpu::Texture,
    depth_view: wgpu::TextureView,
}

fn create_depth(device: &wgpu::Device, width: u32, height: u32) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth texture"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

impl Gpu {
    fn new(window: Arc<Window>) -> Self {
        let size = window.inner_size();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            // Linux/Vulkan only (no web, no OpenGL fallback): a Vulkan
            // driver (Mesa on Linux Mint) is required.
            backends: wgpu::Backends::VULKAN,
            flags: wgpu::InstanceFlags::empty(),
            dx12_shader_compiler: wgpu::Dx12Compiler::default(),
            gles_minor_version: wgpu::Gles3MinorVersion::default(),
        });
        let surface = instance
            .create_surface(window)
            .expect("failed to create a wgpu surface from the window");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::default(),
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .expect("no suitable GPU adapter found - GoreCore needs a Vulkan-capable GPU/driver");
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("gorecore device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                ..Default::default()
            },
            None,
        ))
        .expect("failed to request a GPU device");

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .or_else(|| caps.formats.first().copied())
            .expect("the surface reports no texture formats");
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let (_depth_texture, depth_view) = create_depth(&device, config.width, config.height);

        // One shared MVP uniform + bind group for both pipelines.
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mvp uniform"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mvp layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(64),
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mvp bind group"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gorecore pipeline layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gorecore shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });

        // Two pipelines over the same shader/uniform: one draws the grid as
        // a line list, the other the cube as triangles. Both are
        // depth-tested (LessEqual) with depth writes; no face culling, so
        // winding never matters as the cube spins.
        let make_pipeline = |label: &'static str, topology: wgpu::PrimitiveTopology| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: "vs_main",
                    compilation_options: Default::default(),
                    buffers: &[vertex_layout()],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: "fs_main",
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology,
                    strip_index_format: None,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    polygon_mode: wgpu::PolygonMode::Fill,
                    unclipped_depth: false,
                    conservative: false,
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: true,
                    depth_compare: wgpu::CompareFunction::LessEqual,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: 1,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                multiview: None,
                cache: None,
            })
        };
        let line_pipeline = make_pipeline("grid lines", wgpu::PrimitiveTopology::LineList);
        let tri_pipeline = make_pipeline("cube triangles", wgpu::PrimitiveTopology::TriangleList);

        Self {
            surface,
            device,
            queue,
            config,
            line_pipeline,
            tri_pipeline,
            bind_group,
            uniform_buffer,
            _depth_texture,
            depth_view,
        }
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.device, &self.config);
        let (texture, view) = create_depth(&self.device, size.width, size.height);
        self._depth_texture = texture;
        self.depth_view = view;
    }

    fn render(&self, state: &CamState) {
        let frame = render::build_frame(state.angle);
        let aspect = self.config.width as f32 / self.config.height as f32;
        let mvp = render::view_projection(state.pos, state.yaw, state.pitch, aspect);
        self.queue.write_buffer(&self.uniform_buffer, 0, bytemuck::cast_slice(&mvp.0));

        // The scene is tiny (132 line verts + 36 tri verts), so fresh
        // vertex buffers per frame are simpler than pooling and plenty
        // fast at this scale.
        let line_buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("grid vertices"),
            contents: bytemuck::cast_slice(&frame.lines),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let tri_buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cube vertices"),
            contents: bytemuck::cast_slice(&frame.tris),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let texture = match self.surface.get_current_texture() {
            Ok(t) => t,
            Err(wgpu::SurfaceError::Lost) => {
                // The swap chain went away (suspend/resume, mode change):
                // rebuild it and pick the frame up on the next redraw.
                self.surface.configure(&self.device, &self.config);
                return;
            }
            Err(_) => return,
        };
        let view = texture.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let [r, g, b] = render::clear_color();

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("gorecore frame"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gorecore pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: r as f64,
                            g: g as f64,
                            b: b as f64,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.line_pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, line_buffer.slice(..));
            pass.draw(0..frame.lines.len() as u32, 0..1);
            pass.set_pipeline(&self.tri_pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, tri_buffer.slice(..));
            pass.draw(0..frame.tris.len() as u32, 0..1);
        }
        self.queue.submit(Some(encoder.finish()));
        texture.present();
    }
}

/// The winit application: window, GPU renderer, and input/state handling.
struct App {
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    state: CamState,
    last_tick: Instant,
}

fn axis(positive: bool, negative: bool) -> f32 {
    let p = if positive { 1.0 } else { 0.0 };
    let n = if negative { 1.0 } else { 0.0 };
    p - n
}

impl App {
    fn new() -> Self {
        Self {
            window: None,
            gpu: None,
            state: CamState::new(),
            last_tick: Instant::now(),
        }
    }

    /// Turns OS pointer lock (cursor grab + hidden cursor) on or off. The
    /// Blood ui host had no pointer lock, so its capture was logical only;
    /// here Esc truly uncaptures the mouse. Locked grab is preferred, with
    /// a confined-grab fallback where the platform refuses locking.
    fn set_capture(&mut self, on: bool) {
        self.state.capturing = on;
        if !on {
            self.state.clear_held();
        }
        if let Some(window) = self.window.clone() {
            if on {
                if window.set_cursor_grab(CursorGrabMode::Locked).is_err()
                    && window.set_cursor_grab(CursorGrabMode::Confined).is_err()
                {
                    eprintln!("warning: could not grab the cursor; mouse-look unavailable");
                }
                window.set_cursor_visible(false);
            } else {
                let _ = window.set_cursor_grab(CursorGrabMode::None);
                window.set_cursor_visible(true);
            }
        }
    }

    fn on_key(&mut self, key_event: KeyEvent, event_loop: &ActiveEventLoop) {
        let PhysicalKey::Code(code) = key_event.physical_key else {
            return;
        };
        match key_event.state {
            ElementState::Pressed => match code {
                KeyCode::KeyW => self.state.held_w = true,
                KeyCode::KeyA => self.state.held_a = true,
                KeyCode::KeyS => self.state.held_s = true,
                KeyCode::KeyD => self.state.held_d = true,
                KeyCode::KeyQ => self.state.held_q = true,
                KeyCode::KeyE => self.state.held_e = true,
                KeyCode::ArrowLeft => self.state.held_arrow_left = true,
                KeyCode::ArrowRight => self.state.held_arrow_right = true,
                KeyCode::ArrowUp => self.state.held_arrow_up = true,
                KeyCode::ArrowDown => self.state.held_arrow_down = true,
                KeyCode::Escape => {
                    if self.state.capturing {
                        self.set_capture(false);
                    } else {
                        event_loop.exit();
                    }
                }
                KeyCode::Space => {
                    if !key_event.repeat {
                        self.state.spinning = !self.state.spinning;
                    }
                }
                KeyCode::KeyR => {
                    if !key_event.repeat {
                        self.state.reset_view();
                    }
                }
                _ => {}
            },
            ElementState::Released => match code {
                KeyCode::KeyW => self.state.held_w = false,
                KeyCode::KeyA => self.state.held_a = false,
                KeyCode::KeyS => self.state.held_s = false,
                KeyCode::KeyD => self.state.held_d = false,
                KeyCode::KeyQ => self.state.held_q = false,
                KeyCode::KeyE => self.state.held_e = false,
                KeyCode::ArrowLeft => self.state.held_arrow_left = false,
                KeyCode::ArrowRight => self.state.held_arrow_right = false,
                KeyCode::ArrowUp => self.state.held_arrow_up = false,
                KeyCode::ArrowDown => self.state.held_arrow_down = false,
                _ => {}
            },
        }
    }

    /// One simulation step: cube spin, arrow-key look, and held-key flight
    /// (full speed while a key is down, normalized diagonals, height
    /// clamped — the Blood Tick behaviour, dt-based).
    fn update(&mut self, dt: f32) {
        if self.state.spinning {
            self.state.angle += SPIN_RATE * dt;
        }
        if self.state.held_arrow_left {
            self.state.yaw += ARROW_YAW_RATE * dt;
        }
        if self.state.held_arrow_right {
            self.state.yaw -= ARROW_YAW_RATE * dt;
        }
        if self.state.held_arrow_up {
            self.state.pitch = render::clamp_pitch(self.state.pitch - ARROW_PITCH_RATE * dt);
        }
        if self.state.held_arrow_down {
            self.state.pitch = render::clamp_pitch(self.state.pitch + ARROW_PITCH_RATE * dt);
        }
        let mf = axis(self.state.held_w, self.state.held_s);
        let mr = axis(self.state.held_d, self.state.held_a);
        let mu = axis(self.state.held_e, self.state.held_q);
        if mf != 0.0 || mr != 0.0 || mu != 0.0 {
            let dir = render::forward(self.state.yaw, self.state.pitch)
                .scale(mf)
                .add(render::right_of(self.state.yaw).scale(mr))
                .add(Vec3::new(0.0, mu, 0.0))
                .normalized();
            let next = self.state.pos.add(dir.scale(self.state.speed * dt));
            self.state.pos = Vec3::new(next.x, next.y.clamp(MIN_Y, MAX_Y), next.z);
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let attributes = WindowAttributes::default()
            .with_title("Gore Core")
            .with_inner_size(LogicalSize::new(WINDOW_W, WINDOW_H));
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .expect("failed to create the Gore Core window"),
        );
        self.gpu = Some(Gpu::new(window.clone()));
        self.window = Some(window);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput { event: key_event, .. } => {
                self.on_key(key_event, event_loop)
            }
            // Click toggles mouse capture (pointer lock on/off).
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let capture = !self.state.capturing;
                self.set_capture(capture);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if dy > 0.0 {
                    self.state.speed = (self.state.speed * 1.15).clamp(SPEED_MIN, SPEED_MAX);
                } else if dy < 0.0 {
                    self.state.speed = (self.state.speed * 0.87).clamp(SPEED_MIN, SPEED_MAX);
                }
            }
            WindowEvent::Resized(size) => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(size);
                }
            }
            // Losing focus releases capture and clears held keys.
            WindowEvent::Focused(false) => self.set_capture(false),
            WindowEvent::RedrawRequested => {
                if let Some(gpu) = &self.gpu {
                    gpu.render(&self.state);
                }
            }
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if !self.state.capturing {
            return;
        }
        if let DeviceEvent::MouseMotion { delta } = event {
            self.state.yaw -= delta.0 as f32 * LOOK_SENS;
            self.state.pitch = render::clamp_pitch(self.state.pitch + delta.1 as f32 * LOOK_SENS);
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        // Clamp dt so a stall (drag, suspend) never teleports the camera.
        let dt = now.duration_since(self.last_tick).as_secs_f32().min(0.05);
        self.last_tick = now;
        self.update(dt);
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

fn main() {
    // winit 0.30: creating the platform event loop can fail (no display
    // connection etc.), so `EventLoop::new()` returns a Result.
    let event_loop = EventLoop::new().expect("failed to create the event loop");
    let mut app = App::new();
    event_loop
        .run_app(&mut app)
        .expect("GoreCore event loop failed");
}
