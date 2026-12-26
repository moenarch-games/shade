//! A player that carries out a plan in the real game, one [`Input`] a tick: what it does, a person
//! can do. It sees what a person sees and aims as roughly.

use crate::game::{BODY, Game, Input, Mode};
use crate::math::{P2, P3, p3};
use crate::plan::{self, Hop};
use crate::props::Handling;
use crate::reel::{Gait, Hunt, Leg, Mark};
use crate::room::{Fitting, Thing};
use crate::scene;
use std::collections::VecDeque;

/// One thing to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// Bring a thing to a place, turned so many eighths in all.
    Put { thing: usize, at: P3, turn: u8 },
    /// Crank a rail lamp to a share of its way.
    Crank { thing: usize, at: f64 },
    /// Open or close a window's shutter.
    Shutter { thing: usize },
    /// Start a clockwork.
    Start { thing: usize },
    /// Go through a wall from one solid onto another.
    Cross { from: usize, onto: usize },
    /// Push a cast up onto a deck at rest, turned so many eighths in all.
    Load { thing: usize, on: usize, turn: u8 },
    /// From the moving thing one stands on, step or jump onto a solid as soon as it is near.
    Climb { onto: usize },
    /// Walk to a place on the floor one is on.
    Walk { to: P3 },
}

/// The act that could not be done, by its number, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stuck {
    pub act: usize,
    pub why: &'static str,
}

#[derive(Clone, Debug)]
enum Step {
    Walk(VecDeque<P3>),
    /// Turn to face a point.
    Face(P3, u8),
    Hold,
    Turn,
    /// Push what is held along these places of its foot.
    Push(VecDeque<P3>),
    /// Push what is held on towards this side until it goes up onto the deck.
    Heave(P3, usize, usize),
    /// Nothing until what slides has come to rest.
    Settle,
    Climb(usize),
    Crank(f64),
    Shutter,
    /// Work out the crossing with things as they are now.
    Look {
        from: usize,
        onto: usize,
    },
    In,
    Hop(Hop, bool),
    /// Do nothing until this tick; what comes too late for it looks again.
    Till(u64, Option<Act>),
    /// A leg of the way through a moving wall, planned at a tick; whether it has jumped.
    Leg(Leg, u64, bool),
    Out,
    Wait(u16),
}

/// What a bot does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Do(Input),
    /// It is looking for a way and wants to be asked again; the game may wait.
    Think,
    Done,
}

/// See the module.
pub struct Bot {
    acts: VecDeque<Act>,
    done: usize,
    steps: VecDeque<Step>,
    last: Input,
    /// Ticks spent on the step.
    spent: u32,
    /// The search for a way through a moving wall, from which solid onto which.
    hunt: Option<(Box<Hunt>, usize, usize)>,
    /// How often something had had to wait when its way was planned: later it is another way.
    holdups: u32,
    /// How many ticks late it is with everything it times, or early if less than 0.
    late: i32,
    /// The furthest that shadows have carried and lifted it on a way.
    pub carried: f64,
    pub lifted: f64,
}

/// The longest a step may take.
const PATIENCE: u32 = 900;
/// How high it jumps in the room without having to try twice.
const EASY: f64 = 0.5;
/// How many ticks it waits for a thing to lift it that high.
const PATIENT: u32 = 720;

#[allow(clippy::cast_possible_truncation)]
fn hundredths(value: f64) -> i8 {
    (value * 100.0).round().clamp(-100.0, 100.0) as i8
}

/// Steering towards `off` away: full speed, and slower at the end.
fn steer(off: P3) -> Input {
    let length = off.length().max(1e-6);
    let speed = (length / 0.2).min(1.0) / length;
    Input {
        x: hundredths(off.x * speed),
        z: hundredths(off.z * speed),
        ..Input::default()
    }
}

fn flat(p: P3) -> P3 {
    p3(p.x, 0.0, p.z)
}

