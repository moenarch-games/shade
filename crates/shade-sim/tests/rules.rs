//! The rules at the seam between the room and the wall, in a room small enough to work out: a lamp
//! at (5, 1.6, 5) and a crate from 1.5 m to 2.5 m before the back wall, whose shadow is
//! 0.743 m high.

use shade_sim::game::{CROSSING, Refusal};
use shade_sim::math::p3;
use shade_sim::room::Thing;
use shade_sim::{Event, Game, Input, Mode, Room};

const CRATE_TOP: f64 = 1.6 - 0.6 * 5.0 / 3.5;

fn room(start: [f64; 3], things: &str) -> Room {
    let text = format!(
        r#"{{"size":[10,5,7],"plaster":["back"],"bottom":0,
            "solids":[{{"look":"floor","from":[0,-3,0],"to":[10,0,7]}},
                      {{"look":"ledge","from":[8,2.0,0],"to":[10,2.2,1.1]}}],
            "things":[{things}],
            "start":{start:?},"goal":[[9.1,2.1,0],[10,2.7,1.1]],"door":"right","ideas":[]}}"#
    );
    Room::from_json(&text).unwrap()
}

const CRATE: &str = r#"{"kind":"crate","at":[5,0,2]}"#;
const LAMP: &str = r#"{"kind":"lamp.stand","at":[5,0,5]}"#;

fn lit(start: [f64; 3]) -> Game {
    Game::new(room(start, &format!("{CRATE},{LAMP}")))
}

fn press(game: &mut Game, input: Input) -> Vec<Event> {
    let events = game.tick(input);
    game.tick(Input::default());
    events
}

const CROSS: Input = Input {
    x: 0,
    z: 0,
    jump: false,
    cross: true,
    hold: false,
    turn: false,
    rewind: false,
    restart: false,
};

fn wait(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        game.tick(Input::default());
    }
}

/// Into the wall, until the player can move there.
fn step_in(game: &mut Game) {
    assert_eq!(press(game, CROSS), [Event::SteppedIn]);
    wait(game, u32::from(CROSSING) + 30);
    assert_eq!(game.mode(), Mode::Wall(0));
}

