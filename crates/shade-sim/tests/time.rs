//! The planner and the bot in a room small enough to see that there is a way: a lamp that goes to and
//! fro carries a crate's shadow over a gap nobody could jump.

use shade_sim::game::Input;
use shade_sim::reel::{Gait, passage, reachable};
use shade_sim::{Act, Bot, Game, Room, plan};
use std::sync::Arc;

fn gap(running: bool, gait: &str) -> Arc<Room> {
    let text = format!(
        r#"{{"size":[14,5,7],"plaster":["back"],"bottom":-2.4,
            "solids":[{{"look":"floor","from":[0,-3,0],"to":[5,0,7]}},{{"look":"floor","from":[11.3,-3,0],"to":[14,0,7]}}],
            "things":[{{"kind":"crate","at":[4.2,0,2]}},
              {{"kind":"lamp.trolley","at":[2,0,6],"motion":{{"path":{{"line":{{"from":[7,1.6,5],"to":[1,1.6,5]}}}},
              "gait":{gait},"running":{running}}}}}],
            "start":[2,0,3],"goal":[[13,-0.2,0],[14,0.4,2.4]],"door":"right","ideas":[]}}"#
    );
    Arc::new(Room::from_json(&text).unwrap())
}

const SHUTTLE: &str = r#"{"shuttle":{"travel":360,"rest":90}}"#;

#[test]
fn there_is_a_way_over_the_gap_once_the_lamp_moves() {
    let room = gap(true, SHUTTLE);
    let way = passage(&room, &room.things, room.start, 0, 1).expect("a way");
    assert!(way.legs.iter().any(|leg| leg.gait == Gait::Jump));
    let there = |things: &[_]| {
        let walls = room.walls();
        plan::has_goal(&room, &reachable(&room, &walls, things, room.start))
    };
    assert!(there(&room.things));
    // Held at the far end a perfect jumper would get over: the forge throws such rooms away as `Still`.
    for clock in [0, 90, 180, 270] {
        let mut things = room.things.clone();
        let motion = things[1].motion.as_mut().unwrap();
        (motion.clock, motion.running) = (clock, false);
        let still = plan::reachable(&room, &room.walls(), &things, room.start);
        assert!(!plan::has_goal(&room, &still), "held at {clock}");
        assert!(!there(&things), "held at {clock}");
    }
}

#[test]
fn the_bot_rides_over_early_late_and_after_starting_it() {
    let once = r#"{"once":{"lead":240,"travel":360}}"#;
    for (room, start) in [(gap(true, SHUTTLE), false), (gap(false, once), true)] {
        for late in [-9, 0, 12, 24] {
            let started = start.then_some(Act::Start { thing: 1 });
            let acts = [
                Act::Cross { from: 0, onto: 1 },
                Act::Walk {
                    to: plan::goal_foot(&room),
                },
            ];
            let mut bot = Bot::new(started.into_iter().chain(acts)).late(late);
            let mut game = Game::new(Arc::clone(&room));
            while let Some(input) = bot.input(&game).unwrap_or_else(|stuck| {
                panic!("{late} late, {stuck:?} at {:?}", game.on_wall());
            }) {
                game.tick(input);
            }
            game.tick(Input::default());
            assert!(game.solved(), "{late}");
        }
    }
}