impl Bot {
    #[must_use]
    pub fn new(acts: impl IntoIterator<Item = Act>) -> Self {
        Self {
            acts: acts.into_iter().collect(),
            done: 0,
            steps: VecDeque::new(),
            last: Input::default(),
            spent: 0,
            hunt: None,
            holdups: 0,
            late: 0,
            carried: 0.0,
            lifted: 0.0,
        }
    }

    /// The same, but so many ticks late with everything that wants timing.
    #[must_use]
    pub fn late(mut self, ticks: i32) -> Self {
        self.late = ticks;
        self
    }

    /// What it does in the next tick.
    ///
    /// # Errors
    ///
    /// If it cannot go on.
    pub fn next(&mut self, game: &Game) -> Result<Turn, Stuck> {
        loop {
            let act = self.done.saturating_sub(1);
            let stuck = |why| Stuck { act, why };
            if let Some((hunt, from, onto)) = &mut self.hunt {
                let Some(found) = hunt.work() else {
                    return Ok(Turn::Think);
                };
                let again = Act::Cross {
                    from: *from,
                    onto: *onto,
                };
                self.hunt = None;
                let way = found.ok_or_else(|| stuck("no way while it moves"))?;
                self.carried = self.carried.max(way.carried);
                self.lifted = self.lifted.max(way.lifted);
                let now = game.ticks();
                let due =
                    |ticks: u32| (now + u64::from(ticks)).saturating_add_signed(self.late.into());
                let route = walk(game, way.stand).map_err(stuck)?;
                self.steps = [
                    Step::Walk(route),
                    Step::Till(due(way.enter), Some(again)),
                    Step::In,
                ]
                .into_iter()
                .chain(way.legs.iter().map(|&leg| Step::Leg(leg, due(0), false)))
                .chain([Step::Till(due(way.leave), None), Step::Out])
                .collect();
                self.spent = 0;
            }
            let Some(step) = self.steps.front_mut() else {
                let Some(act) = self.acts.pop_front() else {
                    return Ok(Turn::Done);
                };
                self.done += 1;
                self.steps = prepare(game, act)
                    .map_err(|why| Stuck {
                        act: self.done - 1,
                        why,
                    })?
                    .into();
                self.spent = 0;
                continue;
            };
            self.spent += 1;
            // To wait for what moves is no loss of time.
            if self.spent > PATIENCE
                && !matches!(step, Step::Till(..) | Step::Leg(..) | Step::Climb(_))
                || self.spent > 5 * PATIENCE
            {
                return Err(stuck("it takes too long"));
            }
            let input = match advance(step, game, self.last, self.spent) {
                Ok(Some(input)) => input,
                Ok(None) => {
                    let step = self.steps.pop_front();
                    self.spent = 0;
                    if let Some(Step::Till(tick, Some(again))) = step
                        && (game.ticks() > tick + 6 || game.holdups() != self.holdups)
                    {
                        // Too late for this chance: it looks for another.
                        self.steps.clear();
                        self.acts.push_front(again);
                        self.done -= 1;
                        continue;
                    }
                    if let Some(Step::Look { from, onto }) = step {
                        self.holdups = game.holdups();
                        // Onto a thing the way is looked for as if it moved, at rest or not.
                        let solids = game.room().solids.len();
                        if onto >= solids || game.things().iter().any(moves) {
                            let (room, me) = (game.shared_room(), game.figure().at);
                            let hunt = Hunt::new(room, game.things(), me, from, onto);
                            self.hunt = Some((Box::new(hunt), from, onto));
                            continue;
                        }
                        let way =
                            plan::crossing(game.room(), game.walls(), game.things(), from, onto)
                                .ok_or_else(|| stuck("the way is gone"))?;
                        let route = walk(game, way.stand).map_err(stuck)?;
                        let hops = way.hops.into_iter().map(|hop| Step::Hop(hop, false));
                        let steps = [Step::Walk(route), Step::Wait(6), Step::In];
                        self.steps = steps
                            .into_iter()
                            .chain(hops)
                            .chain([Step::Wait(4), Step::Out])
                            .collect();
                    }
                    continue;
                }
                Err(why) => return Err(stuck(why)),
            };
            self.last = input;
            return Ok(Turn::Do(input));
        }
    }

