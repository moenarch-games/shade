//! The rules on moving ground, in a room small enough to work out: a crate from 1.5 m to 2.5 m
//! before the back wall and a lamp 5 m before it. What bears the figure is the shadow of the
//! crate's upper edge at the back, 3.5 m from the lamp: it goes 3/7 as far as the lamp, the
//! other way.

use shade_sim::game::{CROSSING, SHADOW};
use shade_sim::ground;
use shade_sim::math::{P2, p2};
use shade_sim::{Event, Game, Input, Mode, Room};

/// A room 12 m long with `things` and a floor, plaster at the back, the player at `x`.
fn room(x: f64, things: &str) -> Game {
    let text = format!(
        r#"{{"size":[12,5,7],"plaster":["back"],"bottom":0,
            "solids":[{{"look":"floor","from":[0,-3,0],"to":[12,0,7]}}],
            "things":[{things}],
            "start":[{x},0,0.7],"goal":[[11,2,0],[12,3,1]],"door":"right","ideas":[]}}"#
    );
    Game::new(Room::from_json(&text).unwrap())
}

const CRATE: &str = r#"{"kind":"crate","at":[5,0,2]}"#;

/// A lamp on a line, that goes there and back in 5 s each way, or once when it is started.
fn lamp(from: [f64; 3], to: [f64; 3], gait: &str, running: bool) -> String {
    format!(
        r#"{{"kind":"lamp.trolley","at":[9,0,5],"motion":{{"path":{{"line":{{"from":{from:?},"to":{to:?}}}}},
            "gait":{gait},"running":{running}}}}}"#
    )
}

const SHUTTLE: &str = r#"{"shuttle":{"travel":300,"rest":60}}"#;
const ONCE: &str = r#"{"once":{"lead":120,"travel":300}}"#;

fn press(name: &str) -> Input {
    Input {
        cross: name == "cross",
        hold: name == "hold",
        rewind: name == "rewind",
        restart: name == "restart",
        jump: name == "jump",
        ..Input::default()
    }
}

fn wait(game: &mut Game, ticks: u32) -> Vec<Event> {
    let events = (0..ticks).flat_map(|_| game.tick(Input::default()));
    events.collect()
}

fn step_in(game: &mut Game) {
    assert_eq!(game.tick(press("cross")), [Event::SteppedIn]);
    wait(game, u32::from(CROSSING) + 2);
    assert_eq!(game.mode(), Mode::Wall(0));
}

/// Nothing solid reaches into the figure, and the ground is under its sole.
fn stands_well(game: &Game) {
    let (at, shadows) = (game.on_wall(), &game.shadows()[0]);
    let (radius, height) = SHADOW;
    let (low, high) = (p2(at.u, at.v + radius), p2(at.u, at.v + height - radius));
    let gap = |low, high| {
        let gaps = shadows.solids().map(|solid| solid.distance(low, high));
        gaps.fold(at.v + radius, f64::min) - radius
    };
    let off = gap(low, high);
    assert!((-0.003..0.008).contains(&off), "{off} at {at:?}");
}

#[test]
fn a_shadow_carries_who_stands_on_it_as_far_as_it_goes() {
    let mut game = room(
        5.9,
        &format!(
            "{CRATE},{}",
            lamp([3.0, 1.6, 5.0], [7.0, 1.6, 5.0], SHUTTLE, true)
        ),
    );
    step_in(&mut game);
    let (from, lamp) = (
        game.on_wall(),
        shade_sim::scene::lights(game.things()).1.remove(0),
    );
    let lamp_x = |game: &Game| match game.lights()[0].source {
        shade_sim::shadow::Source::Point(at) => at.x,
        shade_sim::shadow::Source::Far(_) => 0.0,
    };
    let start = lamp_x(&game);
    assert_eq!(game.lights()[0], lamp);
    let mut last = from;
    let mut fastest: f64 = 0.0;
    for _ in 0..700 {
        assert!(game.tick(Input::default()).is_empty());
        let at = game.on_wall();
        assert!(game.figure().grounded, "{at:?}");
        stands_well(&game);
        let should = from.u - (lamp_x(&game) - start) * 3.0 / 7.0;
        assert!((at.u - should).abs() < 0.004, "{at:?}, not {should}");
        assert!((at.v - from.v).abs() < 0.004, "{at:?}");
        fastest = fastest.max((at.u - last.u).abs());
        last = at;
    }
    assert!(fastest > 0.008, "it was carried at {fastest} a tick");
}

