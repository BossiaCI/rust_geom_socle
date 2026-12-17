// SPDX-License-Identifier: AGPL-3.0-only
//! Milestone G0 smoke test (PLAN-GLOBAL.md §2.5): a rotating cube with a depth buffer and a
//! reverse-Z perspective camera (rule R8), running unchanged on desktop, Android and the Web.
//!
//! Entry points:
//! - desktop: `src/main.rs` calls [`run`];
//! - Web: the same binary compiled to `wasm32` by `trunk` (see `index.html`);
//! - Android: `android_main`, called by `NativeActivity` (see `android/` and
//!   `scripts/android-apk.sh`).

use std::sync::Arc;

use plat_render::{CubeRenderer, RenderError, portable_limits};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};

/// Rotation speed of the demo, in scene seconds per frame (frame-based: `std::time::Instant`
/// does not exist on `wasm32-unknown-unknown`).
const SECONDS_PER_FRAME: f32 = 1.0 / 60.0;

/// Everything tied to one window surface. Dropped when Android suspends the app (the native
/// window is destroyed), recreated on resume.
struct Gpu {
    window: Arc<Window>,
    /// Kept to recreate the surface when it is lost.
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    /// sRGB format the frame is drawn through (see [`Gpu::with_backends`]).
    view_format: wgpu::TextureFormat,
    renderer: CubeRenderer,
}

/// Backend sets to try, in order (ADR-015).
///
/// On Android, Vulkan and GLES must not be enabled in the same instance: both would bind to
/// the same native window, and EGL then fails with `BadAlloc`. Vulkan is tried alone first,
/// then GLES alone as the fallback for devices without a usable Vulkan driver.
fn backend_candidates() -> &'static [wgpu::Backends] {
    const ANDROID: [wgpu::Backends; 2] = [wgpu::Backends::VULKAN, wgpu::Backends::GL];
    // Desktop: every native backend; Web: WebGPU if supported, WebGL2 otherwise.
    const OTHERS: [wgpu::Backends; 1] = [wgpu::Backends::all()];
    if cfg!(target_os = "android") {
        &ANDROID
    } else {
        &OTHERS
    }
}

/// `?backend=webgl` in the page URL forces the WebGL2 fallback, to test it or work around a
/// faulty WebGPU implementation (the Web counterpart of `WGPU_BACKEND` on native platforms).
fn web_backend_override_is_webgl() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.location().search().ok())
            .is_some_and(|query| query.contains("backend=webgl"))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

impl Gpu {
    async fn new(window: Arc<Window>) -> Result<Self, RenderError> {
        let mut last_error = None;
        for &backends in backend_candidates() {
            match Self::with_backends(window.clone(), backends).await {
                Ok(gpu) => return Ok(gpu),
                Err(e) => {
                    log::warn!("backends {backends:?} unavailable: {e}");
                    last_error = Some(e);
                }
            }
        }
        Err(last_error.unwrap_or_else(|| RenderError::Surface("no backend to try".into())))
    }