    /// What it does in the next tick, thought out to the end; none when everything is done.
    ///
    /// # Errors
    ///
    /// If it cannot go on.
    pub fn input(&mut self, game: &Game) -> Result<Option<Input>, Stuck> {
        loop {
            match self.next(game)? {
                Turn::Do(input) => return Ok(Some(input)),
                Turn::Think => {}
                Turn::Done => return Ok(None),
            }
        }
    }
}

/// Whether it goes by itself just now, or is about to.
fn moves(thing: &Thing) -> bool {
    thing.motion.is_some_and(|motion| motion.running)
}

/// A way for the player on the floor it stands on.
fn walk(game: &Game, to: P3) -> Result<VecDeque<P3>, &'static str> {
    let me = game.figure().at;
    let to = p3(to.x, me.y, to.z);
    let floors = plan::surfaces(game.room(), None);
    let floor = floors
        .iter()
        .filter(|floor| floor.holds(me))
        .max_by(|a, b| a.to.y.total_cmp(&b.to.y))
        .ok_or("it stands on no floor")?;
    let size = game.room().size;
    // Not over an edge, but close to the room's walls.
    let on = |p: P3| {
        let low = |p: f64, edge: f64| edge < 0.05 || p > edge + 0.3;
        let high = |p: f64, edge: f64, wall: f64| edge > wall - 0.05 || p < edge - 0.3;
        low(p.x, floor.from.x)
            && low(p.z, floor.from.z)
            && high(p.x, floor.to.x, size.x)
            && high(p.z, floor.to.z, size.z)
    };
    // It keeps off the way of what goes, unless it stands on it already.
    let things = game.things();
    let swept: Vec<_> = (0..things.len())
        .filter(|&i| moves(&things[i]))
        .map(|i| scene::sweep(things, i))
        .filter(|sweep| !sweep.iter().any(|part| part.touches(me, 0.3, BODY.1)))
        .flatten()
        .collect();
    // Where one stands is free, however close.
    let free = |p: P3| {
        (p - me).length() < 0.25
            || on(p)
                && plan::is_free(game.room(), things, p, 0.3, game.held())
                && !swept.iter().any(|part| part.touches(p, 0.3, BODY.1))
    };
    plan::route(size, me, to, free)
        .map(Into::into)
        .ok_or("no way there")
}

fn prepare(game: &Game, act: Act) -> Result<Vec<Step>, &'static str> {
    match act {
        Act::Walk { to } => Ok(vec![Step::Walk(walk(game, to)?)]),
        Act::Cross { from, onto } => Ok(vec![Step::Settle, Step::Look { from, onto }]),
        Act::Climb { onto } => Ok(vec![Step::Climb(onto)]),
        Act::Load { thing, on, turn } => load(game, thing, on, turn),
        Act::Crank { thing, at } => {
            let grip = scene::grip(game.things(), thing);
            let steps = [Step::Face(grip, 0), Step::Hold, Step::Crank(at), Step::Hold];
            Ok([Step::Walk(beside(game, grip, 0.55)?)]
                .into_iter()
                .chain(steps)
                .collect())
        }
        Act::Shutter { thing } | Act::Start { thing } => {
            let grip = scene::grip(game.things(), thing);
            let steps = [Step::Face(grip, 0), Step::Shutter];
            // What is pushed off itself is as wide as its deck.
            let hangs = game.things()[thing].prop().boxes.is_empty();
            let far = if hangs && matches!(act, Act::Start { .. }) {
                1.15
            } else {
                0.55
            };
            Ok([Step::Walk(beside(game, grip, far)?)]
                .into_iter()
                .chain(steps)
                .collect())
        }
        Act::Put { thing, at, turn } => {
            if game.things()[thing].prop().handling == Handling::Carry {
                carry(game, thing, at)
            } else {
                push(game, thing, at, turn)
            }
        }
    }
}

