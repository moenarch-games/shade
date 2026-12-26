//! Forges rooms and says how it went:
//! `cargo run --release -p shade-sim --example forge -- rooms LEVEL FROM TO` prints for that many
//! seeds what was thrown away, how long solutions are and how long it took, replays every
//! solution and checks that the untouched room holds, and fails if one does not; `show LEVEL SEED`
//! prints one room and its solution; `candidates LEVEL SEED SECONDS` says what becomes of one seed's
//! candidates within so many seconds; `hunt LEVEL PART SECONDS` looks for rooms for the
//! store (`src/forge/rooms.txt`), `known LEVEL FROM TO` makes the store's again and checks them;
//! `hashes FROM TO` prints the hashes of the store's rooms and their solutions at every level, for
//! `scripts/cross-build-hashes.sh`.

use shade_sim::bot::wanders_out;
use shade_sim::forge::Reject;
use shade_sim::{Forge, Forged, Game, Level};
use std::time::Instant;

fn forge(seed: u64, level: u8) -> (Forged, [u32; 8]) {
    let mut forge = Forge::new(seed, Level(level));
    loop {
        if let Some(forged) = forge.work() {
            return (forged, forge.rejected());
        }
    }
}

/// Plays the solution anew; the state's hash at its end, if it solves the room.
fn replay(forged: &Forged) -> Option<u64> {
    let mut game = Game::new(forged.room.clone());
    for &input in &forged.tape {
        game.tick(input);
    }
    game.solved().then(|| game.state_hash())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| args.get(i).and_then(|a| a.parse::<u64>().ok()).unwrap_or(1);
    match args.first().map(String::as_str) {
        Some("rooms") => rooms(u8::try_from(number(1)).unwrap_or(1), number(2), number(3)),
        Some("show") => {
            let (forged, rejected) = forge(number(2), u8::try_from(number(1)).unwrap_or(1));
            println!("{}", forged.room.to_json());
            println!(
                "{:#?}\n{rejected:?} share {} ticks {}",
                forged.acts,
                forged.share,
                forged.tape.len()
            );
        }
        Some("candidates") => {
            candidates(u8::try_from(number(1)).unwrap_or(10), number(2), number(3))
        }
        Some("hunt") => hunt(
            u8::try_from(number(1)).unwrap_or(1),
            u32::try_from(number(2)).unwrap_or(0),
            number(3),
        ),
        Some("known") => known(
            u8::try_from(number(1)).unwrap_or(1),
            usize::try_from(number(2)).unwrap_or(0),
            usize::try_from(number(3)).unwrap_or(1),
        ),
        _ => {
            for level in 1..=Level::LAST.0 {
                for which in number(1)..=number(2) {
                    let which = usize::try_from(which).unwrap_or(0);
                    let Some(room) = Forge::known(Level(level), which) else {
                        continue;
                    };
                    let forged = room.finish();
                    let hash = replay(&forged).unwrap_or(0);
                    println!(
                        "{level} {which} {} {} {hash:016x}",
                        forged.attempt,
                        forged.tape.len()
                    );
                }
            }
        }
    }
}

#[allow(clippy::cast_precision_loss)]
fn rooms(level: u8, from: u64, to: u64) {
    let mut rejected = [0; 8];
    let (mut times, mut ticks, mut changes) = (Vec::new(), Vec::new(), Vec::new());
    let (mut shares, mut attempts) = (Vec::new(), Vec::new());
    let (mut broken, mut escaped) = (0, 0);
    for seed in from..=to {
        let start = Instant::now();
        let (forged, thrown) = forge(seed, level);
        times.push(start.elapsed().as_secs_f64() * 1e3);
        for (sum, n) in rejected.iter_mut().zip(thrown) {
            *sum += n;
        }
        if replay(&forged).is_none() {
            broken += 1;
            println!("seed {seed}: the solution does not solve it");
        }
        if level > 1 {
            // Somebody who touches nothing, for eight times twenty seconds.
            escaped += (0..8)
                .filter(|&i| wanders_out(&forged.room, i, 1200))
                .count();
        }
        ticks.push(forged.tape.len() as f64 / 60.0);
        changes.push(forged.changes as f64);
        shares.push(forged.share * 100.0);
        attempts.push(f64::from(forged.attempt) + 1.0);
    }
    println!(
        "level {level}: {} rooms, {broken} broken, {escaped} left untouched",
        to - from + 1
    );
    for (why, n) in Reject::ALL.iter().zip(rejected) {
        println!("  {why:?}: {n}");
    }
    println!("  (least / median / 90 % / most)");
    println!("  solution, seconds: {}", spread(ticks));
    println!("  changes: {}", spread(changes));
    println!("  arrangements that work, %: {}", spread(shares));
    println!("  candidates a room: {}", spread(attempts));
    println!("  forging, ms: {}", spread(times));
    if broken + escaped > 0 {
        std::process::exit(1);
    }
}