#[test]
fn a_shadow_that_grows_lifts_who_stands_on_it_and_one_that_sinks_lets_them_down() {
    let mut game = room(
        5.0,
        &format!(
            "{CRATE},{}",
            lamp([5.0, 1.8, 5.0], [5.0, 0.6, 5.0], SHUTTLE, true)
        ),
    );
    step_in(&mut game);
    // Above the crate its upper edge at the back bears, below it the one at the front.
    let top = |lamp: f64| [3.5, 2.5].map(|far| lamp + (1.0 - lamp) * 5.0 / far);
    let top = |lamp: f64| top(lamp)[0].max(top(lamp)[1]);
    let (mut low, mut high) = (f64::MAX, f64::MIN);
    for _ in 0..720 {
        game.tick(Input::default());
        let shade_sim::shadow::Source::Point(lamp) = game.lights()[0].source else {
            unreachable!()
        };
        let at = game.on_wall();
        assert!((at.v - top(lamp.y)).abs() < 0.01, "{at:?} under {lamp:?}");
        assert!((at.u - 5.0).abs() < 0.004 && game.figure().grounded);
        (low, high) = (low.min(at.v), high.max(at.v));
    }
    assert!(high - low > 0.5, "{low} to {high}");
}

#[test]
fn whoever_jumps_from_moving_ground_keeps_its_speed_and_lands_where_they_stood() {
    let mut game = room(
        5.9,
        &format!(
            "{CRATE},{}",
            lamp([3.0, 1.6, 5.0], [7.0, 1.6, 5.0], SHUTTLE, true)
        ),
    );
    step_in(&mut game);
    wait(&mut game, 90);
    let spot = |game: &Game| {
        let wall = &game.walls()[0];
        ground::under(
            wall,
            &game.shadows()[0],
            game.lights(),
            game.pieces(),
            game.on_wall(),
            ground::SOLE,
        )
    };
    let before = spot(&game).unwrap();
    assert!(game.tick(press("jump")).contains(&Event::Jumped));
    let landed = (0..80).any(|_| game.tick(Input::default()).contains(&Event::Landed));
    assert!(landed);
    let now = before
        .at(&game.walls()[0], game.lights(), game.pieces())
        .unwrap();
    assert!((now.u - game.on_wall().u).abs() < 0.05, "{now:?}");
}

/// A slab that stands on end before the wall, and so throws a wall of shadow.
const ARCH: &str = r#"{"kind":"arch","at":[5,0,2],"turn":2}"#;

#[test]
fn a_shadow_that_comes_shoves_who_is_in_its_way() {
    let mut game = room(
        7.0,
        &format!(
            "{ARCH},{}",
            lamp([7.0, 1.2, 5.0], [2.0, 1.2, 5.0], SHUTTLE, true)
        ),
    );
    step_in(&mut game);
    let from = game.on_wall().u;
    for _ in 0..240 {
        let events = game.tick(Input::default());
        assert!(events.is_empty(), "{events:?}");
        stands_well(&game);
        assert!(game.on_wall().v < 0.05 && game.figure().grounded);
    }
    assert!(game.on_wall().u - from > 0.5, "{:?}", game.on_wall());
}