const AROUND: [(f64, f64); 8] = [
    (0.0, 1.0),
    (1.0, 0.0),
    (-1.0, 0.0),
    (0.0, -1.0),
    (0.707, 0.707),
    (-0.707, 0.707),
    (0.707, -0.707),
    (-0.707, -0.707),
];

/// A way to within `distance` of a point.
fn beside(game: &Game, point: P3, distance: f64) -> Result<VecDeque<P3>, &'static str> {
    let spots = AROUND.map(|(x, z)| point + p3(x * distance, 0.0, z * distance));
    let mut ways = spots.iter().filter_map(|&spot| walk(game, spot).ok());
    ways.next().ok_or("no way beside it")
}

fn carry(game: &Game, thing: usize, at: P3) -> Result<Vec<Step>, &'static str> {
    let from = game.things()[thing].at;
    let first = beside(game, from, 0.6)?;
    // The spot is chosen as if the player were there already; the way is found when it is.
    let spot = AROUND
        .iter()
        .map(|&(x, z)| at + p3(x * 0.6, 0.0, z * 0.6))
        .map(|p| p3(p.x, game.figure().at.y, p.z))
        .find(|&spot| {
            plan::is_free(game.room(), game.things(), spot, 0.3, Some(thing))
                && walk(game, spot).is_ok()
        })
        .ok_or("nowhere to set it down from")?;
    Ok(vec![
        Step::Walk(first),
        Step::Face(from, 0),
        Step::Hold,
        Step::Walk([spot].into()),
        Step::Face(at, 0),
        Step::Hold,
    ])
}

/// Pushes a cast against the deck's long side and on, till it goes up.
fn load(game: &Game, thing: usize, on: usize, turn: u8) -> Result<Vec<Step>, &'static str> {
    let things = game.things();
    let (_, base) = things[on].deck(0.0).ok_or("it bears nothing")?;
    let mut turned = things[thing].clone();
    turned.turn = turn;
    let (x, z) = plan::extent(&turned);
    let deck = scene::placed(things, on, 0.0).1;
    let (wide, deep) = deck.iter().fold((0.0_f64, 0.0_f64), |(x, z), part| {
        let (px, pz) = part.extent();
        (x.max(px), z.max(pz))
    });
    let mut why = "no way to what bears it";
    for (sx, sz) in [(0.0, 1.0), (1.0, 0.0), (-1.0, 0.0), (0.0, -1.0)] {
        let side = p3(sx, 0.0, sz);
        let far = (sx * (x + wide)).abs() + (sz * (z + deep)).abs() + 0.05;
        let mut at = base.at + side * far;
        at.y = things[thing].at.y;
        // It has to be pushed from the far side: whoever holds it stands there.
        match push_from(game, thing, at, turn, Some(side)) {
            Ok(mut steps) => {
                steps.pop();
                steps.extend([Step::Heave(side, thing, on), Step::Settle]);
                return Ok(steps);
            }
            Err(error) => why = error,
        }
    }
    Err(why)
}

fn push(game: &Game, thing: usize, at: P3, turn: u8) -> Result<Vec<Step>, &'static str> {
    push_from(game, thing, at, turn, None)
}

