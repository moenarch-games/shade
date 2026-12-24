//! What a tick costs, still and while a lamp moves: `cargo run --release -p shade-sim --example cost`.
use shade_sim::{Game, Input, Mode, Room};
use std::time::Instant;

fn main() {
    let room = |running: bool| {
        Room::from_json(&format!(
            r#"{{"size":[12,5.5,7],"plaster":["back","right"],"bottom":0,
            "solids":[{{"look":"floor","from":[0,-3,0],"to":[12,0,7]}},{{"look":"ledge","from":[9.6,2.4,0],"to":[12,2.6,1.2]}}],
            "things":[{{"kind":"steps","at":[5,0,2]}},{{"kind":"hand","at":[7.5,0,2]}},{{"kind":"arch","at":[2.5,0,2]}},
              {{"kind":"amphora","at":[8.8,0,3]}},{{"kind":"lamp.stand","at":[1,0,6]}},
              {{"kind":"lamp.trolley","at":[9,0,5],"motion":{{"path":{{"line":{{"from":[3,1.6,5],"to":[8,1.6,5]}}}},
              "gait":{{"shuttle":{{"travel":300,"rest":60}}}},"running":{running}}}}}],
            "start":[5.9,0,0.7],"goal":[[11,2.4,0],[12,3,1]],"door":"right","ideas":[]}}"#
        ))
        .unwrap()
    };
    for running in [false, true] {
        for inside in [false, true] {
            let mut game = Game::new(room(running));
            if inside {
                game.tick(Input {
                    cross: true,
                    ..Input::default()
                });
                for _ in 0..60 {
                    game.tick(Input::default());
                }
                assert!(matches!(game.mode(), Mode::Wall(_)));
            }
            let mut worst = 0.0_f64;
            let start = Instant::now();
            for i in 0..3000 {
                let tick = Instant::now();
                game.tick(Input {
                    x: if i % 80 < 40 { 60 } else { -60 },
                    ..Input::default()
                });
                worst = worst.max(tick.elapsed().as_secs_f64() * 1e6);
            }
            let mean = start.elapsed().as_secs_f64() * 1e6 / 3000.0;
            let solids = game.shadows()[0].solids().count();
            println!(
                "lamp moving: {running}, in the wall: {inside}: {mean:.0} us a tick, at most {worst:.0}; {solids} polygons; {:?}",
                game.mode()
            );
        }
    }
}