#[test]
fn whoever_is_squeezed_is_put_back_where_they_stepped_in() {
    // The arch's shadow drives the figure against the end of the wall.
    let mut game = room(
        10.8,
        &format!(
            r#"{{"kind":"arch","at":[9,0,2],"turn":2}},{}"#,
            lamp([9.0, 1.2, 5.0], [5.0, 1.2, 5.0], SHUTTLE, true)
        ),
    );
    let stood = game.figure().at;
    step_in(&mut game);
    let events = wait(&mut game, 300);
    assert_eq!(events, [Event::Squeezed]);
    assert_eq!(game.mode(), Mode::Room);
    assert!((game.figure().at - stood).length() < 0.05);
}

#[test]
fn a_motion_is_started_in_the_room_runs_once_and_runs_back() {
    let mut game = room(
        9.5,
        &format!(
            "{CRATE},{}",
            lamp([7.0, 1.6, 5.0], [3.0, 1.6, 5.0], ONCE, false)
        ),
    );
    wait(&mut game, 200);
    assert_eq!(game.things()[1].motion.unwrap().clock, 0);
    // To the clockwork at (9, 5), and there start it.
    while game.figure().at.z < 4.4 {
        game.tick(Input {
            z: 100,
            ..Input::default()
        });
    }
    assert_eq!(game.focus(), Some(1));
    assert_eq!(game.tick(press("hold")), [Event::Started(1)]);
    let started = game.things().to_vec();
    assert!(!game.is_moving());
    assert_eq!(wait(&mut game, 121), []);
    assert!(game.is_moving());
    let refused = Event::Refused(shade_sim::Refusal::Running);
    assert_eq!(game.tick(press("hold")), [refused]);
    assert_eq!(wait(&mut game, 400), [Event::Arrived(1)]);
    let end = game.things()[1].motion.unwrap();
    assert!((end.place(0.0).x - 3.0).abs() < 1e-9 && !end.running);
    // Again: it goes back, and to take that back puts it to the far end again.
    assert_eq!(game.tick(press("hold")), [Event::Started(1)]);
    wait(&mut game, 300);
    assert!(game.is_moving());
    game.tick(press("rewind"));
    assert_eq!(game.things()[1].motion.unwrap(), end);
    // And once more puts it before its first run, on its clock's first tick.
    game.tick(Input::default());
    game.tick(press("rewind"));
    assert_eq!(game.things()[1].motion.unwrap().clock, 0);
    assert_ne!(game.things(), started);
    assert_eq!(game.rewinds(), 0);
}

#[test]
fn taking_back_puts_every_moving_lamp_where_it_was_and_starting_over_where_it_began() {
    let mut game = room(
        5.9,
        &format!(
            "{CRATE},{}",
            lamp([3.0, 1.6, 5.0], [7.0, 1.6, 5.0], SHUTTLE, true)
        ),
    );
    wait(&mut game, 100);
    let then = game.things().to_vec();
    step_in(&mut game);
    wait(&mut game, 77);
    game.tick(press("rewind"));
    // The tick of the press had already passed for the lamp when the player stepped in.
    let clock = |things: &[shade_sim::room::Thing]| things[1].motion.unwrap().clock;
    assert_eq!(clock(game.things()), clock(&then) + 1);
    assert_eq!(game.mode(), Mode::Room);
    wait(&mut game, 50);
    assert_eq!(clock(game.things()), clock(&then) + 51);
    game.tick(press("restart"));
    assert_eq!(clock(game.things()), 0);
    assert_eq!(game.things(), game.room().things);
}

#[test]
fn what_is_shown_between_two_ticks_lies_between_their_shadows() {
    let mut game = room(
        5.9,
        &format!(
            "{CRATE},{}",
            lamp([3.0, 1.6, 5.0], [7.0, 1.6, 5.0], SHUTTLE, true)
        ),
    );
    wait(&mut game, 150);
    let top = |shadows: &shade_sim::shadow::Shadows| -> P2 {
        let crates = shadows.casts[0].shadows.iter().filter(|(i, _)| *i == 1);
        crates.max_by_key(|(i, _)| *i).unwrap().1.bounds().0
    };
    let before = top(&game.shadows()[0]);
    game.tick(Input::default());
    let after = top(&game.shadows()[0]);
    assert!((top(&game.shadows_before(1.0)[0]) - before).u.abs() < 1e-12);
    assert_eq!(game.shadows_before(0.0), game.shadows());
    let half = top(&game.shadows_before(0.5)[0]);
    assert!((half.u - f64::midpoint(before.u, after.u)).abs() < 1e-4);
}

