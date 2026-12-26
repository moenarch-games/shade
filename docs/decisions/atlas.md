# Decision Atlas

The canonical map of product intent for Shade. **Decisions** are approved by the owner. **Questions**
are open: each says what is implemented meanwhile, which is an interim choice and not a decision.
Answered entries are never rewritten; a later Decision links to and supersedes them. New entries take
an issue-derived ID (`D2.i12`, `Q3.i12`) so parallel pull requests never collide.

What works today is described in the [README](../../README.md).

## Decisions

- **D1** (owner, 2026-12-24): "Another game should be a platformer, where you switch between 2d and 3d,
  because you can turn into a shadow and back, and so you have to move objects and lights in the 3d world
  so that it changes the shadows and hence the 2d world where you can then advance and get to new
  positions on the wall, where you can get out again and then you are at a new place in the 3d world"
- **D2** (owner, 2026-12-24): Shadow is solid ground. (Asked whether dark is what one stands on and lit
  wall is air: "Yes, shadow is solid ground.")
- **D3** (owner, 2026-12-24): The rooms are generated, for now. (Asked whether the rooms should be made by
  hand: "You can generate the puzzles for now")
- **D4** (owner, 2026-12-24): In the first milestone nothing in the 3D room moves while the player is in
  the wall. (Asked exactly that: "Yes") Moving lights may come later.
- **D5** (owner, 2026-12-24): The game is called Shade. ("Just call it Shade")
- **D6** (owner, 2026-12-24): Shade is built on the owner's stack, as the sister games are: render-engine,
  physics-engine, asset-tooling, game-audio, input-bindings and settings. Foundations are pinned by commit
  and never forked into the game; what they lack is asked for on the owning repository.
- **D7** (owner, 2026-12-24): "start the moving lights milestone for Shade". From this milestone on, lights
  move while the player is in the wall; this supersedes D4. How they move, and what that does to the player,
  is open: Q5 and Q15 onwards.
- **D1.i14** (owner, 2026-12-26): "start the moving things milestone for Shade". From this milestone on,
  things move as lights do; this answers Q19 with yes and nothing more. How they move is open: Q1.i14
  onwards.

## Questions

- **Q1** Where may one step into a wall? Interim: at any plastered wall within reach (1 m), wherever the
  figure fits on lit plaster at foot height, up to 1 m higher or half a metre aside; other walls
  (boards, brick) take nobody in. Recommended to keep: it forgives position and shows by material which
  walls play.
- **Q2** Where may one step out? Interim: while standing still or walking on something in the wall, where
  the room has a floor no more than 1.3 m below the feet and space for the body. Recommended to keep.
- **Q3** What does the player's own shadow do? Interim: in the room the player throws a shadow on the
  floor and on brick, but none on plaster, because every shadow on plaster is ground and theirs is not.
  Where one could step in, the figure's outline stands faintly on the wall instead. As a shadow no body is
  left in the room. Recommended to keep; a player who is their own stepping stone would be a good idea
  for a later room, not a rule from the start.
- **Q4** What about soft edges? Interim: edges are drawn a little soft (at most 2.5 cm), and the ground is
  where the edge is half dark. Recommended to keep soft edges narrow, whatever the lamp's size: a wide
  one could not say where one may stand.
