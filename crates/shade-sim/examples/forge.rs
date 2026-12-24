//! Forges rooms and says how it went:
//! `cargo run --release -p shade-sim --example forge -- rooms LEVEL FROM TO` prints for that many
//! seeds what was thrown away, how long solutions are and how long it took, replays every
//! solution and checks that the untouched room holds, and fails if one does not; `show LEVEL SEED`
//! prints one room and its solution; `openings SEED ROOMS` prints which candidate each of a
//! sequence's first rooms is; `hashes FROM TO` prints the rooms' and the solutions' hashes at every level, for
//! `scripts/cross-build-hashes.sh`.

use shade_sim::bot::wanders_out;
use shade_sim::forge::Reject;
use shade_sim::{Forge, Forged, Game, Level};
use std::time::Instant;

fn forge(seed: u64, level: u8) -> (Forged, [u32; 6]) {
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
        Some("openings") => {
            let count = u32::try_from(number(2)).unwrap_or(16);
            let attempt = |room: u32| {
                let level = Level::of_room(room);
                forge(shade_sim::forge::seed_of(number(1), room), level.0)
                    .0
                    .attempt
            };
            println!("{:?}", (0..count).map(attempt).collect::<Vec<u32>>());
        }
        _ => {
            for level in 1..=Level::LAST.0 {
                for seed in number(1)..=number(2) {
                    let (forged, _) = forge(seed, level);
                    let hash = replay(&forged).unwrap_or(0);
                    println!(
                        "{level} {seed} {} {} {hash:016x}",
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
    let mut rejected = [0; 6];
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
    let spread = |mut values: Vec<f64>| {
        values.sort_by(f64::total_cmp);
        let at = |share: f64| values[((values.len() - 1) as f64 * share) as usize];
        format!(
            "{:.1} / {:.1} / {:.1} / {:.1}",
            at(0.0),
            at(0.5),
            at(0.9),
            at(1.0)
        )
    };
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