/// Whatever moves and whatever the player does: never inside a shadow, never lost, and the same
/// again when played again.
fn nobody_gets_inside_a_shadow_of(lamp: &str) {
    let things = r#"{"kind":"steps","at":[4,0,2]},{"kind":"hand","at":[7.5,0,1.8],"turn":2},
        {"kind":"arch","at":[9.5,0,2],"turn":1},{"kind":"lamp.low","at":[1.5,0,5]}"#;
    let mut squeezed = 0;
    for still in [false, true] {
        let still = if still {
            things
        } else {
            things.rsplit_once(",{").unwrap().0
        };
        let lamp = format!(r#"{{"kind":"lamp.trolley","at":[11,0,6],"motion":{lamp}}}"#);
        let play = |seed: u64, squeezed: &mut u32| {
            let mut game = room(2.4, &format!("{still},{lamp}"));
            let mut dice = seed;
            for i in 0..2400_u32 {
                if i % 23 == 0 {
                    dice = dice
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1_442_695_040_888_963_407);
                }
                let bits = dice >> 40;
                let events = game.tick(Input {
                    x: [-100, 0, 100, 60][(bits % 4) as usize],
                    jump: bits & 16 != 0,
                    cross: game.mode() == Mode::Room && i % 2 == 0,
                    ..Input::default()
                });
                *squeezed += u32::from(events.contains(&Event::Squeezed));
                if let Mode::Wall(wall) = game.mode() {
                    let at = game.on_wall();
                    let (low, high) = (
                        p2(at.u, at.v + SHADOW.0),
                        p2(at.u, at.v + SHADOW.1 - SHADOW.0),
                    );
                    let depths = game.shadows()[wall]
                        .solids()
                        .filter_map(|s| s.eject(low, high, SHADOW.0));
                    let depth = depths
                        .map(|by| (by.u * by.u + by.v * by.v).sqrt())
                        .fold(0.0, f64::max);
                    assert!(depth < 0.006, "{depth} deep at {at:?}, tick {i}, {lamp}");
                    assert!(at.v > -0.01 && at.u > 0.19 && at.u < 11.81, "{at:?}");
                }
            }
            game.state_hash()
        };
        for seed in 1..7 {
            assert_eq!(play(seed, &mut squeezed), play(seed, &mut 0));
        }
    }
    assert!(squeezed < 72, "{squeezed} times squeezed in 8 minutes");
}

macro_rules! lamps {
    ($($name:ident: $lamp:literal,)*) => {
        $(#[test]
        fn $name() {
            nobody_gets_inside_a_shadow_of($lamp);
        })*
    };
}

lamps! {
    beside_a_lamp_on_a_rail: r#"{"path":{"line":{"from":[3,2.4,5],"to":[9,0.6,3.4]}},"gait":{"shuttle":{"travel":240,"rest":30}},"running":true}"#,
    beside_a_pendulum_along_the_wall: r#"{"path":{"swing":{"pivot":[6,5,5],"length":3.2,"reach":0.7,"along":[1,0,0]}},"gait":{"round":{"period":360}},"running":true}"#,
    beside_a_pendulum_towards_the_wall: r#"{"path":{"swing":{"pivot":[6,5,4.4],"length":3.6,"reach":0.5,"along":[0,0,1]}},"gait":{"round":{"period":300}},"running":true}"#,
    beside_a_turning_lantern: r#"{"path":{"turn":{"at":[6,1.4,5],"open":[1,1.4]}},"gait":{"round":{"period":600}},"running":true}"#,
}