/// Pushes a thing to a place, standing on any side of it or on this one.
fn push_from(
    game: &Game,
    thing: usize,
    at: P3,
    turn: u8,
    only: Option<P3>,
) -> Result<Vec<Step>, &'static str> {
    let room = game.room();
    let now = &game.things()[thing];
    let turns = (8 + turn % 8 - now.turn % 8) % 8;
    let (x, z) = plan::extent(now);
    let sides = if x > z {
        [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)]
    } else {
        [(0.0, 1.0), (0.0, -1.0), (1.0, 0.0), (-1.0, 0.0)]
    };
    let mut things = game.things().to_vec();
    things[thing].turn = turn;
    // Every way it passes when it is turned here.
    let swings = (0..=turns).all(|step| {
        let mut things = things.clone();
        things[thing].turn = (now.turn + step) % 8;
        plan::stands(room, &things, thing, 0.03)
    });
    if !swings {
        return Err("no room to turn it");
    }
    let mut why = "no side to push it from";
    for (sx, sz) in sides {
        if only.is_some_and(|side| side != p3(sx, 0.0, sz)) {
            continue;
        }
        let reach = if turns > 0 {
            let far = (x * x + z * z).sqrt() + 0.3;
            if far - x.max(z) > 0.66 || (sx * x + sz * z).abs() < x.max(z) - 1e-9 {
                continue;
            }
            far
        } else {
            (sx * x + sz * z).abs() + 0.42
        };
        let hand = p3(sx * reach, 0.0, sz * reach);
        let Ok(first) = walk(game, now.at + hand) else {
            continue;
        };
        let free = |p: P3| {
            let mut moved: Thing = things[thing].clone();
            moved.at = p;
            let mut all = things.clone();
            all[thing] = moved;
            plan::stands(room, &all, thing, 0.03)
                && plan::is_free(room, &all, p + hand, 0.29, Some(thing))
                && room
                    .solids
                    .iter()
                    .any(|solid| (solid.to.y - p.y).abs() < 0.01 && solid.covers(p + hand, -0.05))
        };
        let Some(way) = plan::route(room.size, now.at, at, free) else {
            why = "no way to push it there";
            continue;
        };
        let mut steps = vec![Step::Walk(first), Step::Face(now.at, 0), Step::Hold];
        steps.extend((0..turns).map(|_| Step::Turn));
        steps.extend([Step::Push(way.into()), Step::Hold]);
        return Ok(steps);
    }
    Err(why)
}