    async fn with_backends(
        window: Arc<Window>,
        backends: wgpu::Backends,
    ) -> Result<Self, RenderError> {
        let mut descriptor =
            wgpu::InstanceDescriptor::new_with_display_handle_from_env(Box::new(window.clone()));
        descriptor.backends &= backends;
        if web_backend_override_is_webgl() {
            descriptor.backends.remove(wgpu::Backends::BROWSER_WEBGPU);
        }
        // Uses WebGPU when the browser supports it, WebGL2 otherwise; native backends elsewhere.
        let instance = wgpu::util::new_instance_with_webgpu_detection(descriptor).await;
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| RenderError::Surface(e.to_string()))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(RenderError::NoAdapter)?;
        log::info!("GPU adapter: {:?}", adapter.get_info());

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("hello-wgpu device"),
                required_limits: portable_limits(&adapter),
                ..Default::default()
            })
            .await
            .map_err(RenderError::Device)?;

        let size = window.inner_size();
        let (width, height) = (size.width.max(1), size.height.max(1));
        let mut config = surface
            .get_default_config(&adapter, width, height)
            .ok_or_else(|| RenderError::Surface("surface not supported by the adapter".into()))?;
        let view_format = choose_srgb_target(&surface, &adapter, &mut config);
        surface.configure(&device, &config);
        let renderer = CubeRenderer::new(&device, view_format, width, height);

        Ok(Self {
            window,
            instance,
            surface,
            device,
            queue,
            config,
            view_format,
            renderer,
        })
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return; // Minimized: keep the previous configuration.
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.device, &self.config);
        self.renderer.resize(&self.device, size.width, size.height);
    }

    /// Recreates the surface from the window after it was lost: reconfiguring the old one is
    /// not enough, because its native surface may be gone.
    fn recreate_surface(&mut self) -> bool {
        match self.instance.create_surface(self.window.clone()) {
            Ok(surface) => {
                self.surface = surface;
                self.surface.configure(&self.device, &self.config);
                true
            }
            Err(e) => {
                log::error!("cannot recreate the lost surface: {e}");
                false
            }
        }
    }

    /// Draws one frame. Returns whether the animation should go on with another redraw
    /// request: not when nothing was presented and retrying at once would spin the CPU
    /// (occluded window, validation error). A redraw is then requested again by the window
    /// events that end the condition (see [`App::window_event`]).
    fn render(&mut self, seconds: f32) -> bool {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                return true;
            }
            wgpu::CurrentSurfaceTexture::Lost => return self.recreate_surface(),
            // The acquisition already waited for the timeout: retrying does not spin.
            wgpu::CurrentSurfaceTexture::Timeout => return true,
            wgpu::CurrentSurfaceTexture::Occluded => return false,
            wgpu::CurrentSurfaceTexture::Validation => {
                log::error!("surface validation error; frame skipped");
                return false;
            }
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.view_format),
            ..Default::default()
        });
        self.renderer
            .render(&self.device, &self.queue, &view, seconds);
        self.window.pre_present_notify();
        self.queue.present(frame);
        true
    }
}

/// Makes the frame be drawn in sRGB, so that colors match on every backend, and returns the
/// format of the view to render through.
///
/// 1. An sRGB surface format offered by the adapter is used directly (usual on Vulkan, Metal,
///    and often on GLES).
/// 2. Otherwise a non-sRGB surface is viewed as sRGB, when the device supports surface view
///    formats (browser canvases with WebGPU).
/// 3. Otherwise the surface is used as is, and `plat-render` encodes sRGB in its shaders.
fn choose_srgb_target(
    surface: &wgpu::Surface<'_>,
    adapter: &wgpu::Adapter,
    config: &mut wgpu::SurfaceConfiguration,
) -> wgpu::TextureFormat {
    let is_srgb = |format: &wgpu::TextureFormat| format.remove_srgb_suffix() != *format;
    if is_srgb(&config.format) {
        return config.format;
    }
    if let Some(format) = surface
        .get_capabilities(adapter)
        .formats
        .into_iter()
        .find(is_srgb)
    {
        config.format = format;
        return format;
    }
    let srgb_view = config.format.add_srgb_suffix();
    let view_formats_supported = adapter
        .get_downlevel_capabilities()
        .flags
        .contains(wgpu::DownlevelFlags::SURFACE_VIEW_FORMATS);
    if srgb_view != config.format && view_formats_supported {
        config.view_formats.push(srgb_view);
        return srgb_view;
    }
    log::info!(
        "no sRGB surface ({:?}): sRGB encoded in shaders",
        config.format
    );
    config.format
}

/// Events sent to the event loop from outside it.
#[derive(Debug)]
pub enum UserEvent {
    /// GPU initialization finished (asynchronous on the Web).
    GpuReady(Box<Result<GpuHandle, RenderError>>),
}

/// Opaque handle carrying an initialized [`Gpu`] through the event loop.
pub struct GpuHandle(Gpu);

impl std::fmt::Debug for GpuHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GpuHandle")
    }
}

struct App {
    proxy: EventLoopProxy<UserEvent>,
    gpu: Option<Gpu>,
    /// A window was created and its GPU initialization (asynchronous on the Web) is running.
    initializing: bool,
    frame: u64,
}

impl App {
    fn new(event_loop: &EventLoop<UserEvent>) -> Self {
        Self {
            proxy: event_loop.create_proxy(),
            gpu: None,
            initializing: false,
            frame: 0,
        }
    }

