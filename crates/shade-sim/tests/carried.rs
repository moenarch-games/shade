//! The rules for casts that move, in a room small enough to work out: a cart, a turning table or a
//! platform before the back wall, and a lamp 5 m before it that stands still or moves in step.

use shade_sim::game::{CROSSING, SHADOW};
use shade_sim::math::{P2, P3, p2};
use shade_sim::{Event, Game, Input, Mode, Refusal, Room, scene};

fn room(start: [f64; 3], things: &[&str]) -> Game {
    let text = format!(
        r#"{{"size":[12,5,7],"plaster":["back"],"bottom":0,
            "solids":[{{"look":"floor","from":[0,-3,0],"to":[12,0,7]}}],
            "things":[{}],
            "start":{start:?},"goal":[[11,2,0],[12,3,1]],"door":"right","ideas":[]}}"#,
        things.join(",")
    );
    Game::new(Room::from_json(&text).unwrap())
}

/// A lamp that stands 5 m before the wall, 1.6 m high.
const LAMP: &str = r#"{"kind":"lamp.stand","at":[5,0,5]}"#;
const SHUTTLE: &str = r#"{"shuttle":{"travel":300,"rest":60}}"#;
const ONCE: &str = r#"{"once":{"lead":60,"travel":300}}"#;

/// Something that carries, its clockwork far off, with thing 0 on it if that says so.
fn carrier(kind: &str, path: &str, gait: &str, running: bool) -> String {
    format!(
        r#"{{"kind":"carrier.{kind}","at":[9,0,5],"motion":{{"path":{path},"gait":{gait},"running":{running}}}}}"#
    )
}

