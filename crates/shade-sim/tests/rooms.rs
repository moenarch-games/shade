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
    for which in 0..4 {
        let mut forge = Forge::known(Level(level), which).expect("a room of every level");
        let known = loop {
            if let Some(forged) = forge.work() {
                break forged;
            }
        };
        assert_eq!(forge.rejected(), [0; 8], "level {level}, room {which}");
        assert!(replay(&known).solved(), "level {level}, room {which}");
        assert!(known.room.ideas.contains(&Idea::Cross));
        for idea in Level(level).ideas() {
            assert!(known.room.ideas.contains(idea), "{:?}", known.room.ideas);
        }
        if level > 1 {
            assert!(known.changes > 0 || known.room.things.iter().any(|t| t.motion.is_some()));
            assert!((0..3).all(|run| !wanders_out(&known.room, run, 1200)));
        }
        // Who does not take the store's word for it, but tests the candidate in every way, comes to
        // the same room and the same solution.
        let tested = Forge::from_attempt(1, Level(level), known.attempt).finish();
        assert_eq!(tested.attempt, known.attempt);
        assert_eq!(
            (&tested.room, tested.draw, &tested.acts, &tested.tape),
            (&known.room, known.draw, &known.acts, &known.tape)
        );
        let read = Room::from_json(&known.room.to_json()).unwrap();
        assert_eq!(read, known.room);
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
    carried: 10,
    lifted: 11,
    started: 12,
    waited_for: 13,
    chosen_and_started: 14,
    everything_that_moves: 15,
    a_cart: 16,
    a_turning_table: 17,
    a_platform: 18,
    out_onto_what_has_moved: 19,
    loaded_and_started: 20,
    two_motions: 21,
    every_motion: 22,
}

#[test]
fn the_first_rooms_teach_one_thing_after_the_other() {
    let levels: Vec<u8> = (0..42).map(|room| Level::of_room(room).0).collect();
    let mut seen = 0;
    for level in levels {
        // Level 9 is no lesson: it mixes the first eight.
        let next = if seen == 8 { 10 } else { seen + 1 };
        assert!(level <= next, "level {level} comes before {next}");
        seen = seen.max(level);
    }
    assert_eq!(seen, Level::LAST.0);
}