fn refusal(game: &mut Game) -> Refusal {
    match press(game, CROSS)[..] {
        [Event::Refused(why)] => why,
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn one_steps_in_where_one_stands_and_out_in_front_of_it() {
    let mut game = lit([2.0, 0.0, 0.7]);
    step_in(&mut game);
    let at = game.on_wall();
    assert!((at.u - 2.0).abs() < 1e-3 && at.v.abs() < 0.03, "{at:?}");
    assert_eq!(press(&mut game, CROSS), [Event::SteppedOut]);
    wait(&mut game, u32::from(CROSSING) + 5);
    assert_eq!(game.mode(), Mode::Room);
    let out = game.figure().at;
    assert!((out - p3(2.0, 0.0, 0.42)).length() < 0.05, "{out:?}");
}

#[test]
fn before_a_shadow_one_steps_in_on_top_of_it() {
    // The shadow reaches from 4 m to 6 m; its middle is too far to go aside.
    let mut game = lit([5.0, 0.0, 0.7]);
    step_in(&mut game);
    let at = game.on_wall();
    assert!((at.u - 5.0).abs() < 1e-3, "{at:?}");
    assert!((at.v - CRATE_TOP).abs() < 0.03, "{at:?}, not {CRATE_TOP}");
    // It stands on it, and walks off its end down to the floor.
    assert!(game.figure().grounded);
    for _ in 0..90 {
        game.tick(Input {
            x: -100,
            ..Input::default()
        });
    }
    wait(&mut game, 20);
    let at = game.on_wall();
    assert!(at.u < 4.0 && at.v.abs() < 0.03, "{at:?}");
}

#[test]
fn one_cannot_step_in_far_off_or_without_light_or_from_the_air() {
    assert_eq!(refusal(&mut lit([2.0, 0.0, 1.4])), Refusal::NoWall);
    let mut dark = Game::new(room([2.0, 0.0, 0.7], CRATE));
    assert_eq!(refusal(&mut dark), Refusal::NoLight);
    let mut game = lit([2.0, 0.0, 0.7]);
    press(
        &mut game,
        Input {
            jump: true,
            ..Input::default()
        },
    );
    wait(&mut game, 5);
    assert_eq!(refusal(&mut game), Refusal::MidAir);
}

#[test]
fn a_thing_before_the_wall_keeps_one_from_stepping_out_there() {
    // Low lamps cast nothing, but they stand in the way; one alone could be stepped out beside.
    let low = r#"{"kind":"lamp.low","at":[1.7,0,0.5]},{"kind":"lamp.low","at":[2.2,0,0.5]}"#;
    let mut game = Game::new(room([3.4, 0.0, 0.7], &format!("{LAMP},{low}")));
    step_in(&mut game);
    while game.on_wall().u > 2.0 {
        game.tick(Input {
            x: -100,
            ..Input::default()
        });
    }
    wait(&mut game, 20);
    assert_eq!(refusal(&mut game), Refusal::NoRoom);
    assert_eq!(game.mode(), Mode::Wall(0));
}

/// Nothing moves by itself yet, but the rule is there for lamps that will.
#[test]
fn a_shadow_player_goes_with_the_nearest_ground_or_is_thrown_out() {
    let mut game = lit([5.0, 0.0, 0.7]);
    step_in(&mut game);
    let entered = game.figure().at;
    let things = game.things().to_vec();
    let with_crate_at = |z: f64| -> Vec<Thing> {
        let mut things = things.clone();
        things[0].at.z = z;
        things
    };
    // Nearer to the lamp the shadow gets lower, farther from it higher: it is lifted.
    game.rearrange(with_crate_at(1.0));
    wait(&mut game, 30);
    let higher = 1.6 - 0.6 * 5.0 / 4.5;
    assert!(
        (game.on_wall().v - higher).abs() < 0.03,
        "{:?}",
        game.on_wall()
    );
    assert_eq!(game.mode(), Mode::Wall(0));
    // Without the crate it falls to the floor.
    game.rearrange(vec![things[1].clone()]);
    wait(&mut game, 60);
    assert!(game.on_wall().v.abs() < 0.03, "{:?}", game.on_wall());
    // Without the lamp there is no place on the wall.
    game.rearrange(Vec::new());
    assert_eq!(game.mode(), Mode::Room);
    wait(&mut game, 5);
    assert!((game.figure().at.x - entered.x).abs() < 0.01);
    assert!((game.figure().at.z - 0.7).abs() < 0.05);
}

#[test]
fn a_pushed_crate_and_a_step_into_the_wall_can_be_taken_back() {
    let mut game = lit([5.0, 0.0, 2.9]);
    let was = game.things().to_vec();
    let hold = Input {
        hold: true,
        ..Input::default()
    };
    assert_eq!(press(&mut game, hold), [Event::TookHold(0)]);
    for _ in 0..60 {
        game.tick(Input {
            z: 100,
            ..Input::default()
        });
    }
    assert_eq!(press(&mut game, hold), [Event::LetGo(0)]);
    let moved = game.things()[0].at;
    assert!(moved.z > 2.5, "pulled towards the lamp: {moved:?}");
    let rewind = Input {
        rewind: true,
        ..Input::default()
    };
    press(&mut game, rewind);
    assert_eq!(game.things(), was);
    assert_eq!(game.rewinds(), 0);
    // Restarting goes past several changes at once, also from within the wall.
    let mut game = lit([5.0, 0.0, 0.7]);
    let start = game.figure().at;
    step_in(&mut game);
    press(
        &mut game,
        Input {
            restart: true,
            ..Input::default()
        },
    );
    assert_eq!(game.mode(), Mode::Room);
    assert!((game.figure().at - start).length() < 0.02);
}

#[test]
fn the_shadow_player_is_as_nimble_as_the_planner_thinks() {
    // Up from the floor onto the shadow of the crate, and from the lit wall onto the ledge's.
    let mut game = lit([3.2, 0.0, 0.7]);
    step_in(&mut game);
    for tick in 0..70 {
        game.tick(Input {
            x: 100,
            jump: tick % 40 < 20,
            ..Input::default()
        });
        if game.on_wall().u > 4.6 {
            break;
        }
    }
    wait(&mut game, 30);
    assert!(
        (game.on_wall().v - CRATE_TOP).abs() < 0.03,
        "{:?}",
        game.on_wall()
    );
}