/// The step's next input; none when it is done.
fn advance(
    step: &mut Step,
    game: &Game,
    last: Input,
    spent: u32,
) -> Result<Option<Input>, &'static str> {
    let me = game.figure();
    let press = |input: Input, was: bool| if was { Input::default() } else { input };
    match step {
        Step::Wait(ticks) => {
            if *ticks == 0 {
                return Ok(None);
            }
            *ticks -= 1;
            Ok(Some(Input::default()))
        }
        Step::Walk(way) => {
            while let Some(&next) = way.front() {
                let off = flat(next - me.at);
                let near = if way.len() > 1 { 0.12 } else { 0.05 };
                if off.length() > near {
                    return Ok(Some(steer(off)));
                }
                way.pop_front();
            }
            Ok(None)
        }
        Step::Face(point, ticks) => {
            let off = flat(*point - me.at);
            let length = off.length().max(1e-6);
            let ahead = f64::from(me.facing.0) * off.x + f64::from(me.facing.1) * off.z;
            if ahead > 0.98 * length || *ticks > 6 {
                return Ok(None);
            }
            *ticks += 1;
            Ok(Some(steer(off * (0.03 / length))))
        }
        Step::Hold => {
            if last.hold {
                return Ok(None);
            }
            Ok(Some(Input {
                hold: true,
                ..Input::default()
            }))
        }
        Step::Shutter => {
            if last.hold {
                return Ok(None);
            }
            Ok(Some(Input {
                hold: true,
                ..Input::default()
            }))
        }
        Step::Turn => {
            if last.turn {
                return if spent > 1 {
                    Ok(None)
                } else {
                    Ok(Some(Input::default()))
                };
            }
            Ok(Some(Input {
                turn: true,
                ..Input::default()
            }))
        }
        Step::Push(way) => {
            let held = game.held().ok_or("it holds nothing")?;
            while let Some(&next) = way.front() {
                let off = flat(next - game.things()[held].at);
                let near = if way.len() > 1 { 0.08 } else { 0.03 };
                if off.length() > near {
                    return Ok(Some(steer(off)));
                }
                way.pop_front();
            }
            Ok(None)
        }
        Step::Heave(side, thing, on) => {
            if game.things()[*thing].on == Some(*on) {
                return Ok(None);
            }
            if game.held().is_none() || spent > 90 {
                return Err("it does not go up");
            }
            Ok(Some(steer(*side * -1.0)))
        }
        Step::Settle => {
            let slides = game.things().iter().any(|thing| thing.slide.is_some());
            Ok(slides.then(Input::default))
        }
        Step::Climb(onto) => {
            let solid = &game.room().solids[*onto];
            let inset = |p: f64, a: f64, b: f64| p.clamp((a + 0.3).min(b), (b - 0.3).max(a));
            let to = p3(
                inset(me.at.x, solid.from.x, solid.to.x),
                me.at.y,
                inset(me.at.z, solid.from.z, solid.to.z),
            );
            let off = to - me.at;
            if (me.at.y - solid.to.y).abs() < 0.06 && me.grounded && off.length() < 0.1 {
                return Ok(None);
            }
            // The gap between the edge and what it stands on, at the least.
            if me.grounded && off.length() > 1.3 {
                return Ok(Some(Input::default()));
            }
            // What rises brings the edge within a jump: until then it stands, not hops against it.
            if me.grounded && solid.to.y - me.at.y > EASY && spent < PATIENT {
                return Ok(Some(Input::default()));
            }
            Ok(Some(Input {
                jump: me.grounded && !last.jump && off.length() < 0.95,
                ..steer(off)
            }))
        }
        Step::Crank(to) => {
            let held = game.held().ok_or("it holds no crank")?;
            let Some(Fitting::Rail {
                from, to: end, at, ..
            }) = &game.things()[held].fitting
            else {
                return Err("it holds no crank");
            };
            let along = *end - *from;
            if (*at - *to).abs() * along.length() < 0.03 {
                return Ok(None);
            }
            let way = (*to - *at).signum();
            let sign = |v: f64| if v.abs() < 0.1 { 0.0 } else { v.signum() };
            let z = if along.y.abs() > 0.1 {
                -sign(along.y)
            } else {
                sign(along.z)
            };
            Ok(Some(Input {
                x: hundredths(sign(along.x) * way),
                z: hundredths(z * way),
                ..Input::default()
            }))
        }
        Step::Till(tick, _) => {
            if game.ticks() >= *tick {
                return Ok(None);
            }
            Ok(Some(Input::default()))
        }
        Step::Leg(leg, start, off) => {
            let Mode::Wall(wall) = game.mode() else {
                return Err("it fell out of the wall");
            };
            let now = |mark: &Mark| mark.now(&game.walls()[wall], game.lights(), game.pieces());
            along(
                leg,
                *start,
                off,
                (me.grounded, me.velocity),
                now,
                game,
                (last, spent),
            )
        }
        Step::Look { .. } => Ok(None),
        Step::In => match game.mode() {
            Mode::Wall(_) => Ok(None),
            Mode::Room if spent > 3 => Err("the wall does not take it in"),
            Mode::Crossing { .. } => Ok(Some(Input::default())),
            Mode::Room => Ok(Some(press(
                Input {
                    cross: true,
                    ..Input::default()
                },
                last.cross,
            ))),
        },
        Step::Out => match game.mode() {
            Mode::Room => Ok(None),
            Mode::Wall(_) if spent > 3 => Err("the wall does not let it out"),
            Mode::Crossing { .. } => Ok(Some(Input::default())),
            Mode::Wall(_) => Ok(Some(press(
                Input {
                    cross: true,
                    ..Input::default()
                },
                last.cross,
            ))),
        },
        Step::Hop(hop, off) => {
            if !matches!(game.mode(), Mode::Wall(_)) {
                return Err("it fell out of the wall");
            }
            let at = game.on_wall();
            let toward = |u: f64| Input {
                x: hundredths((u - at.u) / 0.15),
                ..Input::default()
            };
            let still = me.velocity.0.abs() < 0.4;
            if !hop.jump {
                if me.grounded && (hop.to.u - at.u).abs() < 0.06 && still {
                    return if (at.v - hop.to.v).abs() < 0.45 {
                        Ok(None)
                    } else {
                        Err("it walked elsewhere")
                    };
                }
                return Ok(Some(toward(hop.to.u)));
            }
            if !*off {
                if me.grounded && (hop.from.u - at.u).abs() < 0.06 && still {
                    *off = true;
                    return Ok(Some(Input {
                        jump: true,
                        ..toward(hop.to.u)
                    }));
                }
                return Ok(Some(toward(hop.from.u)));
            }
            if me.grounded && spent > 8 && !last.jump && me.velocity.1 <= 0.0 {
                return if (at.v - hop.to.v).abs() < 0.45 {
                    Ok(None)
                } else {
                    Err("it landed elsewhere")
                };
            }
            Ok(Some(toward(hop.to.u)))
        }
    }
}