- **Q5** What happens when the world changes under a shadow-player? Interim: a shadow carries who stands on
  it, sideways and up and down, exactly as far as the point of the thing goes that throws it; who jumps
  from it keeps its speed until they land. A shadow that comes from the side or from below shoves them
  ahead of it. Where that is not possible (between two shadows, against the wall's end) they are squeezed:
  put on the nearest free spot within half a metre, and else back into the room where they stepped in,
  with nothing lost. Recommended to keep; being squeezed is rare and costs a few seconds.
- **Q6** What if something stands where one would step out? Interim: one is put beside it when there is
  room within half a metre, and else stays in the wall with a sign that it is blocked.
- **Q7** How does one get out of a dead end, and what does that mean with a clock? Interim: "back" undoes
  the last change of the room, as often as wanted, and "restart" puts the room back as it was; both always
  work, in the room and in the wall. A moving light is part of the room: taking back puts it where it was at
  that moment, and it goes on from there; starting over puts every clock back to its beginning. A shadow
  that falls out of the wall is put back where it stepped in. Recommended to keep.
- **Q8** Setting and look? Interim: the store of a plaster workshop at night, with limewashed walls, casts,
  crates and lamps; the player is a jointed wooden lay figure with a felt hat and a scarf, and the same
  figure in black on the wall. A proposal, not the owner's choice.
- **Q9** The camera in 3D? Interim: it stands off the open side of the room like a visitor in front of a
  doll's house, follows a little, and can be turned by about 35 degrees; stepping in turns it square to
  the wall. Recommended for as long as rooms are one screen large.
- **Q10** Where is the wall solid when several lamps shine? Interim: wherever any lamp that would reach a
  spot is blocked from it, so two lamps make two shadows and each is ground; and wherever no lamp would
  reach. All shadows are drawn equally dark, however weak the lamp, so that ground always looks like
  ground. Recommended to keep: "dark enough" would make ground a matter of judging greys.
- **Q11** Are the generated rooms to stay? D3 says "for now". Interim: a room is data, whoever writes it; the
  generator writes that data, and a person or an editor could as well. Recommended next: a handful of
  handmade rooms at the points where a new idea is taught, generated ones between them.
- **Q12** How hard should it get, and in which order? Interim: cross only, move one thing, move a lamp
  nearer, lower or higher, turn a thing, two things, two lamps, two crossings; then what moves: ride along,
  be lifted, start it yourself, wait for the rhythm, choose what stands in the light and start it; then
  everything mixed. Every room is about one screen large. The first moving room is number 17, and the menu
  leads straight to it. Recommended to let the owner play the first twenty-eight and say where it drags;
  if the first eight levels feel long, to bring riding forward to room 9.
- **Q13** Where do the models live? Interpretation of D6, open to correction: asset-tooling builds the kit
  with Blender, Shade pins a release of it and takes sizes, bodies and shadow outlines from its
  descriptor. Recommended.
- **Q14** Is falling punished? Interim: no lives, no timer; one is put back at once. Recommended to keep.
- **Q15** Which kinds of moving light are there? Interim: a lamp on a trolley that goes along the wall (its
  shadows carry) or nearer to it (they swell), a lamp on a hoist with a counterweight (they rise as it
  sinks), a pendulum (they swing), and a lantern with one open side that turns (they come and go).
  Recommended to keep these, and to add candles that burn down or a projector only when a room asks for one.
- **Q16** What goes by itself, and what does the player start? Interim: the first rooms of an idea go by
  themselves, to and fro for ever, so there is always a next time. From level 12 on the player winds a
  clockwork; it ticks for three to five seconds, which is the time to get into the wall, then the lamp goes
  once to the other end, and the next winding brings it back. Pendulums and lanterns, once started, go on.
  Recommended to keep: what the player started feels like theirs, and a run that is missed costs a walk.
- **Q17** Is the path of a moving shadow shown on the wall? Interim: no. The room shows it: a rail with
  buffers at both ends, a rod with a collar for the hoist, the counterweight. A trace on the wall would look
  like ground that is none. Recommended to let the owner try level 12 first, and if it is guesswork, to show
  the outline at the far end while the clockwork's key is in reach.
- **Q18** How much slack must a solution leave? Interim: a room is only handed out if the same solution also
  works 0.15 seconds too early and 0.2 and 0.4 seconds too late throughout, no jump depends on more than 95 %
  of the player's leap, and nobody has to stand on a slope steeper than about 48 degrees. A miss puts one
  back where one stepped in. Recommended to keep, and to widen it if the owner finds rooms hectic.
- **Q19** Do things move as well as lights? Interim: no. The simulation could: a shadow carries by the point
  of the thing that throws it, whichever of the two moves. Recommended as the next milestone's idea: a cart
  that carries a cast past a lamp, which is the same riddle seen from the other side.
- **Q20** Do seeds stay endless? Interim: a seed deals its rooms from a store of some hundred per level
  that a machine has found and proven beforehand, in an order of its own, and none comes twice before all of
  its level came. To find a good room takes the machine seconds to minutes, to make a known one a fraction of
  a second, so nobody waits. Recommended to keep and let the store grow.
- **Q1.i14** Which kinds of moving thing are there? Interim: a cart on a track, along the wall (the shadow
  goes the same way, only farther) or towards the lamp (it grows); a turning table (it changes its shape:
  a slab of frieze is a bridge broadside and a post end on); a platform on four ropes that rises and sinks,
  and one that swings. Each shows what it does: buffers at the ends of the track, a ring of marks about the
  table, the ropes and the timber they hang from. Lamps and things may move at once. Recommended to keep
  these, and to add no other kind until rooms are made by hand and one of them asks for it.
- **Q2.i14** What does a moving thing do when something is in its way? Interim: it stops, its clockwork with
  it, and goes on as soon as the way is free. It pushes nobody and nothing, and takes nobody into a wall.
  Recommended to keep: a thing that shoves would make the room dangerous, and standing in a cart's way on
  purpose is a move the player can discover.
- **Q3.i14** Does it carry the player in the room? Interim: yes. Whoever steps onto a cart, a table or a cast
  on it goes along and turns with it, and a jump keeps its speed. One can step out of the wall onto a thing
  that moves. Recommended to keep: it is the same rule as on the wall, where a shadow carries.
- **Q4.i14** What happens to a thing set down on something that moves? Interim: it goes with it. Small things
  can be put there or taken away at any time. A large cast goes up by itself when it is pushed against a deck
  that is at rest and empty, and stands in its middle, turned as it was held; taking hold of it there brings
  it down on the far side. On something that is moving it cannot be had. Recommended to keep; to choose the
  spot on the deck as well would be more freedom than any room uses so far.
- **Q5.i14** What goes by itself, and what does the player start? Interim: as with lamps (Q16): the first
  rooms of an idea go to and fro for ever; from level 20 on the player loads the thing and winds its
  clockwork. A platform that swings has no clockwork: one gives it a push, and it goes on. Recommended to
  keep. Rolling a cart by hand to choose where it starts is not in yet; recommended for handmade rooms.
- **Q6.i14** In which order do the new ideas come? Interim: after the first twenty-eight rooms, two of each: a
  cart carries a cast past the lamp, a cast turns, a platform lifts or swings, one steps out onto what has
  moved, the player loads and starts it, lamp and thing move at once, and then everything mixed. The menu
  leads to the first of them as well as to the first moving lamp. This continues Q12. Recommended to let the
  owner play rooms 29 to 42 and say what drags; if it is long, to drop the second room of each pair.
- **Q7.i14** How many rooms does a level need in the store? Interim: at least a hundred, as before (Q20), so
  that nobody who plays a seed for hours meets one twice. Recommended to keep for generated rooms; a handmade
  room counts for itself.
