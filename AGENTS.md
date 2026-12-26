# Shade

A platformer between a 3D room and the shadows on its walls, for desktop and browser. The README has
the pitch and the commands.

## Boundaries

- `shade-sim` owns the game and draws nothing: things and what they are like (`props`, sizes in `props.json`), rooms as data (`room`), the shadows on a wall as polygons (`shadow`, `convex`), how lamps and things move (`motion`), where that puts what stands on them (`body`, `scene`), what a figure stands on and how it is carried (`ground`), and the rules in the room, in the wall and between them (`game`).
- The shadow polygons are the only truth about shadows. The game stands on them and whatever shows a playable wall draws them; never take a playable shadow from a shadow map or a picture.
- A light that would reach a point and is blocked makes it solid; a point no light would reach is solid too. `Shadows::is_solid` is that rule, `tests/projection.rs` checks it against cases worked out by hand.
- Where a moving lamp or thing is follows from its clock alone (`Motion::place`). A tick moves them all, casts the shadows anew and then moves the figure on them; the client shows a moment between two ticks by asking `Game::shadows_before` for the same projection then, and paints from it. Whatever moves must go that way: never let the picture work out a position of its own.
- A thing that carries (`carrier.*` in `props`) is a thing with a `deck` and a motion. What stands on it says so in `Thing.on` and keeps its place in the carrier's frame; ask `scene::pose` or `scene::placed` where something is, never `Thing.at`, which is only that for what stands on the floor. What cannot go on because something is in its way stops with its clock (`Motion.waits`) and pushes nobody. A shadow carries by the point of the piece that casts it, whether the lamp moves, the piece, or both.
- `forge` makes rooms from a seed and a level: it draws candidates and tests them. `plan` says what a shadow can reach on a wall without playing, `bot` carries a solution out in the real game. `reel` does the same for walls whose shadows move: it looks at them every six ticks and searches through time. Only what the bot has solved is handed out, and with anything moving only if the same solution also works a little early and late, and nothing leads out while everything stands still. `forge/moving` draws rooms whose lamps move and tests all that move, `forge/carried` draws those whose things move (levels from `Level::CARRIED`). A room is plain data, so a person can write one as well.
- The simulation is deterministic: 60 ticks a second, no clock, no ambient randomness, `libm` for transcendental functions (`crates/shade-sim/clippy.toml` refuses the standard library's). `scripts/cross-build-hashes.sh` checks that native and `wasm32` forge and play alike.
- `shade-client` shows a running game and holds no rules: `play` turns the player's keys into the simulation's input and draws between two ticks, `stage` lays a room out, `painter` paints the plaster walls from `Shadows` into textures, `gpu` draws with render-engine on WebGPU, Vulkan and so on or through the page's WebGL 2 mirror (`web/webgl.js`).
- `painter`'s test compares its texels with `Shadows::is_solid`: the line where a painted edge is half dark is the edge one stands on. The engine's own shadow maps fall on floors and brick, never on plaster.
- A plaster wall takes no player shadow, no bloom and no ambient occlusion: nothing may look like ground that is none.
- The models are the `shade-workshop` kit of [asset-tooling](https://github.com/moritzbrantner/asset-tooling), pinned in `assets/shade-workshop.pin.json` and fetched by `scripts/fetch-kit.sh`. `scripts/gen-props.py` writes `props.json` from the kit's descriptor, so what collides, what casts a shadow and what is drawn have one source. The client's `release` reads the kit; `kit` has stand-ins built in code that show until it has come, a test holds them to the same sizes.
- After a new pin run `scripts/gen-props.py`; if `props.json` changed, the rooms have to be found again (next line).
- Good rooms are rare and take long to find, so sequences draw from a store, `crates/shade-sim/src/forge/rooms.txt`: which candidates of seed 1 are good, by level. A change to rules, props, forge, planner or bot can spoil them. `tests/rooms.rs` and Validate's `known` tell; then let `survey.yml` hunt for new ones and put what it finds in place of the old.
- `works` in the client says what a moving lamp or thing hangs from or runs on and which of its parts move how; the pieces are the kit's.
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
- `rooms`: `--example forge -- known LEVEL 0 60`, sixty rooms of every level from the store
- `browser`: `scripts/build-web.sh`, then `node scripts/check-web.mjs OUT` (needs Playwright): the first room, solved in headless Chromium on the WebGL 2 lane, and with `--room 17` the way through the first room whose lamp moves, and likewise the first room in which a thing does. Its pictures are the run's artifact `web-check`: `gh run download RUN -n web-check`. Look at them after a change to the page

Tools for looking at a result, started with `heavy` here:

- `cargo run --release -p shade-sim --example forge -- rooms LEVEL FROM TO` after a change to rules, props or the forge: what was thrown away and why, how long solutions are, how long forging takes, and whether every solution replays. `show LEVEL SEED` prints one room and its solution.
- `gh workflow run survey.yml` makes every room of the store again on GitHub, natively and some as `wasm32`. With `-f hunt=1500 -f levels='[10,11]'` it looks for new rooms instead: the artifacts' lines, one line a level, are the new `rooms.txt` (300 a level are kept).
  With `-f play='[29,31]'` it has those rooms of seed 1 solved on the live page and leaves pictures.
- `cargo run --release -p shade-client -- --room 3 --way --frames 400 --every 50 --screenshot shot.png` plays the forge's solution offscreen and writes pictures; without a GPU set `WGPU_FORCE_FALLBACK_ADAPTER=1`. Look at them after a change to the client.