/// A leg of a way through a moving wall: everything it aims at goes with the ground it is on.
fn along(
    leg: &Leg,
    start: u64,
    off: &mut bool,
    (grounded, velocity): (bool, physics_engine::approximate::Vector),
    now: impl Fn(&Mark) -> P2,
    game: &Game,
    (last, spent): (Input, u32),
) -> Result<Option<Input>, &'static str> {
    let at = game.on_wall();
    let due = |ticks: u32| game.ticks() >= start + u64::from(ticks);
    let toward = |u: f64| Input {
        x: hundredths((u - at.u) / 0.15),
        ..Input::default()
    };
    let still = velocity.0.abs() < 0.4;
    let (from, to) = (now(&leg.from), now(&leg.to));
    let near = |mark: P2| (mark.u - at.u).abs() < 0.07 && still && grounded;
    // It keeps its place on its ground without treading about.
    let keep = |mark: P2| {
        if near(mark) {
            Input::default()
        } else {
            toward(mark.u)
        }
    };
    match leg.gait {
        Gait::Stay => Ok((!due(leg.until)).then(|| keep(to))),
        Gait::Walk => {
            if !due(leg.at) {
                return Ok(Some(keep(from)));
            }
            if near(to) {
                return if (at.v - to.v).abs() < 0.45 {
                    Ok(None)
                } else {
                    Err("it walked elsewhere")
                };
            }
            Ok(Some(toward(to.u)))
        }
        Gait::Jump | Gait::Drop => {
            if !*off {
                if !due(leg.at) || !near(from) {
                    return Ok(Some(keep(from)));
                }
                *off = true;
                return Ok(Some(Input {
                    jump: leg.gait == Gait::Jump,
                    ..toward(to.u)
                }));
            }
            let landed = grounded && !last.jump && velocity.1 <= 0.0;
            if landed && spent > 8 && ((to.v - at.v).abs() < 0.45 || leg.gait == Gait::Jump) {
                return if (at.v - to.v).abs() < 0.45 {
                    Ok(None)
                } else {
                    Err("it landed elsewhere")
                };
            }
            Ok(Some(toward(to.u)))
        }
    }
}

/// Whether somebody who runs, jumps and crosses about at random for so many ticks, but never lays
/// a hand on anything, gets out of `room`. The planner says whether that is possible at all; this
/// asks the real game.
#[must_use]
pub fn wanders_out(room: &crate::Room, seed: u64, ticks: u32) -> bool {
    let mut game = Game::new(room.clone());
    let mut dice = crate::hash::mix(seed ^ 0x5bd1_e995);
    let mut input = Input::default();
    let mut left = 0_u32;
    for _ in 0..ticks {
        if left == 0 {
            dice = crate::hash::mix(dice);
            let in_wall = matches!(game.mode(), Mode::Wall(_));
            let way = |bits: u64| [-100, 0, 100, 100, -100][(bits % 5) as usize];
            input.x = way(dice >> 8);
            input.z = way(dice >> 16);
            input.jump = dice >> 24 & 3 != 0;
            // In the wall it stays a while before it tries to get out.
            input.cross = dice >> 32 & if in_wall { 7 } else { 1 } == 0;
            left = 6 + (dice >> 40) as u32 % 40;
        }
        left -= 1;
        game.tick(input);
        if game.solved() {
            return true;
        }
    }
    false
}
