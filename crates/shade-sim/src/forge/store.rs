//! Rooms known to be good. To find one, the forge looks at up to some thousands of candidates and
//! proves of most that they are worth nothing, which takes seconds; to make one that it has found
//! before takes a moment. So every level has some hundreds in `rooms.txt`, found and checked with
//! `examples/forge.rs`, and a sequence draws from them in an order of its own.

use super::{Forge, Level, mix};
use std::sync::OnceLock;

/// The seed all rooms of the store are made from.
pub(super) const SEED: u64 = 1;

/// A line for each level: its number, then `attempt/draw` for each room.
const ROOMS: &str = include_str!("rooms.txt");

/// Which candidates of [`SEED`] are good, and which of their arrangements solves them, by level.
fn all() -> &'static [Vec<(u32, u32)>] {
    static ALL: OnceLock<Vec<Vec<(u32, u32)>>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut levels = vec![Vec::new(); usize::from(Level::LAST.0) + 1];
        for line in ROOMS.lines() {
            let Some((level, rooms)) = line.split_once(':') else {
                continue;
            };
            let level = level.trim().parse().ok();
            let level = level.and_then(|level: usize| levels.get_mut(level));
            let rooms = rooms.split_whitespace().filter_map(|room| {
                let (attempt, draw) = room.split_once('/')?;
                Some((attempt.parse().ok()?, draw.parse().ok()?))
            });
            if let Some(level) = level {
                level.extend(rooms);
            }
        }
        levels
    })
}

pub(super) fn room(level: Level, which: usize) -> Option<Forge> {
    let &(attempt, draw) = all().get(usize::from(level.0))?.get(which)?;
    let mut forge = Forge::from_attempt(SEED, level, attempt);
    forge.trusted = Some(draw);
    Some(forge)
}

/// The room of a level that comes in a sequence after so `many` others of the same level. All of the
/// level's come before one comes again.
pub(super) fn known(level: Level, seed: u64, many: usize) -> Option<Forge> {
    let count = all().get(usize::from(level.0))?.len() as u64;
    if count == 0 {
        return None;
    }
    let dice = mix(mix(seed) ^ u64::from(level.0));
    // Steps that share no divisor with the count go through all of them.
    let mut step = 1 + (dice >> 32) % count;
    while common(step, count) > 1 {
        step += 1;
    }
    let which = (dice % count + step * (many as u64 % count)) % count;
    room(level, usize::try_from(which).ok()?)
}

fn common(mut a: u64, mut b: u64) -> u64 {
    while b > 0 {
        (a, b) = (b, a % b);
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sequence_repeats_no_room_before_it_had_all() {
        for level in 1..=Level::LAST.0 {
            let count = all()[usize::from(level)].len();
            assert!(count >= 100, "level {level} has {count}");
            for seed in [1, 2, 77] {
                let attempt = |i| known(Level(level), seed, i).unwrap().attempt;
                let mut seen: Vec<u32> = (0..count).map(attempt).collect();
                seen.sort_unstable();
                seen.dedup();
                assert_eq!(seen.len(), count, "level {level}, seed {seed}");
            }
        }
    }
}