fn track(from: [f64; 3], to: [f64; 3]) -> String {
    format!(r#"{{"line":{{"from":{from:?},"to":{to:?}}}}}"#)
}

fn on_deck(kind: &str, top: f64) -> String {
    format!(r#"{{"kind":"{kind}","at":[0,{top},0],"on":1}}"#)
}

fn press(name: &str) -> Input {
    Input {
        cross: name == "cross",
        hold: name == "hold",
        rewind: name == "rewind",
        ..Input::default()
    }
}

fn wait(game: &mut Game, ticks: u32) -> Vec<Event> {
    let events = (0..ticks).flat_map(|_| game.tick(Input::default()));
    events.collect()
}

fn go(game: &mut Game, x: i8, z: i8, ticks: u32) -> Vec<Event> {
    let way = Input {
        x,
        z,
        ..Input::default()
    };
    (0..ticks).flat_map(|_| game.tick(way)).collect()
}

fn step_in(game: &mut Game) {
    assert_eq!(game.tick(press("cross")), [Event::SteppedIn]);
    wait(game, u32::from(CROSSING) + 2);
    assert_eq!(game.mode(), Mode::Wall(0));
}

fn deck(game: &Game) -> P3 {
    scene::footing(game.things(), 1, 0.0).at
}

/// The gap between the figure and the nearest solid: nothing reaches into it, and what it stands on
/// is right under its sole.
fn stands_well(game: &Game) {
    let (at, shadows) = (game.on_wall(), &game.shadows()[0]);
    let (radius, height) = SHADOW;
    let (low, high) = (p2(at.u, at.v + radius), p2(at.u, at.v + height - radius));
    let gaps = shadows.solids().map(|solid| solid.distance(low, high));
    let off = gaps.fold(at.v + radius, f64::min) - radius;
    assert!((-0.003..0.01).contains(&off), "{off} at {at:?}");
}

#[test]
fn the_shadow_of_a_cast_on_a_cart_carries_farther_than_the_cart_goes() {
    let cart = carrier(
        "cart",
        &track([4.0, 0.0, 2.0], [6.5, 0.0, 2.0]),
        SHUTTLE,
        true,
    );
    let mut game = room([4.1, 1.15, 0.7], &[&on_deck("crate", 0.24), &cart, LAMP]);
    step_in(&mut game);
    // The lamp is above the crate: its upper edge at the back bears, 3.5 m from the lamp.
    let times = 5.0 / 3.5;
    let (from, start) = (game.on_wall(), deck(&game));
    let mut farthest: f64 = 0.0;
    for _ in 0..720 {
        assert!(game.tick(Input::default()).is_empty());
        stands_well(&game);
        let at = game.on_wall();
        let should = from.u + (deck(&game).x - start.x) * times;
        assert!((at.u - should).abs() < 0.004, "{at:?}, not {should}");
        assert!((at.v - from.v).abs() < 0.004 && game.figure().grounded);
        farthest = farthest.max(at.u - from.u);
    }
    assert!(farthest > 3.3, "{farthest}");
}

#[test]
fn a_shadow_stands_still_when_lamp_and_cart_go_against_each_other() {
    // The lamp goes 3.5 against the 5 of its distance: 2.5 times as far as the crate's back edge.
    let cart = carrier(
        "cart",
        &track([5.0, 0.0, 2.0], [6.0, 0.0, 2.0]),
        SHUTTLE,
        true,
    );
    let lamp = format!(
        r#"{{"kind":"lamp.trolley","at":[2,0,5],"motion":{{"path":{},"gait":{SHUTTLE},"running":true}}}}"#,
        track([5.0, 1.6, 5.0], [8.333_333_333_333, 1.6, 5.0])
    );
    let mut game = room([5.0, 1.15, 0.7], &[&on_deck("crate", 0.24), &cart, &lamp]);
    step_in(&mut game);
    let from = game.on_wall();
    for _ in 0..720 {
        game.tick(Input::default());
        stands_well(&game);
        assert!(
            (game.on_wall().u - from.u).abs() < 0.01,
            "{:?}",
            game.on_wall()
        );
    }
}

#[test]
fn a_shadow_changes_under_who_stands_on_it_while_the_cast_turns() {
    let quarter = r#"{"wheel":{"at":[5,0,2],"from":0,"by":1.5707963267948966}}"#;
    let table = carrier("table", quarter, SHUTTLE, true);
    let mut game = room([5.1, 1.1, 0.7], &[&on_deck("frieze", 0.24), &table, LAMP]);
    let wide = |game: &Game| {
        let cast = game.shadows()[0].casts[0].shadows.iter();
        // Not the table's own.
        let high = cast
            .map(|(_, shadow)| shadow.bounds())
            .filter(|b| b.1.v > 0.7);
        high.fold((f64::MAX, f64::MIN), |all, (low, high)| {
            (all.0.min(low.u), all.1.max(high.u))
        })
    };
    let (a, b) = wide(&game);
    assert!(b - a > 3.0, "broadside: {a} to {b}");
    step_in(&mut game);
    let mut narrow = f64::MAX;
    for _ in 0..720 {
        let events = game.tick(Input::default());
        assert!(!events.contains(&Event::Squeezed), "{events:?}");
        let (a, b) = wide(&game);
        narrow = narrow.min(b - a);
        if matches!(game.mode(), Mode::Wall(_)) && game.figure().grounded {
            stands_well(&game);
        }
    }
    assert!(narrow < 0.7, "end on: {narrow}");
}

#[test]
fn what_moves_waits_for_who_stands_in_its_way_and_then_goes_on() {
    let cart = carrier(
        "cart",
        &track([3.0, 0.0, 3.0], [8.0, 0.0, 3.0]),
        SHUTTLE,
        true,
    );
    let mut game = room([5.5, 0.0, 3.0], &[&on_deck("crate", 0.24), &cart, LAMP]);
    let events = wait(&mut game, 400);
    assert!(events.contains(&Event::Blocked(1)), "{events:?}");
    let blocked = events.iter().filter(|e| **e == Event::Blocked(1)).count();
    assert_eq!(blocked, 1, "it says so once");
    let (at, me) = (deck(&game), game.figure().at);
    assert!(
        (me - P3 {
            x: 5.5,
            y: me.y,
            z: 3.0
        })
        .length()
            < 1e-6,
        "{me:?}"
    );
    assert!((at.x + 0.75 + 0.26 - 5.5).abs() < 0.05, "{at:?}");
    assert!(game.holdups() > 100 && !game.is_moving());
    // Between two ticks it stands still too.
    assert_eq!(scene::footing(game.things(), 1, -0.5).at, at);
    go(&mut game, 0, 100, 40);
    wait(&mut game, 60);
    assert!(deck(&game).x > at.x + 0.3);
}

#[test]
fn a_cart_takes_along_who_steps_onto_it_and_stops_before_it_runs_them_into_something() {
    let cart = carrier(
        "cart",
        &track([3.0, 0.0, 3.0], [8.0, 0.0, 3.0]),
        ONCE,
        false,
    );
    let ledge = r#"{"kind":"arch","at":[7.4,0,3],"turn":2}"#;
    let mut game = room([3.0, 0.0, 4.2], &[LAMP, &cart, ledge]);
    // The deck is no higher than a step.
    go(&mut game, 0, -100, 25);
    wait(&mut game, 10);
    assert_eq!(game.footing(), Some(1), "{:?}", game.figure().at);
    assert!((game.figure().at.y - 0.24).abs() < 0.03);
    let off = game.figure().at.x - deck(&game).x;
    let mut things = game.things().to_vec();
    things[1].motion.as_mut().unwrap().start();
    game.rearrange(things);
    wait(&mut game, 200);
    assert!(deck(&game).x > 4.0);
    assert!((game.figure().at.x - deck(&game).x - off).abs() < 0.01);
    // A jump keeps the way of what it left.
    let jump = Input {
        jump: true,
        ..Input::default()
    };
    game.tick(jump);
    wait(&mut game, 45);
    assert_eq!(game.footing(), Some(1));
    assert!((game.figure().at.x - deck(&game).x - off).abs() < 0.12);
    // The arch stands across the track: its legs beside the cart, or in its way.
    let events = wait(&mut game, 400);
    assert!(events.contains(&Event::Blocked(1)) || events.contains(&Event::Arrived(1)));
}

#[test]
fn a_cast_pushed_against_a_cart_goes_up_and_along_and_comes_down_again() {
    let cart = carrier(
        "cart",
        &track([5.0, 0.0, 2.0], [8.0, 0.0, 2.0]),
        ONCE,
        false,
    );
    let mut game = room(
        [5.0, 0.0, 4.7],
        &[r#"{"kind":"crate","at":[5,0,3.6]}"#, &cart, LAMP],
    );
    let was = game.things().to_vec();
    assert_eq!(game.tick(press("hold")), [Event::TookHold(0)]);
    let events = go(&mut game, 0, -100, 90);
    assert!(events.contains(&Event::Shifted(0)), "{events:?}");
    assert_eq!((game.held(), game.things()[0].on), (None, Some(1)));
    wait(&mut game, 60);
    let pose = scene::pose(game.things(), 0, 0.0);
    assert!(
        (pose.at
            - P3 {
                x: 5.0,
                y: 0.24,
                z: 2.0
            })
        .length()
            < 1e-9
    );
    // It is there for the physics as well: one stands before it.
    go(&mut game, 0, -100, 60);
    assert!(game.figure().at.z > 2.7, "{:?}", game.figure().at);
    let mut going = game.clone();
    let mut things = going.things().to_vec();
    things[1].motion.as_mut().unwrap().start();
    going.rearrange(things);
    // While it goes it cannot be had.
    wait(&mut going, 70);
    assert_eq!(
        going.tick(press("hold")),
        [Event::Refused(Refusal::Running)]
    );
    wait(&mut going, 400);
    assert!((scene::pose(going.things(), 0, 0.0).at.x - 8.0).abs() < 1e-9);
    // At rest it comes down on the far side, and all can be taken back.
    let events = game.tick(press("hold"));
    assert_eq!(events, [Event::Shifted(0)]);
    wait(&mut game, 60);
    let crate_ = &game.things()[0];
    assert!(
        crate_.on.is_none() && crate_.at.y.abs() < 0.01,
        "{crate_:?}"
    );
    game.tick(press("rewind"));
    wait(&mut game, 1);
    game.tick(press("rewind"));
    assert_eq!(game.things(), was);
}

#[test]
fn what_is_set_down_on_a_moving_cast_goes_with_it() {
    let table = r#"{"wheel":{"at":[5,0,3],"from":0,"by":6.283185307179586}}"#;
    let table = carrier("table", table, r#"{"round":{"period":1200}}"#, true);
    let mut game = room(
        [6.6, 0.0, 3.0],
        &[
            r#"{"kind":"crate","at":[0,0.24,0],"on":1}"#,
            &table,
            LAMP,
            r#"{"kind":"amphora","at":[6.9,0,3]}"#,
        ],
    );
    go(&mut game, 100, 0, 2);
    assert_eq!(game.tick(press("hold")), [Event::TookHold(3)]);
    go(&mut game, -100, 0, 40);
    let events = game.tick(press("hold"));
    if events == [Event::LetGo(3)] {
        let on = game.things()[3].on.expect("on the table or the crate");
        let local =
            scene::footing(game.things(), on, 0.0).local(scene::pose(game.things(), 3, 0.0).at);
        // Out of the way of the crate's corners.
        go(&mut game, 100, 0, 30);
        let was = scene::pose(game.things(), 3, 0.0).at;
        wait(&mut game, 200);
        let now = scene::pose(game.things(), 3, 0.0).at;
        assert!((now - was).length() > 0.1);
        let again = scene::footing(game.things(), on, 0.0).local(now);
        assert!((again - local).length() < 1e-9);
    } else {
        panic!("{events:?} at {:?}", game.figure().at);
    }
}

#[test]
fn one_steps_out_of_the_wall_onto_a_moving_cart_and_goes_on_with_it() {
    let cart = carrier(
        "cart",
        &track([4.0, 0.0, 0.8], [8.0, 0.0, 0.8]),
        SHUTTLE,
        true,
    );
    let mut game = room([2.4, 0.0, 0.6], &[&on_deck("crate", 0.24), &cart, LAMP]);
    step_in(&mut game);
    // Up onto the crate's shadow with one jump.
    let mut steps = 0;
    loop {
        let shadow = game.on_wall();
        let to = 5.0 + (deck(&game).x - 5.0) * 1.1;
        if game.figure().grounded && shadow.v > 1.0 && (shadow.u - to).abs() < 0.2 {
            break;
        }
        game.tick(Input {
            x: if shadow.u < to { 100 } else { -100 },
            jump: steps % 20 < 10,
            ..Input::default()
        });
        steps += 1;
        assert!(steps < 600, "{shadow:?}");
    }
    wait(&mut game, 1);
    let events = game.tick(press("cross"));
    assert_eq!(events, [Event::SteppedOut]);
    wait(&mut game, u32::from(CROSSING) + 5);
    assert_eq!((game.mode(), game.footing()), (Mode::Room, Some(0)));
    let off = game.figure().at.x - deck(&game).x;
    assert!((game.figure().at.y - 1.24).abs() < 0.03);
    wait(&mut game, 120);
    assert!((game.figure().at.x - deck(&game).x - off).abs() < 0.01);
}

#[test]
fn the_pictures_between_two_ticks_are_the_same_projection() {
    let cart = carrier(
        "cart",
        &track([4.0, 0.0, 2.0], [6.5, 0.0, 2.0]),
        SHUTTLE,
        true,
    );
    let mut game = room([4.1, 1.15, 0.7], &[&on_deck("steps", 0.24), &cart, LAMP]);
    wait(&mut game, 120);
    let before = game.shadows().to_vec();
    game.tick(Input::default());
    let near = |a: &shade_sim::shadow::Shadows, b: &shade_sim::shadow::Shadows| {
        let corners = |s: &shade_sim::shadow::Shadows| -> Vec<P2> {
            s.solids().flat_map(|c| c.corners().to_vec()).collect()
        };
        let (a, b) = (corners(a), corners(b));
        a.len() == b.len()
            && a.iter()
                .zip(&b)
                .all(|(a, b)| (a.u - b.u).abs() < 1e-9 && (a.v - b.v).abs() < 1e-9)
    };
    assert!(near(&game.shadows_before(1.0)[0], &before[0]));
    assert!(near(&game.shadows_before(0.0)[0], &game.shadows()[0]));
    // Cast anew from nothing they are what they became step by step.
    let anew = scene::shadows(game.room(), game.walls(), game.things());
    assert!(near(&anew[0], &game.shadows()[0]));
}

#[test]
fn only_what_stands_on_it_with_all_its_feet_goes_up() {
    let cart = carrier(
        "cart",
        &track([5.0, 0.0, 2.0], [8.0, 0.0, 2.0]),
        ONCE,
        false,
    );
    for (kind, goes) in [("arch", false), ("steps", true), ("frieze", true)] {
        let cast = format!(r#"{{"kind":"{kind}","at":[5,0,3.4]}}"#);
        let mut game = room([5.0, 0.0, 4.3], &[&cast, &cart, LAMP]);
        go(&mut game, 0, -100, 30);
        assert_eq!(game.tick(press("hold")), [Event::TookHold(0)], "{kind}");
        go(&mut game, 0, -100, 90);
        assert_eq!(game.things()[0].on.is_some(), goes, "{kind}");
    }
}
