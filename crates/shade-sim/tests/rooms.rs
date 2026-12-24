//! What the forge promises of its rooms: solved by its own solution in the real game, closed to
//! who touches nothing, the same for the same seed.

use shade_sim::bot::wanders_out;
use shade_sim::{Forge, Forged, Game, Idea, Level, Room};

fn replay(forged: &Forged) -> Game {
    let mut game = Game::new(forged.room.clone());
    for &input in &forged.tape {
        game.tick(input);
    }
    game
}

/// Rooms of one level; the test runner takes the levels side by side.
fn keeps_its_promises(level: u8) {
    // Two crossings take the longest to forge.
    for seed in 0..if level == 8 { 2 } else { 4 } {
        let forged = Forge::new(seed, Level(level)).finish();
        assert!(replay(&forged).solved(), "level {level}, seed {seed}");
        assert!(forged.room.ideas.contains(&Idea::Cross));
        for idea in Level(level).ideas() {
            assert!(forged.room.ideas.contains(idea), "{:?}", forged.room.ideas);
        }
        if level > 1 {
            assert!(forged.changes > 0);
            assert!((0..3).all(|run| !wanders_out(&forged.room, run, 1200)));
        }
        // The attempt that was found good leads to the same room at once.
        let again = Forge::from_attempt(seed, Level(level), forged.attempt).finish();
        assert_eq!(again, forged);
        let read = Room::from_json(&forged.room.to_json()).unwrap();
        assert_eq!(read, forged.room);
    }
}

macro_rules! levels {
    ($($name:ident: $level:literal,)*) => {
        $(#[test]
        fn $name() {
            keeps_its_promises($level);
        })*
    };
}

levels! {
    crossing: 1,
    one_thing: 2,
    a_lamp: 3,
    a_lamps_height: 4,
    turning: 5,
    two_things: 6,
    two_lights: 7,
    two_crossings: 8,
    everything: 9,
}

#[test]
fn the_first_rooms_teach_one_thing_after_the_other() {
    let levels: Vec<u8> = (0..16).map(|room| Level::of_room(room).0).collect();
    let mut seen = 0;
    for level in levels {
        assert!(level <= seen + 1, "level {level} comes before {}", seen + 1);
        seen = seen.max(level);
    }
    assert_eq!(seen, 8);
}
