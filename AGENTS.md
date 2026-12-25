# Shade

A platformer between a 3D room and the shadows on its walls, for desktop and browser. The README has
the pitch and the commands.

## Boundaries

- `shade-sim` owns the game and draws nothing: things and what they are like (`props`, sizes in `props.json`), rooms as data (`room`), the shadows on a wall as polygons (`shadow`, `convex`), and the rules in the room, in the wall and between them (`game`).
- The shadow polygons are the only truth about shadows. The game stands on them and whatever shows a playable wall draws them; never take a playable shadow from a shadow map or a picture.
- A light that would reach a point and is blocked makes it solid; a point no light would reach is solid too. `Shadows::is_solid` is that rule, `tests/projection.rs` checks it against cases worked out by hand.
- `forge` makes rooms from a seed and a level: it draws candidates and tests them. `plan` says what a shadow can reach on a wall without playing, `bot` carries a solution out in the real game. Only what the bot has solved is handed out. A room is plain data, so a person can write one as well.
- The simulation is deterministic: 60 ticks a second, no clock, no ambient randomness, `libm` for transcendental functions (`crates/shade-sim/clippy.toml` refuses the standard library's). `scripts/cross-build-hashes.sh` checks that native and `wasm32` forge and play alike.
- `shade-client` shows a running game and holds no rules: `play` turns the player's keys into the simulation's input and draws between two ticks, `stage` lays a room out, `painter` paints the plaster walls from `Shadows` into textures, `gpu` draws with render-engine on WebGPU, Vulkan and so on or through the page's WebGL 2 mirror (`web/webgl.js`).
- `painter`'s test compares its texels with `Shadows::is_solid`: the line where a painted edge is half dark is the edge one stands on. The engine's own shadow maps fall on floors and brick, never on plaster.
- A plaster wall takes no player shadow, no bloom and no ambient occlusion: nothing may look like ground that is none.
- The models are the `shade-workshop` kit of [asset-tooling](https://github.com/moritzbrantner/asset-tooling), pinned in `assets/shade-workshop.pin.json` and fetched by `scripts/fetch-kit.sh`. `scripts/gen-props.py` writes `props.json` from the kit's descriptor, so what collides, what casts a shadow and what is drawn have one source. The client's `release` reads the kit; `kit` has stand-ins built in code that show until it has come, a test holds them to the same sizes.
- After a new pin run `scripts/gen-props.py`; if `props.json` changed, take `OPENINGS` in the client's `session.rs` from `forge openings 1 16`.
- Reusable physics, rendering, audio, input and settings belong in their own repositories, pinned by commit in `Cargo.toml`. Report what they lack there; keep a workaround here small and name its issue.
- `docs/decisions/atlas.md` separates the owner's decisions from open questions. Do not record your own choice as decided.

## Checks

Before a push, run here:

- `cargo fmt --all -- --check`
- `cargo clippy` and `cargo test --locked` for what changed: `-p shade-sim` or `-p shade-client`, and a test's name where one covers it
- `scripts/fetch-kit.sh && python3 -I scripts/gen-props.py --check` after moving the kit's pin

CI (`Validate`) runs these on every pull request. Run one here only to reproduce a failure, with `heavy` in front:

- `rust`: `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --workspace --all-features --locked`, and `scripts/cross-build-hashes.sh`, the same rooms and solutions on native and wasm32
- `wasm`: `cargo check --workspace --lib --target wasm32-unknown-unknown --locked`
- `rooms`: `--example forge -- rooms` as below, thirty rooms of every level
- `browser`: `scripts/build-web.sh`, then `node scripts/check-web.mjs OUT` (needs Playwright): the first room, solved in headless Chromium on the WebGL 2 lane. Its pictures are the run's artifact `web-check`: `gh run download RUN -n web-check`. Look at them after a change to the page

Tools for looking at a result, started with `heavy` here:

- `cargo run --release -p shade-sim --example forge -- rooms LEVEL FROM TO` after a change to rules, props or the forge: what was thrown away and why, how long solutions are, how long forging takes, and whether every solution replays. `show LEVEL SEED` prints one room and its solution.
- `gh workflow run survey.yml` forges three hundred rooms of every level on GitHub, for numbers that mean something.
- `cargo run --release -p shade-client -- --room 3 --way --frames 400 --every 50 --screenshot shot.png` plays the forge's solution offscreen and writes pictures; without a GPU set `WGPU_FORCE_FALLBACK_ADAPTER=1`. Look at them after a change to the client.
