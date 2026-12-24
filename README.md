# Shade

A platformer between a room and the shadows on its walls, for desktop and browser.

You walk about a room in 3D, push things around and move lamps. At a lit wall you can step in and
become a shadow: now the wall is a 2D world, and the shadows of everything in the room are the ground
you run and jump on. Move a crate nearer to the lamp and its shadow becomes a cliff; lower the lamp and
it becomes a tower. Step out of the wall where there is a floor behind you, and you stand somewhere in
the room you could not walk to.

Rooms are generated from a seed, and each has been solved by a machine before you see it.

The game is being built; what runs today is the simulation in `crates/shade-sim`.

Contributors start at [AGENTS.md](AGENTS.md); what is decided and what is open is in the
[Decision Atlas](docs/decisions/atlas.md).
