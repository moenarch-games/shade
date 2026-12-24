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
  nearer, lower or higher, turn a thing, two things, two lamps, two crossings, then mixed; every
  room is about one screen large. Recommended to let the owner play the first sixteen and say where
  it drags.
- **Q13** Where do the models live? Interpretation of D6, open to correction: asset-tooling builds the kit
  with Blender, Shade pins a release of it and takes sizes, bodies and shadow outlines from its
  descriptor. Recommended.
- **Q14** Is falling punished? Interim: no lives, no timer; one is put back at once. Recommended to keep.
