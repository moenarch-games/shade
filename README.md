# Shade

A platformer between a room and the shadows on its walls, for desktop and browser.

You walk about a room in 3D, push things around and move lamps. At a lit wall you can step in and
become a shadow: now the wall is a 2D world, and the shadows of everything in the room are the ground
you run and jump on. Move a crate nearer to the lamp and its shadow becomes a cliff; lower the lamp and
it becomes a tower. Step out of the wall where there is a floor behind you, and you stand somewhere in
the room you could not walk to.

Then the lamps begin to move, and with them the ground. A lamp that rolls along a rail sends its shadows
the other way, and one of them carries you over the gap. A lamp that sinks on its hoist lifts you to a
ledge. Some lamps go by themselves; others you wind up, and then you had better be in the wall.

Then the room itself moves. A cart rolls a cast past a lamp that stands still, and the cast's shadow
crosses the wall. A slab of frieze turns on a table: broadside its shadow is a bridge, end on it is a post.
A platform rises, or swings from a beam. Push the cast you want onto the cart, wind the clockwork, and get
into the wall; and when a crate has rolled under a ledge, step out of the wall onto the crate.

Rooms are generated from a seed, and each has been solved by a machine before you see it.

**Play it in the browser: <https://moenarch-games.github.io/shade/>** (keyboard or gamepad; there are no
touch controls yet).

| | |
| --- | --- |
| ![A figure carries a lantern through a room; steps throw shadows on the wall](docs/pictures/carry.jpg) | ![The figure turns into its shadow while the camera swings to face the wall](docs/pictures/cross.jpg) |
| Carry the lantern, and every shadow moves. | Step into the wall. |
| ![In the wall, the figure stands on the shadow of steps](docs/pictures/shadow.jpg) | ![The figure stands on the high ledge by the door](docs/pictures/out.jpg) |
| The shadow of the steps is ground now. | Step out on the ledge no one could reach. |

When the lamps move:

| | |
| --- | --- |
| ![A lamp on a rail stands at its far end, and the shadows of a stone hand and an arch reach over the gap](docs/pictures/rail.jpg) | ![The figure stands beside the clockwork of a lamp on a hoist](docs/pictures/wind.jpg) |
| A lamp rolls to and fro on its rail, and the shadows reach over the gap and draw back. | Here the player sets it going: wind the clockwork, and be quick. |
| ![In the wall, the figure stands on the shadow of the stone hand, above the floor](docs/pictures/ride-1.jpg) | ![Three quarters of a second later the same shadow has carried it out over the gap](docs/pictures/ride-2.jpg) |
| Step onto the shadow of the hand … | … and it carries you out, 0.75 seconds later. |
| ![The figure stands on the low shadow of the arch, far below the ledge](docs/pictures/rise-1.jpg) | ![The lamp has sunk, the shadow has risen, and the figure jumps for the ledge](docs/pictures/rise-2.jpg) |
| The lamp sinks, the shadow of the arch rises … | … until a jump reaches the ledge by the door. |

When the things move:

| | |
| --- | --- |
| ![A slab of frieze rides on a cart between a lantern and the wall, its shadow large behind it](docs/pictures/cart.jpg) | ![The figure steps out of the wall onto a crate that a platform has lifted](docs/pictures/board.jpg) |
| The lamp stands still; the cart rolls a slab past it. | A platform brings a crate up: step out of the wall onto it. |
| ![In the wall, the figure stands on the shadow of the slab](docs/pictures/carried-1.jpg) | ![Later the same shadow has carried it far along the wall, near the ledge](docs/pictures/carried-2.jpg) |
| Step onto the slab's shadow … | … and the cart carries you to the ledge. |
| ![A slab on a turning table stands nearly end on, its shadow a narrow post](docs/pictures/table-1.jpg) | ![The same slab turned broadside: its shadow is a long ramp that ends below the ledge, where the figure now stands](docs/pictures/table-2.jpg) |
| End on, its shadow is a post … | … and turned, a ramp to the ledge. |

All played by the game's own "Show me the way", in rooms 6, 17, 21, 29, 31 and 35 of seed 1.

## How to play

| | Keyboard | Gamepad |
| --- | --- | --- |
| Move | WASD or arrows | left stick |
| Jump | Space | A |
| Into the wall, and out | F or Enter | Y |
| Take hold, let go; pick up, put down; wind a clockwork; push a swing; take a cast down | E | X |
| Turn what you hold | Q | B |
| Take back a step / start the room over | Z / R | LB / Back |
| Look from the side | , and . | right stick |
| Another room / show me the way | N / H | |
| Menu: volume, keys, seed | Escape | Start |

Every key can be rebound in the menu. A seed is a series of rooms: the same number gives the same rooms on
every machine, and they get harder as you go. The lamps begin to move in room 17; **Moving lamps** in the
menu leads straight there. Things begin to move in room 29, behind **Moving things**.

A cast goes up onto a cart, a table or a platform when you push it against one that is empty and at rest.
You can ride on whatever moves. If you stand in its way, it stops and waits.

What moves only ever moves slowly, and its whole way can be seen in the room: a rail or a track with a buffer
at each end, a rod with a collar for a hoist, a ring of marks about a turning table. A shadow carries whoever stands on it. If it goes from under you, or
squeezes you against something, you are back where you stepped in, and nothing is lost.

## Run it

```sh
cargo run --release -p shade-client                  # a window; add `-- --seed 7 --room 3`
scripts/build-web.sh && python3 -m http.server -d web/dist   # the page
```

Linux needs the ALSA headers (`libasound2-dev`).

## How the shadows work

The shadows on a plaster wall are worked out once, as polygons, from the lamps and the outlines of what
stands before them. The simulation stands on those polygons and the picture is painted from the same ones,
so what looks like ground is ground. Floors and bricks, where nobody walks as a shadow, take the renderer's
own soft shadows. When a lamp moves, the polygons are worked out anew for every tick and for every picture
between two ticks.

Contributors start at [AGENTS.md](AGENTS.md); what is decided and what is open is in the
[Decision Atlas](docs/decisions/atlas.md).