/// Looks for good rooms among a millionth part of the store's candidates for so many seconds.
/// Prints them as `rooms.txt` has them, one a line.
fn hunt(level: u8, part: u32, seconds: u64) {
    let start = Instant::now();
    let mut forge = Forge::from_attempt(1, Level(level), part * 1_000_000);
    while start.elapsed().as_secs() < seconds {
        if let Some(forged) = forge.work() {
            println!("{level}: {}/{}", forged.attempt, forged.draw);
            let rejected = forge.rejected();
            forge = Forge::from_attempt(1, Level(level), forged.attempt + 1);
            forge.count(rejected);
        }
    }
    let rejected = Reject::ALL.iter().zip(forge.rejected());
    let rejected: Vec<String> = rejected.map(|(why, n)| format!("{why:?} {n}")).collect();
    eprintln!("level {level}, part {part}: {}", rejected.join(", "));
}

/// Makes the store's rooms of a level again and says how that went: whether each is the very room it
/// was, whether its solution solves it and the untouched room holds, how long it takes.
#[allow(clippy::cast_precision_loss)]
fn known(level: u8, from: usize, to: usize) {
    let (mut times, mut portions, mut ticks) = (Vec::new(), Vec::new(), Vec::new());
    let (mut broken, mut escaped) = (0, 0);
    for which in from..to {
        let Some(mut forge) = Forge::known(Level(level), which) else {
            break;
        };
        let start = Instant::now();
        let mut portion = 0.0_f64;
        let forged = loop {
            let begun = Instant::now();
            let forged = forge.work();
            portion = portion.max(begun.elapsed().as_secs_f64() * 1e3);
            if let Some(forged) = forged {
                break forged;
            }
        };
        times.push(start.elapsed().as_secs_f64() * 1e3);
        portions.push(portion);
        ticks.push(forged.tape.len() as f64 / 60.0);
        if forge.rejected() != [0; 8] || replay(&forged).is_none() {
            broken += 1;
            println!("level {level}, room {which}: not what the store says");
        }
        if level > 1 {
            // Where the lamps go by themselves one can get out without touching anything, but not blindly.
            let runs = (0..4).filter(|&i| wanders_out(&forged.room, i, 1200));
            if runs.count() > 0 {
                escaped += 1;
                let (attempt, draw) = (forged.attempt, forged.draw);
                println!("level {level}, room {which}: somebody strays out of {attempt}/{draw}");
            }
        }
    }
    println!(
        "level {level}: {} rooms, {broken} broken, {escaped} left untouched",
        times.len()
    );
    println!("  (least / median / 90 % / most)");
    println!("  solution, seconds: {}", spread(ticks));
    println!("  making it, ms: {}", spread(times));
    println!("  longest portion, ms: {}", spread(portions));
    if broken + escaped > 0 {
        std::process::exit(1);
    }
}

/// The least, the median, what nine tenths stay below, and the most.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn spread(mut values: Vec<f64>) -> String {
    if values.is_empty() {
        return "none".to_owned();
    }
    values.sort_by(f64::total_cmp);
    let at = |share: f64| values[((values.len() - 1) as f64 * share) as usize];
    format!(
        "{:.1} / {:.1} / {:.1} / {:.1}",
        at(0.0),
        at(0.5),
        at(0.9),
        at(1.0)
    )
}

/// What moves in a room, and what stands on it when it is solved.
fn moving(forged: &Forged) -> String {
    let mut game = Game::new(forged.room.clone());
    for &input in &forged.tape {
        game.tick(input);
    }
    let kinds = game.things().iter().filter_map(|thing| {
        let of = thing.on.map(|_| "with ").or(thing.motion.map(|_| ""))?;
        Some(format!("{of}{}", thing.kind))
    });
    kinds.collect::<Vec<_>>().join(", ")
}

/// What becomes of a seed's candidates, and what the time goes into.
fn candidates(level: u8, seed: u64, seconds: u64) {
    let mut forge = Forge::new(seed, Level(level));
    let start = Instant::now();
    let (mut spent, mut portion) = ([0.0_f64; 9], 0.0_f64);
    let (mut made, mut last) = (0, start);
    while start.elapsed().as_secs() < seconds {
        let before = forge.rejected();
        let begun = Instant::now();
        let forged = forge.work();
        portion = portion.max(begun.elapsed().as_secs_f64());
        let after = forge.rejected();
        let why = (0..8).find(|&i| after[i] > before[i]);
        if let Some(why) = why.or(forged.is_some().then_some(8)) {
            spent[why] += last.elapsed().as_secs_f64();
            last = Instant::now();
        }
        if let Some(forged) = forged {
            made += 1;
            println!(
                "attempt {} draw {}: {:.1} s, {:?}, {}",
                forged.attempt,
                forged.draw,
                forged.tape.len() as f64 / 60.0,
                forged.room.ideas,
                moving(&forged)
            );
            let rejected = forge.rejected();
            forge = Forge::from_attempt(seed, Level(level), forged.attempt + 1);
            forge.count(rejected);
        }
    }
    println!(
        "level {level}: {made} rooms, longest portion {:.1} ms",
        portion * 1e3
    );
    for (i, why) in Reject::ALL.iter().enumerate() {
        println!("  {why:?}: {}, {:.1} s", forge.rejected()[i], spent[i]);
    }
    println!("  made: {:.1} s", spent[8]);
}