    fn window_attributes() -> winit::window::WindowAttributes {
        let attributes = Window::default_attributes().with_title("hello-wgpu: geom G0");
        // On the Web the canvas size comes from the page CSS: imposing a size here would make
        // the surface larger than the displayed canvas.
        #[cfg(target_arch = "wasm32")]
        let attributes = {
            use winit::platform::web::WindowAttributesExtWebSys;
            attributes.with_append(true)
        };
        #[cfg(not(target_arch = "wasm32"))]
        let attributes = attributes.with_inner_size(PhysicalSize::new(960, 640));
        attributes
    }

    fn start_gpu(&self, window: Arc<Window>) {
        let proxy = self.proxy.clone();
        let init = async move {
            let result = Gpu::new(window).await.map(GpuHandle);
            if proxy
                .send_event(UserEvent::GpuReady(Box::new(result)))
                .is_err()
            {
                log::warn!("event loop closed before the GPU was ready");
            }
        };
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(init);
        #[cfg(not(target_arch = "wasm32"))]
        pollster::block_on(init);
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() || self.initializing {
            return;
        }
        match event_loop.create_window(Self::window_attributes()) {
            Ok(window) => {
                self.initializing = true;
                self.start_gpu(Arc::new(window));
            }
            Err(e) => {
                log::error!("cannot create window: {e}");
                event_loop.exit();
            }
        }
    }

    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        // Android destroys the native window: release the surface, recreate it on resume.
        // On the Web, suspension means the page entered the back/forward cache: the canvas
        // survives, and winit does not remove a dropped window's canvas from the page, so
        // recreating the window would leave a stale canvas over the new one. Keep everything.
        if cfg!(not(target_arch = "wasm32")) {
            self.gpu = None;
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        if matches!(event, UserEvent::GpuReady(_)) {
            self.initializing = false;
        }
        match event {
            UserEvent::GpuReady(result) => match *result {
                Ok(GpuHandle(mut gpu)) => {
                    // Resize events received during the (asynchronous) initialization were
                    // dropped: catch up with the current size.
                    gpu.resize(gpu.window.inner_size());
                    gpu.window.request_redraw();
                    self.gpu = Some(gpu);
                }
                Err(e) => {
                    log::error!("GPU initialization failed: {e}");
                    event_loop.exit();
                }
            },
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                gpu.resize(size);
                gpu.window.request_redraw();
            }
            // Restart the animation that `render` paused while the window was hidden.
            WindowEvent::Occluded(occluded) => {
                log::info!("window occluded: {occluded}");
                if !occluded {
                    gpu.window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                self.frame += 1;
                if gpu.render(self.frame as f32 * SECONDS_PER_FRAME) {
                    gpu.window.request_redraw();
                }
            }
            _ => {}
        }
    }
}

/// Runs the demo on an existing event loop. Blocks until the window closes, except on the
/// Web where the browser drives the loop.
///
/// # Errors
///
/// Returns an error if the event loop fails (native platforms only).
pub fn run(event_loop: EventLoop<UserEvent>) -> Result<(), winit::error::EventLoopError> {
    let app = App::new(&event_loop);
    #[cfg(target_arch = "wasm32")]
    {
        use winit::platform::web::EventLoopExtWebSys;
        event_loop.spawn_app(app);
        Ok(())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut app = app;
        event_loop.run_app(&mut app)
    }
}

/// Builds the event loop for desktop and the Web.
///
/// # Errors
///
/// Returns an error if the platform refuses to create an event loop.
pub fn event_loop() -> Result<EventLoop<UserEvent>, winit::error::EventLoopError> {
    EventLoop::<UserEvent>::with_user_event().build()
}

/// Android entry point, called by `NativeActivity` through `android-activity`.
#[cfg(target_os = "android")]
// The symbol must not be mangled so that android-activity can find it: no other unsafe use.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;

    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("hello-wgpu"),
    );
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .with_android_app(app)
        .build();
    match event_loop {
        Ok(event_loop) => {
            if let Err(e) = run(event_loop) {
                log::error!("event loop error: {e}");
            }
        }
        Err(e) => log::error!("cannot create event loop: {e}"),
    }
}
