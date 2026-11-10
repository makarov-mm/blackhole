//! Event handling and the frame loop.
//!
//! Controls:
//!   left-drag    orbit the camera
//!   wheel        zoom
//!   Space        pause / resume the animation
//!   Up / Down    ray-march steps (quality vs. speed)
//!   R            reset the view
//!   Esc          quit
//!
//! Keys are matched by physical position, so they work with any keyboard layout.
//! While paused, frames are drawn only when the view changes.

use std::error::Error;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

use crate::camera::OrbitCamera;
use crate::graphics::Graphics;

const TITLE: &str = "Black Hole — Schwarzschild geodesics";
const WINDOW_SIZE: LogicalSize<f64> = LogicalSize::new(1280.0, 800.0);
const STEPS_DEFAULT: i32 = 400;
const STEPS_MIN: i32 = 100;
const STEPS_MAX: i32 = 900;
const STEPS_DELTA: i32 = 50;
/// Trackpad scroll distance treated as one wheel notch.
const PIXELS_PER_LINE: f64 = 50.0;
const FPS_INTERVAL: Duration = Duration::from_millis(500);

pub fn run() -> Result<(), Box<dyn Error>> {
    let event_loop = EventLoop::new()?;
    let mut app = App::new();
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

struct App {
    graphics: Option<Graphics>,
    camera: OrbitCamera,
    steps: i32,
    paused: bool,
    occluded: bool,
    dragging: bool,
    cursor: Option<PhysicalPosition<f64>>,
    /// Simulated time in seconds; kept in f64 so long sessions do not lose precision.
    sim_time: f64,
    /// Time of the previous animated frame; `None` restarts the clock without a jump.
    last_frame: Option<Instant>,
    fps: FpsCounter,
    error: Option<Box<dyn Error>>,
}

impl App {
    fn new() -> Self {
        Self {
            graphics: None,
            camera: OrbitCamera::new((WINDOW_SIZE.width / WINDOW_SIZE.height) as f32),
            steps: STEPS_DEFAULT,
            paused: false,
            occluded: false,
            dragging: false,
            cursor: None,
            sim_time: 0.0,
            last_frame: None,
            fps: FpsCounter::new(),
            error: None,
        }
    }

    fn window(&self) -> Option<&Window> {
        self.graphics.as_ref().map(Graphics::window)
    }

    fn request_redraw(&self) {
        if let Some(window) = self.window() {
            window.request_redraw();
        }
    }

    fn update_title(&self) {
        let Some(window) = self.window() else { return };
        let status = match (self.paused, self.fps.value) {
            (true, _) => "paused".to_owned(),
            (false, Some(fps)) if fps < 10.0 => format!("{fps:.1} fps"),
            (false, Some(fps)) => format!("{fps:.0} fps"),
            (false, None) => "…".to_owned(),
        };
        window.set_title(&format!("{TITLE} · {} steps · {status}", self.steps));
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, err: Box<dyn Error>) {
        self.error = Some(err);
        event_loop.exit();
    }

    fn on_key(&mut self, event_loop: &ActiveEventLoop, event: &KeyEvent) {
        let PhysicalKey::Code(code) = event.physical_key else {
            return;
        };
        match code {
            KeyCode::Escape => event_loop.exit(),
            KeyCode::Space if !event.repeat => {
                self.paused = !self.paused;
                self.last_frame = None;
                self.fps.reset();
            }
            KeyCode::ArrowUp => self.steps = (self.steps + STEPS_DELTA).min(STEPS_MAX),
            KeyCode::ArrowDown => self.steps = (self.steps - STEPS_DELTA).max(STEPS_MIN),
            KeyCode::KeyR => self.camera.reset(),
            _ => return,
        }
        self.update_title();
        self.request_redraw();
    }

    fn redraw(&mut self, event_loop: &ActiveEventLoop) {
        let Some(graphics) = &self.graphics else {
            return;
        };
        let now = Instant::now();
        if !self.paused {
            if let Some(last) = self.last_frame {
                self.sim_time += now.duration_since(last).as_secs_f64();
            }
            self.last_frame = Some(now);
        }

        // The shader takes f32 time; the f64 clock keeps it free of accumulated rounding.
        let time = self.sim_time as f32;
        if let Err(err) = graphics.draw(&self.camera.ray_basis(), time, self.steps) {
            self.fail(event_loop, err.into());
            return;
        }

        if !self.paused {
            if !self.occluded {
                graphics.window().request_redraw();
            }
            if self.fps.frame(now) {
                self.update_title();
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // Desktop platforms resume once; the window lives until exit.
        if self.graphics.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title(TITLE)
            .with_inner_size(WINDOW_SIZE);
        match Graphics::new(event_loop, attributes) {
            Ok(graphics) => {
                if let Some(aspect) = aspect_ratio(graphics.window().inner_size()) {
                    self.camera.set_aspect(aspect);
                }
                self.graphics = Some(graphics);
                self.update_title();
                self.request_redraw();
            }
            Err(err) => self.fail(event_loop, err),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.redraw(event_loop),
            WindowEvent::Resized(size) => {
                if let Some(graphics) = &self.graphics {
                    graphics.resize(size);
                }
                if let Some(aspect) = aspect_ratio(size) {
                    self.camera.set_aspect(aspect);
                }
                self.request_redraw();
            }
            WindowEvent::Occluded(occluded) => {
                self.occluded = occluded;
                if !occluded {
                    self.request_redraw();
                }
            }
            // A release outside an unfocused window may never arrive.
            WindowEvent::Focused(false) => self.dragging = false,
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.dragging = state.is_pressed();
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.dragging
                    && let Some(last) = self.cursor
                {
                    self.camera
                        .rotate((position.x - last.x) as f32, (position.y - last.y) as f32);
                    self.request_redraw();
                }
                self.cursor = Some(position);
            }
            WindowEvent::CursorLeft { .. } => self.cursor = None,
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(offset) => (offset.y / PIXELS_PER_LINE) as f32,
                };
                self.camera.zoom(lines);
                self.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                self.on_key(event_loop, &event)
            }
            _ => {}
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        // Release GL objects, context and window while the event loop is still alive.
        self.graphics = None;
    }
}

/// Width / height, or `None` for a degenerate (minimised) size.
fn aspect_ratio(size: PhysicalSize<u32>) -> Option<f32> {
    (size.width > 0 && size.height > 0).then(|| size.width as f32 / size.height as f32)
}

/// Frames per second, averaged over `FPS_INTERVAL`.
struct FpsCounter {
    value: Option<f64>,
    frames: u32,
    since: Option<Instant>,
}

impl FpsCounter {
    const fn new() -> Self {
        Self {
            value: None,
            frames: 0,
            since: None,
        }
    }

    fn reset(&mut self) {
        *self = Self::new();
    }

    /// Counts a frame; returns `true` when a new average is available.
    fn frame(&mut self, now: Instant) -> bool {
        let Some(since) = self.since else {
            self.since = Some(now);
            return false;
        };
        self.frames += 1;
        let elapsed = now.duration_since(since);
        if elapsed < FPS_INTERVAL {
            return false;
        }
        self.value = Some(f64::from(self.frames) / elapsed.as_secs_f64());
        self.frames = 0;
        self.since = Some(now);
        true
    }
}
