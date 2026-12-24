//! Plays without a window and writes frames as PNG files, to look at what a change does:
//! `cargo run --release -p shade-client -- --room 3 --way --frames 400 --screenshot shot.png`.

use crate::gpu::Gpu;
use crate::play::Play;
use crate::session::{FIRST_SEED, Place};
use std::path::{Path, PathBuf};

/// The command line.
#[derive(Default)]
pub struct Args {
    /// Play so many ticks offscreen instead of opening a window.
    pub frames: Option<u32>,
    /// Which room, counted from 1.
    pub seed: Option<u32>,
    pub room: Option<u32>,
    /// Play the forge's solution.
    way: bool,
    /// Where the last frame goes, and with `--every N` every N-th one, numbered.
    screenshot: Option<PathBuf>,
    every: Option<u32>,
    size: Option<(u32, u32)>,
}

/// Frames drawn before a picture.
const LOOK_BACK: u32 = 6;

const USAGE: &str = "usage: shade-client [--seed N] [--room N] \
    [--frames N [--way] [--screenshot FILE [--every N]] [--size WxH]]";

impl Args {
    pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut parsed = Self::default();
        while let Some(name) = args.next() {
            if name == "--way" {
                parsed.way = true;
                continue;
            }
            let value = args.next().ok_or(USAGE)?;
            let number = || value.parse::<u32>().map_err(|_| USAGE.to_owned());
            match name.as_str() {
                "--seed" => parsed.seed = Some(number()?),
                "--room" => parsed.room = Some(number()?),
                "--frames" => parsed.frames = Some(number()?),
                "--every" => parsed.every = Some(number()?.max(1)),
                "--screenshot" => parsed.screenshot = Some(value.into()),
                "--size" => {
                    let (width, height) = value.split_once('x').ok_or(USAGE)?;
                    let side = |side: &str| side.parse::<u32>().map_err(|_| USAGE.to_owned());
                    parsed.size = Some((side(width)?.max(1), side(height)?.max(1)));
                }
                _ => return Err(USAGE.to_owned()),
            }
        }
        Ok(parsed)
    }
}

pub fn run(args: &Args) -> Result<(), String> {
    let (width, height) = args.size.unwrap_or((1280, 720));
    let mut gpu = Gpu::offscreen(width, height)?;
    let place = Place {
        seed: args.seed.unwrap_or(FIRST_SEED),
        number: args.room.unwrap_or(1).saturating_sub(1),
    };
    let mut play = Play::new(&mut gpu, place, None, false);
    match crate::release::read(gpu.encoding()) {
        Ok(release) => play.stock(&mut gpu, release),
        Err(why) => crate::log(&why),
    }
    if args.way {
        play.show_way();
    }
    gpu.warm_up();
    let frames = args.frames.unwrap_or(1).max(1);
    let start = std::time::Instant::now();
    for frame in 1..=frames {
        // A hair over a tick, so that every frame plays exactly one. Drawn are only the pictures
        // and the few frames before each that its smoothing over time looks back on: a software
        // GPU takes a second for a frame.
        play.play(&mut gpu, shade_sim::TICK * 1.000_01);
        let last = frame == frames;
        let ahead = args
            .every
            .map_or(u32::MAX, |every| (every - frame % every) % every);
        let ahead = ahead.min(frames - frame);
        if ahead > LOOK_BACK {
            continue;
        }
        play.draw(&mut gpu)?;
        if ahead > 0 {
            continue;
        }
        let Some(path) = &args.screenshot else {
            continue;
        };
        if last {
            write(&gpu, path)?;
        } else {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            write(&gpu, &path.with_file_name(format!("{stem}-{frame:05}.png")))?;
        }
    }
    println!(
        "{} ms\n{}",
        start.elapsed().as_millis(),
        play.state(gpu.renderer())
    );
    Ok(())
}

fn write(gpu: &Gpu, path: &Path) -> Result<(), String> {
    let (width, height, pixels) = gpu.read_frame()?;
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&pixels))
        .map_err(|error| format!("{}: {error}", path.display()))
}
