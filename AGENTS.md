# Shade

A platformer between a 3D room and the shadows on its walls, for desktop and browser. The README has
the pitch and the commands.

## Boundaries

- `shade-sim` owns the game and draws nothing: things and what they are like (`props`, sizes in `props.json`), rooms as data (`room`), the shadows on a wall as polygons (`shadow`, `convex`), and the rules in the room, in the wall and between them (`game`).
- The shadow polygons are the only truth about shadows. The game stands on them and whatever shows a playable wall draws them; never take a playable shadow from a shadow map or a picture.
- A light that would reach a point and is blocked makes it solid; a point no light would reach is solid too. `Shadows::is_solid` is that rule, `tests/projection.rs` checks it against cases worked out by hand.
- `forge` makes rooms from a seed and a level: it draws candidates and tests them. `plan` says what a shadow can reach on a wall without playing, `bot` carries a solution out in the real game. Only what the bot has solved is handed out. A room is plain data, so a person can write one as well.
- The simulation is deterministic: 60 ticks a second, no clock, no ambient randomness, `libm` for transcendental functions (`crates/shade-sim/clippy.toml` refuses the standard library's). `scripts/cross-build-hashes.sh` checks that native and `wasm32` forge and play alike.
- `props.json` is written by `scripts/gen-props.py`. What collides, what casts a shadow and what is drawn must have one source.
- Reusable physics, rendering, audio, input and settings belong in their own repositories, pinned by commit in `Cargo.toml`. Report what they lack there; keep a workaround here small and name its issue.
- `docs/decisions/atlas.md` separates the owner's decisions from open questions. Do not record your own choice as decided.

## Checks

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --workspace --locked`
- `scripts/cross-build-hashes.sh` after a change to the simulation
- `cargo run --release -p shade-sim --example forge -- rooms LEVEL FROM TO` after a change to rules, props or the forge: what was thrown away and why, how long solutions are, how long forging takes, and whether every solution replays. `show LEVEL SEED` prints one room and its solution.
