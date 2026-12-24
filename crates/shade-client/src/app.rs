//! The window (or the page's canvas): it feeds the pointer, the wheel and keys to the [`Play`] and
//! draws a frame whenever the display wants one.

use crate::audio::Sounds;
use crate::gpu::Gpu;
use crate::play::Play;
use crate::session::Place;
use render_engine::glam::Vec2;
use std::sync::Arc;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::keyboard::PhysicalKey;
use winit::window::{Window, WindowId};

pub type GpuReady = Result<Gpu, String>;

/// Browsers report a wheel notch as about this many pixels.
const PIXELS_PER_NOTCH: f64 = 90.0;

pub struct App {
    proxy: EventLoopProxy<GpuReady>,
    window: Option<Arc<Window>>,
    /// The GPU comes later in a browser.
    playing: Option<(Gpu, Play)>,
    place: Place,
    pointer: Vec2,
    drag: Option<MouseButton>,
    last: Option<Instant>,
}

#[allow(clippy::cast_possible_truncation)]
fn point(at: PhysicalPosition<f64>) -> Vec2 {
    Vec2::new(at.x as f32, at.y as f32)
}

impl App {
    pub fn new(proxy: EventLoopProxy<GpuReady>, place: Place) -> Self {
        Self {
            proxy,
            window: None,
            playing: None,
            place,
            pointer: Vec2::ZERO,
            drag: None,
            last: None,
        }
    }

    fn draw(&mut self, event_loop: &ActiveEventLoop) {
        let (Some(window), Some((gpu, play))) = (&self.window, &mut self.playing) else {
            return;
        };
        let size = window.inner_size();
        if (size.width, size.height) != gpu.size() {
            gpu.resize(size.width, size.height);
        }
        #[allow(clippy::cast_possible_truncation)]
        play.set_density(window.scale_factor() as f32);
        let now = Instant::now();
        let seconds = self
            .last
            .replace(now)
            .map_or(0.0, |last| (now - last).as_secs_f32().min(0.1));
        play.play(gpu, seconds);
        if let Err(error) = play.draw(gpu) {
            crate::fail(&error);
            event_loop.exit();
            return;
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::publish(&play.state(gpu.renderer()));
        window.request_redraw();
    }

    fn button(&mut self, button: MouseButton, state: ElementState) {
        let Some((_, play)) = &mut self.playing else {
            return;
        };
        if state == ElementState::Released {
            self.drag.take_if(|held| *held == button);
            return;
        }
        play.unlock_sound();
        if button != MouseButton::Left || !play.press(self.pointer) {
            self.drag = Some(button);
        }
    }
}

impl ApplicationHandler<GpuReady> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        #[allow(unused_mut)]
        let mut attributes = Window::default_attributes()
            .with_title("Shade")
            .with_inner_size(LogicalSize::new(1280, 720));
        #[cfg(target_arch = "wasm32")]
        {
            use winit::platform::web::WindowAttributesExtWebSys;
            // The page's style sizes the canvas.
            attributes = Window::default_attributes().with_append(true);
        }
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                crate::fail(&format!("no window: {error}"));
                event_loop.exit();
                return;
            }
        };
        self.window = Some(window.clone());
        let proxy = self.proxy.clone();
        let create = async move {
            let _ = proxy.send_event(Gpu::new(window).await);
        };
        #[cfg(not(target_arch = "wasm32"))]
        pollster::block_on(create);
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(create);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, gpu: GpuReady) {
        match gpu {
            Ok(mut gpu) => {
                let play = Play::new(&mut gpu, self.place, Some(Sounds::new()), true);
                gpu.warm_up();
                self.playing = Some((gpu, play));
                #[cfg(target_arch = "wasm32")]
                crate::web::ready();
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            Err(error) => {
                crate::fail(&error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.draw(event_loop),
            WindowEvent::MouseInput { button, state, .. } => self.button(button, state),
            WindowEvent::CursorMoved { position, .. } => {
                let by = point(position) - self.pointer;
                self.pointer = point(position);
                if let Some((gpu, play)) = &mut self.playing {
                    play.point(self.pointer);
                    if self.drag.is_some() {
                        #[allow(clippy::cast_precision_loss)]
                        play.drag(by / gpu.size().1 as f32);
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let Some((_, play)) = &mut self.playing {
                    #[allow(clippy::cast_possible_truncation)]
                    let notches = match delta {
                        MouseScrollDelta::LineDelta(_, lines) => lines,
                        MouseScrollDelta::PixelDelta(by) => (by.y / PIXELS_PER_NOTCH) as f32,
                    };
                    play.zoom(notches.clamp(-3.0, 3.0));
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let (Some((_, play)), PhysicalKey::Code(code)) =
                    (&mut self.playing, event.physical_key)
                {
                    let down = event.state.is_pressed();
                    if down {
                        play.unlock_sound();
                        if !event.repeat && play.type_key(code) {
                            return;
                        }
                    }
                    play.controls().key(code, down, event.repeat);
                }
            }
            WindowEvent::Focused(false) => {
                self.drag = None;
                if let Some((_, play)) = &mut self.playing {
                    play.controls().release_all();
                }
            }
            _ => {}
        }
    }
}
