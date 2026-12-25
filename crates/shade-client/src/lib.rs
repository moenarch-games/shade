//! Shade's client: one crate for the native window and the browser page. [`play`] plays a
//! [`session::Session`]'s rooms and shows them; [`app`] gives it a window, [`run`] also an
//! offscreen frame for captures.

mod app;
mod audio;
mod camera;
mod controls;
mod figure;
mod gamepad;
mod gpu;
mod hud;
mod kit;
#[cfg(not(target_arch = "wasm32"))]
mod offscreen;
mod painter;
mod play;
mod release;
mod session;
mod settings;
mod shape;
mod stage;
mod store;
mod texture;
mod ui;
#[cfg(target_arch = "wasm32")]
mod web;
mod works;

use session::{FIRST_SEED, Place};
use winit::event_loop::EventLoop;

/// Opens the window (or the page's canvas) and plays until it closes; with `--frames` it plays
/// offscreen instead.
///
/// # Panics
///
/// If the platform has no event loop.
pub fn run() {
    #[cfg(not(target_arch = "wasm32"))]
    let (seed, room) = match offscreen::Args::parse(std::env::args().skip(1)) {
        Ok(args) if args.frames.is_some() => {
            if let Err(error) = offscreen::run(&args) {
                fail(&error);
                std::process::exit(1);
            }
            return;
        }
        Ok(args) => (args.seed, args.room),
        Err(error) => {
            fail(&error);
            std::process::exit(2);
        }
    };
    #[cfg(target_arch = "wasm32")]
    let [seed, room] = ["seed", "room"].map(|name| web::query(name)?.parse::<u32>().ok());
    let event_loop = EventLoop::<app::Ready>::with_user_event()
        .build()
        .expect("an event loop");
    #[allow(unused_mut)]
    let mut app = app::App::new(event_loop.create_proxy(), place(seed, room));
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(error) = event_loop.run_app(&mut app) {
        fail(&error.to_string());
    }
    #[cfg(target_arch = "wasm32")]
    {
        use winit::platform::web::EventLoopExtWebSys;
        event_loop.spawn_app(app);
    }
}

/// The room to begin with: the one asked for (rooms count from 1), or where the player left off.
fn place(seed: Option<u32>, room: Option<u32>) -> Place {
    if seed.is_none() && room.is_none() {
        let left = store::read(store::Kept::Progress);
        if let Some(place) = left.and_then(|text| Place::read(&text)) {
            return place;
        }
    }
    Place {
        seed: seed.unwrap_or(FIRST_SEED),
        number: room.unwrap_or(1).saturating_sub(1),
    }
}

/// A seed from the clock, for a player who wants another room.
fn any_seed() -> u32 {
    let now = web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .unwrap_or_default();
    now.subsec_micros()
        .wrapping_mul(7)
        .wrapping_add(u32::try_from(now.as_secs() % 86_400).unwrap_or(0))
        % 1_000_000
}

fn log(message: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("{message}");
    #[cfg(target_arch = "wasm32")]
    web_sys::console::log_1(&message.into());
}

/// A fatal error: logged, and shown on the page in the browser.
fn fail(message: &str) {
    log(message);
    #[cfg(target_arch = "wasm32")]
    web::show_error(message);
}
