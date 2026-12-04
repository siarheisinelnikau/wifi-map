//! CPU rasterization -> retained bitmap -> softbuffer Win32 GDI. No GPU API.
#[cfg(windows)]
use crate::instance::{Incoming, Primary};
#[cfg(windows)]
use crate::window_geometry::{MIN_HEIGHT, MIN_WIDTH, Placement};
use crate::{
    app::{PendingAction, WifiApp},
    appearance,
    render::{Bitmap, LaunchRecording},
    splash::{self, Animation},
    workers::EventSink,
};
use std::{
    num::NonZeroU32,
    path::PathBuf,
    rc::Rc,
    sync::mpsc,
    time::{Duration, Instant},
};
use wifi_map::{preferences::Theme, scheduling::FrameSchedule};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::{Window, WindowId},
};

pub enum Event {
    Wake,
    Probe(Probe),
    ProbeEscape,
    #[cfg(windows)]
    Launch(Incoming),
    Accessibility(egui_winit::accesskit_winit::Event),
}
pub enum Probe {
    IdleStart,
    Minimize,
    MinimizedStart,
    Restore,
    Finish,
}

pub enum ProbeMode {
    Lifecycle,
    SkipSplash,
    RecordLaunch(PathBuf),
}

fn start_probe(proxy: EventLoopProxy<Event>, skip: bool) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("wifimap-lifecycle-probe".into())
        .spawn(move || {
            if skip {
                std::thread::sleep(Duration::from_millis(220));
                if proxy.send_event(Event::ProbeEscape).is_err() {
                    return;
                }
            }
            for (delay, step) in [
                (2_000, Probe::IdleStart),
                (5_000, Probe::Minimize),
                (600, Probe::MinimizedStart),
                (5_000, Probe::Restore),
                (2_000, Probe::Finish),
            ] {
                std::thread::sleep(Duration::from_millis(delay));
                if proxy.send_event(Event::Probe(step)).is_err() {
                    break;
                }
            }
        })?;
    Ok(())
}
impl From<egui_winit::accesskit_winit::Event> for Event {
    fn from(event: egui_winit::accesskit_winit::Event) -> Self {
        Self::Accessibility(event)
    }
}
#[derive(Default)]
struct Statistics {
    layouts: u64,
    splash_frames: u64,
    first_splash_present: Option<Instant>,
    splash_visible_ms: Option<u128>,
    input_repaints: u64,
    cursor_repaints: u64,
    timer_repaints: u64,
    rasters: u64,
    presents: u64,
    layout_us: u128,
    raster_us: u128,
    present_us: u128,
    max_frame_us: u128,
}
struct RenderState {
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    _context: softbuffer::Context<Rc<Window>>,
    window: Rc<Window>,
    ctx: egui::Context,
    input: egui_winit::State,
    bitmap: Bitmap,
    schedule: FrameSchedule,
    theme: Theme,
    #[cfg(windows)]
    placement: Placement,
    /// The window is shown but kept off the screen until its first frame is presented.
    #[cfg(windows)]
    cloaked: bool,
}
pub struct Host {
    proxy: EventLoopProxy<Event>,
    state: Option<RenderState>,
    app: Option<WifiApp>,
    initial: Option<PathBuf>,
    stats: Statistics,
    diagnostics: Option<PathBuf>,
    error: Option<String>,
    update_failed: Option<PathBuf>,
    splash: Option<Animation>,
    probe: Option<ProbeMode>,
    probe_escape: bool,
    recording: Option<LaunchRecording>,
    samples: Vec<String>,
    activations: u32,
    #[cfg(windows)]
    launch_waiting: Vec<Incoming>,
}
#[cfg(windows)]
impl RenderState {
    fn uncloak(&mut self) {
        if std::mem::take(&mut self.cloaked) {
            crate::window_geometry::cloak(&self.window, false);
        }
    }
}
impl Host {
    fn create(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Box<dyn std::error::Error>> {
        let rgba = appearance::icon()?;
        let icon =
            winit::window::Icon::from_rgba(rgba.as_raw().clone(), rgba.width(), rgba.height())?;
        let attributes = Window::default_attributes()
            .with_title("WifiMap")
            .with_visible(false)
            .with_inner_size(LogicalSize::new(1280.0, 860.0))
            .with_window_icon(Some(icon.clone()));
        #[cfg(windows)]
        let attributes = {
            use winit::platform::windows::WindowAttributesExtWindows;
            attributes
                .with_taskbar_icon(Some(icon))
                .with_min_inner_size(LogicalSize::new(MIN_WIDTH, MIN_HEIGHT))
        };
        let window = Rc::new(event_loop.create_window(attributes)?);
        #[cfg(windows)]
        let placement = Placement::restore(&window);
        let context = softbuffer::Context::new(window.clone())?;
        let surface = softbuffer::Surface::new(&context, window.clone())?;
        let ctx = egui::Context::default();
        appearance::load_logo(&ctx, &rgba);
        let mut input = egui_winit::State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            Some(8192),
        );
        input.init_accesskit(event_loop, &window, self.proxy.clone());
        let (tx, receiver) = mpsc::channel();
        let proxy = self.proxy.clone();
        let sink = EventSink::new(tx, move || {
            let _ = proxy.send_event(Event::Wake);
        });
        let mut app = WifiApp::new(ctx.clone(), receiver, sink, self.initial.take());
        app.check_updates(false);
        if splash::enabled(&app.prefs) && splash::system_motion_enabled() {
            self.splash = Some(Animation::default());
        }
        if let Some(path) = &self.update_failed {
            app.status = Some(wifi_map::error::AppError::detail(
                "update_install",
                path.with_extension("error.txt").display(),
            ));
        }
        appearance::apply_style(&ctx, app.prefs.theme, app.prefs.reduced_motion);
        let theme = app.prefs.theme;
        window.set_theme(Some(native_theme(theme)));
        self.app = Some(app);
        self.state = Some(RenderState {
            surface,
            _context: context,
            window: window.clone(),
            ctx,
            input,
            bitmap: Bitmap::default(),
            schedule: FrameSchedule::default(),
            theme,
            #[cfg(windows)]
            placement,
            #[cfg(windows)]
            cloaked: true,
        });
        // AccessKit must be initialized before first visibility. The first frame is presented
        // while the window is cloaked, so it never shows as an unpainted white rectangle.
        #[cfg(windows)]
        crate::window_geometry::cloak(&window, true);
        window.set_visible(true);
        window.request_redraw();
        if let Some(mode) = self.probe.take() {
            let skip = matches!(mode, ProbeMode::SkipSplash);
            if let ProbeMode::RecordLaunch(directory) = mode {
                self.recording = Some(LaunchRecording::new(directory));
            }
            start_probe(self.proxy.clone(), skip)?;
        }
        #[cfg(windows)]
        for incoming in std::mem::take(&mut self.launch_waiting) {
            self.accept_launch(incoming);
        }
        Ok(())
    }
    #[cfg(windows)]
    fn accept_launch(&mut self, incoming: Incoming) {
        let (Some(state), Some(app)) = (&mut self.state, &mut self.app) else {
            self.launch_waiting.push(incoming);
            return;
        };
        let launch = incoming.launch;
        if app.exit
            || matches!(app.pending, Some(PendingAction::Close))
            || (launch.open.is_some() && !app.can_enqueue_open())
        {
            let _ = incoming.accepted.send(false);
            return;
        }
        if incoming.accepted.send(true).is_err() {
            return;
        }
        self.splash = None;
        if let Some(path) = launch.open {
            app.enqueue_open(path);
        }
        if let Some(path) = launch.update_failed {
            app.status = Some(wifi_map::error::AppError::detail(
                "update_install",
                path.with_extension("error.txt").display(),
            ));
        }
        state.window.set_minimized(false);
        state.window.focus_window();
        state.schedule.visibility(true);
        state.schedule.invalidate();
        self.activations += 1;
    }
    fn draw(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Box<dyn std::error::Error>> {
        let Some(state) = &mut self.state else {
            return Ok(());
        };
        let Some(app) = &mut self.app else {
            return Ok(());
        };
        if state.window.is_minimized() == Some(true) {
            state.schedule.visibility(false);
            #[cfg(windows)]
            state.uncloak();
            return Ok(());
        }
        if !state.schedule.visible {
            return Ok(());
        }
        let size = state.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        // Defensive bound for a CPU bitmap; Windows still owns desktop composition.
        if size.width as u64 * size.height as u64 > 32_000_000 {
            return Err("Window exceeds bitmap size limit".into());
        }
        if state.bitmap.size != [size.width, size.height] {
            state.bitmap.resize([size.width, size.height]);
            state.surface.resize(
                NonZeroU32::new(size.width).unwrap(),
                NonZeroU32::new(size.height).unwrap(),
            )?;
            state.schedule.invalidate();
        }
        let start = Instant::now();
        let compose = state.schedule.dirty;
        if compose {
            let mut raw = state.input.take_egui_input(&state.window);
            egui_winit::update_viewport_info(
                raw.viewports.entry(egui::ViewportId::ROOT).or_default(),
                &state.ctx,
                &state.window,
                self.stats.layouts == 0,
            );
            if std::mem::take(&mut self.probe_escape) && self.splash.is_some() {
                raw.events.push(egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: Some(egui::Key::Escape),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let frame = if let Some(animation) = &mut self.splash {
                // A click or key press runs the ending of the launch scene at once.
                if splash::skip_requested(&raw.events) {
                    animation.dismiss(start);
                }
                // Input used to skip the splash also belongs to this frame, including
                // any matching release. Keep it away from workspace controls.
                raw.events.clear();
                animation.frame(start)
            } else {
                None
            };
            if frame.is_none() {
                self.splash = None;
            }
            let layout = Instant::now();
            let output = state.ctx.run(raw, |ctx| {
                if frame.is_none_or(splash::Frame::shows_workspace) {
                    app.ui(ctx);
                } else {
                    app.drain_events(ctx);
                }
                if let Some(frame) = frame {
                    splash::paint(ctx, app.prefs.theme, app.text(), frame);
                    ctx.request_repaint_after(frame.next_frame());
                }
            });
            if state.theme != app.prefs.theme {
                state.theme = app.prefs.theme;
                state.window.set_theme(Some(native_theme(state.theme)));
            }
            self.stats.layouts += 1;
            self.stats.splash_frames += u64::from(frame.is_some());
            self.stats.layout_us += layout.elapsed().as_micros();
            state
                .input
                .handle_platform_output(&state.window, output.platform_output);
            let delay = output
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .map(|v| v.repaint_delay)
                .unwrap_or(Duration::MAX);
            let raster = Instant::now();
            state.bitmap.draw(
                &state.ctx,
                output.shapes,
                &output.textures_delta,
                output.pixels_per_point,
            );
            self.stats.rasters += 1;
            self.stats.raster_us += raster.elapsed().as_micros();
            state.schedule.completed(Instant::now(), delay);
            let name = if app.project.name.is_empty() {
                app.text().get("untitled")
            } else {
                &app.project.name
            };
            state.window.set_title(&format!(
                "{}{} — WifiMap",
                if app.dirty { "* " } else { "" },
                name
            ));
        }
        let present = Instant::now();
        let mut buffer = state.surface.buffer_mut()?;
        buffer.copy_from_slice(&state.bitmap.pixels);
        buffer.present()?;
        #[cfg(windows)]
        state.uncloak();
        self.stats.presents += 1;
        let presented = Instant::now();
        if self.stats.presents == 1
            && self.diagnostics.is_some()
            && let Ok(position) = state.window.outer_position()
        {
            let size = state.window.outer_size();
            self.samples.push(format!(
                "first_window={},{},{},{},scale:{},theme:{:?}",
                position.x,
                position.y,
                size.width,
                size.height,
                state.window.scale_factor(),
                state.theme
            ));
        }
        #[cfg(windows)]
        if self.splash.is_none() {
            state.placement.workspace_presented(&state.window);
        }
        if let Some(animation) = &mut self.splash {
            animation.presented(presented);
            self.stats.first_splash_present.get_or_insert(presented);
        } else if let Some(first) = self.stats.first_splash_present {
            self.stats
                .splash_visible_ms
                .get_or_insert_with(|| (presented - first).as_millis());
        }
        if compose && let Some(recording) = &mut self.recording {
            recording.presented(presented, &state.bitmap, self.splash.is_some());
        }
        self.stats.present_us += present.elapsed().as_micros();
        self.stats.max_frame_us = self.stats.max_frame_us.max(start.elapsed().as_micros());
        if app.exit {
            app.cancel.cancel();
            app.update_cancel.cancel();
            event_loop.exit();
        }
        Ok(())
    }
    fn fail(&mut self, event_loop: &ActiveEventLoop, error: impl ToString) {
        self.error = Some(error.to_string());
        event_loop.exit();
    }
}
impl ApplicationHandler<Event> for Host {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(ControlFlow::Wait);
        if self.state.is_none()
            && let Err(e) = self.create(event_loop)
        {
            self.fail(event_loop, e);
        }
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(state) = &mut self.state else {
            return;
        };
        if state.window.id() != id {
            return;
        }
        match event {
            WindowEvent::CloseRequested => {
                if let Some(app) = &mut self.app {
                    app.request_action(PendingAction::Close);
                    if app.exit {
                        event_loop.exit();
                        return;
                    }
                    state.window.set_minimized(false);
                    state.schedule.visibility(true);
                    state.schedule.invalidate();
                }
            }
            WindowEvent::Occluded(hidden) => {
                state
                    .schedule
                    .visibility(!hidden && state.window.is_minimized() != Some(true));
            }
            WindowEvent::Resized(size) => {
                state.schedule.visibility(
                    size.width > 0 && size.height > 0 && state.window.is_minimized() != Some(true),
                );
                state.schedule.invalidate();
                #[cfg(windows)]
                state.placement.observe(&state.window);
            }
            WindowEvent::Moved(_) => {
                #[cfg(windows)]
                state.placement.observe(&state.window);
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.draw(event_loop) {
                    self.fail(event_loop, e);
                }
                return;
            }
            _ => {}
        }
        if let Some(state) = &mut self.state {
            let response = state.input.on_window_event(&state.window, &event);
            // The launch scene has no hover states. Keep motion on its frame
            // deadline and leave presses free to skip immediately.
            if response.repaint
                && !(self.splash.is_some()
                    && matches!(
                        event,
                        WindowEvent::CursorMoved { .. } | WindowEvent::MouseWheel { .. }
                    ))
            {
                self.stats.input_repaints += 1;
                self.stats.cursor_repaints +=
                    u64::from(matches!(event, WindowEvent::CursorMoved { .. }));
                state.schedule.invalidate();
            }
        }
    }
    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Event) {
        #[cfg(windows)]
        if let Event::Launch(incoming) = event {
            self.accept_launch(incoming);
            return;
        }
        let Some(state) = &mut self.state else {
            return;
        };
        match event {
            Event::Wake => state.schedule.invalidate(),
            Event::ProbeEscape => {
                self.probe_escape = true;
                state.schedule.invalidate();
            }
            Event::Probe(step) => {
                let name = match step {
                    Probe::IdleStart => "idle_start",
                    Probe::Minimize => "idle_end",
                    Probe::MinimizedStart => "minimized_start",
                    Probe::Restore => "minimized_end",
                    Probe::Finish => "restored",
                };
                self.samples.push(format!(
                    "{name}={},{},{},minimized:{}",
                    self.stats.layouts,
                    self.stats.rasters,
                    self.stats.presents,
                    state.window.is_minimized().unwrap_or(false),
                ));
                self.samples.push(format!(
                    "causes_{name}=inputs:{},cursor:{},timers:{}",
                    self.stats.input_repaints,
                    self.stats.cursor_repaints,
                    self.stats.timer_repaints,
                ));
                match step {
                    Probe::Minimize => {
                        state.schedule.visibility(false);
                        state.window.set_minimized(true);
                    }
                    Probe::Restore => {
                        state.window.set_minimized(false);
                        state.schedule.visibility(true);
                    }
                    Probe::Finish => event_loop.exit(),
                    _ => {}
                }
            }
            #[cfg(windows)]
            Event::Launch(_) => unreachable!(),
            Event::Accessibility(event) => {
                if event.window_id == state.window.id() {
                    match event.window_event {
                        egui_winit::accesskit_winit::WindowEvent::InitialTreeRequested => {
                            state.ctx.enable_accesskit()
                        }
                        egui_winit::accesskit_winit::WindowEvent::ActionRequested(request) => {
                            state.input.on_accesskit_action_request(request)
                        }
                        egui_winit::accesskit_winit::WindowEvent::AccessibilityDeactivated => {
                            state.ctx.disable_accesskit()
                        }
                    }
                    state.schedule.invalidate();
                }
            }
        }
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(state) = &mut self.state {
            let now = Instant::now();
            if state
                .schedule
                .deadline()
                .is_some_and(|deadline| deadline <= now)
            {
                self.stats.timer_repaints += 1;
            }
            if state.schedule.take_due(now) {
                state.window.request_redraw();
            }
            event_loop.set_control_flow(
                state
                    .schedule
                    .deadline()
                    .map(ControlFlow::WaitUntil)
                    .unwrap_or(ControlFlow::Wait),
            );
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
    fn exiting(&mut self, _: &ActiveEventLoop) {
        #[cfg(windows)]
        if self.error.is_none()
            && let Some(state) = &mut self.state
        {
            state.placement.save(&state.window);
        }
        if let Some(app) = &mut self.app {
            app.cancel.cancel();
            app.update_cancel.cancel();
            app.worker.cancel();
        }
        if let Some(path) = &self.diagnostics {
            let mut data = format!(
                "backend=egui_software_backend 0.0.2 -> softbuffer 0.4.8 Win32 GDI\nlayouts={}\nrasters={}\npresents={}\nlayout_us={}\nraster_us={}\npresent_us={}\nmax_frame_us={}\n",
                self.stats.layouts,
                self.stats.rasters,
                self.stats.presents,
                self.stats.layout_us,
                self.stats.raster_us,
                self.stats.present_us,
                self.stats.max_frame_us
            );
            use std::fmt::Write as _;
            let _ = writeln!(data, "activations={}", self.activations);
            let _ = writeln!(data, "splash_frames={}", self.stats.splash_frames);
            let _ = writeln!(
                data,
                "splash_visible_ms={}",
                self.stats.splash_visible_ms.unwrap_or(0)
            );
            let _ = writeln!(
                data,
                "project_loaded={}",
                self.app.as_ref().is_some_and(|app| app.path.is_some())
            );
            for sample in &self.samples {
                let _ = writeln!(data, "{sample}");
            }
            let _ = wifi_map::persistence::atomic_write(path, data.as_bytes());
        }
    }
}
fn native_theme(theme: Theme) -> winit::window::Theme {
    match theme {
        Theme::Dark => winit::window::Theme::Dark,
        Theme::Light => winit::window::Theme::Light,
    }
}

pub fn run(
    initial: Option<PathBuf>,
    diagnostics: Option<PathBuf>,
    update_failed: Option<PathBuf>,
    probe: Option<ProbeMode>,
    #[cfg(windows)] primary: Primary,
) -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::<Event>::with_user_event().build()?;
    #[cfg(windows)]
    {
        let proxy = event_loop.create_proxy();
        primary.listen(move |incoming| proxy.send_event(Event::Launch(incoming)).is_ok())?;
    }
    let mut host = Host {
        proxy: event_loop.create_proxy(),
        state: None,
        app: None,
        splash: None,
        initial,
        stats: Statistics::default(),
        diagnostics,
        error: None,
        update_failed,
        probe,
        probe_escape: false,
        recording: None,
        samples: Vec::new(),
        activations: 0,
        #[cfg(windows)]
        launch_waiting: Vec::new(),
    };
    event_loop.run_app(&mut host)?;
    if let Some(error) = host.error {
        return Err(error.into());
    }
    if let Some(recording) = host.recording {
        recording.save()?;
    }
    Ok(())
}
