//! Rooms whose lights move. A candidate is worth something if the player gets through while the
//! light goes its way ([`crate::reel`] looks for that), and does not while it is held still, wherever
//! that is on its way, nor with the things left as they lie. Then the bot plays the solution in the
//! real game, on time, early and late: a room that wants quick fingers is thrown away.

use super::{Dice, Draft, Found, Level, Reject, Shape, Shell, shell, shuffled};
use crate::bot::{Act, Bot, Turn, wanders_out};
use crate::game::{Game, Input};
use crate::math::{P3, p2, p3};
use crate::motion::{Gait, Motion, Path};
use crate::plan::{self, has_goal, stands};
use crate::reel::{self, Hunt};
use crate::room::{Idea, Room, Thing};
use crate::scene;
use std::sync::Arc;

/// How many ticks late the bot has to get away with, or early.
const TIMINGS: [i32; 4] = [0, -9, 12, 24];
/// How many places along its way a light is held still at, to see that it has to move.
const HOLDS: u32 = 8;
/// Instead of the first of them: it alone matters, there is no use in looking for a way.
const ONLY: u32 = 100;

/// What a level with moving lights is made of.
struct Recipe {
    shape: Shape,
    /// The light that moves, by its name in the kit; the rail's lamp is there twice, along the wall
    /// and towards it.
    lights: &'static [Light],
    /// The share of rooms in which the player has to start it.
    started: f64,
    /// How many things can be moved, at least and at most.
    loose: (u32, u32),
    /// The share of rooms with another lamp that stands still.
    still: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Light {
    Along,
    Towards,
    Hoist,
    Pendulum,
    Lantern,
}

const EVERY: &[Light] = &[
    Light::Along,
    Light::Towards,
    Light::Hoist,
    Light::Pendulum,
    Light::Lantern,
];

impl Recipe {
    fn of(level: Level) -> Self {
        let shape = Shape {
            gaps: 0.5,
            twice: false,
            // More than a jump onto a shadow that stands still and one off it: only what is carried
            // gets there.
            width: (6.6, 8.2),
            high: (3.2, 3.9),
            long: (12.5, 15.0),
            second: 0.0,
        };
        let recipe = |gaps, lights, started, loose, still| Self {
            shape: Shape { gaps, ..shape },
            lights,
            started,
            loose,
            still,
        };
        match level.0 {
            10 => Self {
                shape: Shape {
                    width: (7.0, 8.8),
                    long: (12.8, 15.5),
                    ..shape
                },
                ..recipe(1.0, &[Light::Along], 0.0, (0, 0), 0.0)
            },
            11 => recipe(0.0, &[Light::Hoist, Light::Towards], 0.0, (0, 0), 0.0),
            12 => recipe(
                0.0,
                &[Light::Along, Light::Hoist, Light::Towards],
                1.0,
                (0, 0),
                0.0,
            ),
            13 => recipe(0.0, &[Light::Pendulum, Light::Lantern], 0.3, (0, 0), 0.0),
            14 => recipe(
                0.0,
                &[Light::Along, Light::Hoist, Light::Towards],
                1.0,
                (1, 1),
                0.0,
            ),
            _ => recipe(0.0, EVERY, 0.6, (1, 2), 0.4),
        }
    }
}

/// How far a light keeps from what stands in the room.
const CLEAR: f64 = 0.35;

/// Whether no thing stands in a moving light's way.
pub(super) fn way_is_clear(things: &[Thing]) -> bool {
    let mut lights = things
        .iter()
        .filter(|thing| thing.prop().light.is_some())
        .filter_map(|thing| thing.motion.as_ref());
    let sweeps: Vec<_> = (0..things.len())
        .flat_map(|i| scene::sweep(things, i))
        .collect();
    lights.all(|motion| {
        (0..=16).all(|i| {
            let at = motion.path.at(f64::from(i) / 16.0);
            let near = |part: &crate::body::Placed| {
                let off = at - part.at;
                off.x.abs() < part.half.x + CLEAR
                    && off.y.abs() < part.half.y + CLEAR
                    && off.z.abs() < part.half.z + CLEAR
            };
            !sweeps.iter().any(near)
                && things.iter().enumerate().all(|(i, thing)| {
                    let off = scene::pose(things, i, 0.0).local(at);
                    thing.prop().boxes.iter().all(|block| {
                        let gap =
                            |p: f64, middle: f64, half: f64| ((p - middle).abs() - half).max(0.0);
                        let x = gap(off.x, block.at.x, block.half.x);
                        let y = gap(off.y, block.at.y, block.half.y);
                        let z = gap(off.z, block.at.z, block.half.z);
                        x * x + y * y + z * z > CLEAR * CLEAR
                    })
                })
        })
    })
}

pub(super) fn thing(kind: &str, at: P3) -> Thing {
    Thing {
        fixed: true,
        ..Thing::new(kind, at)
    }
}

/// Whole seconds, in ticks.
pub(super) fn seconds(dice: &mut Dice, low: f64, high: f64) -> u32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let half = (dice.between(low, high) * 2.0).round() as u32;
    half * 30
}

/// Where a shadow shall go, counted along the main wall from the start's end.
pub(super) struct Aim {
    /// Where its middle is and how high its top, when it is boarded and when it is left.
    pub from: (f64, f64),
    pub to: (f64, f64),
}

impl Aim {
    pub fn new(dice: &mut Dice, shell: &Shell, light: Light) -> Self {
        let goal = &shell.draft.room.solids[shell.draft.goal];
        let (a, b) = (shell.wall.foot(goal.from).0.u, shell.wall.foot(goal.to).0.u);
        let edge = shell.along((a.min(b), a.max(b))).0;
        let high = goal.to.y;
        let low = dice.between(0.3, 1.2);
        match light {
            Light::Along | Light::Pendulum => {
                let near = edge.min(shell.floor_end);
                let from = near + dice.between(-1.6, 0.8);
                let low = if high > 0.5 {
                    dice.between(0.9, 1.4)
                } else {
                    low
                };
                Self {
                    from: (from - if high > 0.5 { 3.0 } else { 0.0 }, low),
                    to: (edge - dice.between(0.9, 2.8), low),
                }
            }
            Light::Hoist | Light::Towards => {
                let at = edge - dice.between(0.3, 2.0);
                Self {
                    from: (at, low),
                    to: (at, high - dice.between(0.0, 1.2)),
                }
            }
            Light::Lantern => {
                let at = f64::midpoint(edge, shell.floor_end.min(edge)) + dice.between(-0.6, 0.6);
                let at = if high > 0.5 {
                    edge - dice.between(0.6, 1.8)
                } else {
                    at
                };
                let top = if high > 0.5 {
                    dice.between(1.0, 1.5)
                } else {
                    low
                };
                Self {
                    from: (at, top),
                    to: (at, top),
                }
            }
        }
    }
}

/// A light, the way it goes and where a thing has to stand whose top is `top` high, for its shadow to
/// go as it is aimed. None if this draw leads nowhere.
fn aimed(dice: &mut Dice, shell: &Shell, light: Light, top: f64) -> Option<(Path, (f64, f64), P3)> {
    let Shell { length, depth, .. } = *shell;
    let ceiling = shell.draft.room.size.y;
    let aim = Aim::new(dice, shell, light);
    let place = |u: f64, y: f64, d: f64| {
        let u = shell.along((u, u)).0;
        shell.wall.point(p2(u, y), d)
    };
    let floor = (0.7, shell.floor_end - 0.6);
    let round = |v: f64| (v * 20.0).round() / 20.0;
    // The light is `far` from the wall, the thing `near`: its shadow is `k` times as far from the
    // light as itself.
    let mut far = dice.between(depth * 0.5, depth - 0.8);
    let mut near = dice.between(1.0, far - 1.2);
    let u = dice.between(floor.0, floor.1);
    let k = far / (far - near);
    // The light's place for a shadow at so and so.
    let source = |(at, high): (f64, f64)| {
        let back = |thing: f64, shadow: f64| (thing * k - shadow) / (k - 1.0);
        (back(u, at), back(top, high))
    };
    let inside =
        |(u, y): (f64, f64)| (0.6..length - 0.6).contains(&u) && (0.45..ceiling - 0.7).contains(&y);
    let (from, to) = (source(aim.from), source(aim.to));
    // A way is slow enough to read: about a metre a second at the most.
    let (path, pace) = match light {
        Light::Along => {
            let long = (to.0 - from.0).abs();
            if !inside(from) || !inside(to) || long < 2.0 {
                return None;
            }
            let (from, to) = (
                place(round(from.0), round(from.1), far),
                place(round(to.0), round(from.1), far),
            );
            (Path::Line { from, to }, (long * 0.9, long * 1.4))
        }
        Light::Hoist => {
            if !inside(from) || !inside(to) || from.1 - to.1 < 0.8 {
                return None;
            }
            let u = round(to.0);
            let (from, to) = (place(u, round(from.1), far), place(u, round(to.1), far));
            (Path::Line { from, to }, (4.0, 7.0))
        }
        Light::Towards => {
            // The nearer the lamp to the thing, the higher its shadow.
            let y = dice.between(0.45, top - 0.15);
            let times = |high: f64| (high - y) / (top - y);
            let (first, last) = (times(aim.from.1), times(aim.to.1));
            if first < 1.15 || last < first * 1.3 {
                return None;
            }
            near = depth * dice.between(0.85, 0.92) * (1.0 - 1.0 / first);
            far = near * first / (first - 1.0);
            let end = near * last / (last - 1.0);
            let at = (u * last - aim.to.0) / (last - 1.0);
            if near < 0.9 || end - near < 0.9 || !inside((at, y)) {
                return None;
            }
            let (from, to) = (
                place(round(at), y, round(far)),
                place(round(at), y, round(end)),
            );
            (Path::Line { from, to }, (4.0, 7.0))
        }
        Light::Pendulum => {
            let reach = dice.between(0.4, 0.8);
            let half = (to.0 - from.0).abs() / 2.0;
            let long = round(half / libm::sin(reach));
            let low = ceiling - 0.2 - long;
            let ends = [from.0, to.0];
            if !(1.6..ceiling - 0.9).contains(&long)
                || low < 0.6
                || ends.iter().any(|&u| !(0.6..length - 0.6).contains(&u))
            {
                return None;
            }
            let path = Path::Swing {
                pivot: place(round(f64::midpoint(from.0, to.0)), ceiling - 0.2, far),
                length: long,
                reach,
                along: shell.wall.right,
                pushed: false,
            };
            (path, (6.0, 9.0))
        }
        Light::Lantern => {
            if !inside(from) {
                return None;
            }
            let open = (dice.between(0.9, 1.5), 1.7);
            let at = place(round(from.0), round(from.1), far);
            (Path::Turn { at, open }, (10.0, 16.0))
        }
    };
    (floor.0..=floor.1).contains(&u).then_some(())?;
    Some((path, pace, place(u, 0.0, round(near))))
}

impl Light {
    fn kind(self) -> &'static str {
        match self {
            Self::Along | Self::Towards => "lamp.trolley",
            Self::Hoist => "lamp.hoist",
            Self::Pendulum => "lamp.pendulum",
            Self::Lantern => "lamp.turning",
        }
    }

    /// The share of its rooms with a gap in the floor.
    fn gaps(self) -> f64 {
        match self {
            Self::Along | Self::Pendulum => 0.85,
            Self::Lantern => 0.6,
            Self::Hoist | Self::Towards => 0.0,
        }
    }
}

pub(super) fn motion(dice: &mut Dice, path: Path, pace: (f64, f64), started: bool) -> Motion {
    let gait = match path {
        Path::Line { .. } if started => Gait::Once {
            lead: seconds(dice, 3.0, 5.0),
            travel: seconds(dice, pace.0.max(3.0), pace.1.max(3.0)),
        },
        Path::Line { .. } => Gait::Shuttle {
            travel: seconds(dice, pace.0.max(3.0), pace.1.max(3.0)),
            rest: seconds(dice, 1.0, 2.0),
        },
        _ => Gait::Round {
            period: seconds(dice, pace.0, pace.1),
        },
    };
    Motion {
        path,
        gait,
        clock: 0,
        running: !started,
        back: false,
        waits: false,
    }
}

/// The light that moves with the thing it is for, so that its shadow leads to the goal.
fn design(dice: &mut Dice, shell: &mut Shell, light: Light, started: bool) -> Option<()> {
    const TRIES: u32 = 120;
    const ANY: [&str; 6] = ["crate", "drum", "steps", "hand", "arch", "crate"];
    for _ in 0..TRIES {
        let mut new = thing(dice.pick(&ANY), P3::default());
        if new.prop().turns {
            new.turn = dice.pick(&[0, 0, 2, 4, 6]);
        }
        let corners = new.prop().casts.iter().flatten();
        let top = corners.map(|p| p.y).fold(0.0, f64::max);
        let Some((path, pace, at)) = aimed(dice, shell, light, top) else {
            continue;
        };
        new.at = at;
        if !put(shell, new, 0.3) {
            continue;
        }
        let mut lamp = thing(light.kind(), P3::default());
        lamp.fixed = !started;
        lamp.motion = Some(motion(dice, path, pace, started));
        // Its clockwork stands towards the front, where one gets to it.
        let (end, depth) = (shell.floor_end, shell.depth);
        let placed = (0..6).any(|_| {
            lamp.at = shell.near(dice, (0.7, end - 0.7), (depth * 0.5, depth - 0.6));
            put(shell, lamp.clone(), 0.35)
        });
        if placed {
            let things = going(&shell.draft.room.things);
            let good = light == Light::Lantern || promises(&shell.draft, &things);
            if good && way_is_clear(&things) {
                return Some(());
            }
            shell.draft.room.things.pop();
        }
        shell.draft.room.things.pop();
    }
    None
}

/// Draws a candidate; none if its things do not fit into it. What can be moved stands somewhere else
/// than where it is of use, which is given too.
pub(super) fn draft(dice: &mut Dice, level: Level) -> Option<(Draft, Vec<Thing>)> {
    const ANY: [&str; 5] = ["crate", "drum", "steps", "hand", "arch"];
    let recipe = Recipe::of(level);
    let light = dice.pick(recipe.lights);
    let shape = Shape {
        gaps: light.gaps().max(recipe.shape.gaps),
        ..recipe.shape
    };
    let mut shell = shell(dice, shape);
    let goal = shell.draft.room.solids[shell.draft.goal].to.y;
    if shell.draft.room.size.y < goal + 1.7 {
        return None;
    }
    let (length, depth, floor_end) = (shell.length, shell.depth, shell.floor_end);
    let started = dice.chance(recipe.started);
    design(dice, &mut shell, light, started)?;
    let (low, high) = recipe.loose;
    let loose = if dice.chance(0.5) { low } else { high };
    let others = u32::from(dice.chance(0.5)) + u32::from(dice.chance(0.2));
    for i in 1..=others.max(loose.saturating_sub(1)) {
        let placed = (0..12).any(|_| {
            let at = shell.near(dice, (0.7, floor_end - 0.7), (1.0, depth * 0.5));
            let mut new = thing(dice.pick(&ANY), at);
            if new.prop().turns {
                new.turn = dice.pick(&[0, 0, 2, 4, 6]);
            }
            new.fixed = i >= loose;
            put(&mut shell, new, 0.3)
        });
        if !placed {
            return None;
        }
    }
    if dice.chance(recipe.still) || light == Light::Lantern {
        let kind = dice.pick(&["lamp.stand", "lamp.low", "lamp.stand"]);
        let placed = (0..12).any(|_| {
            let u = (0.7, length.min(floor_end) - 0.7);
            let at = shell.near(dice, u, (depth * 0.5, depth - 0.8));
            put(&mut shell, thing(kind, at), 0.35)
        });
        if !placed {
            return None;
        }
    }
    shell.draft.room.things[0].fixed = loose == 0;
    if !way_is_clear(&shell.draft.room.things) {
        return None;
    }
    let solved = shell.draft.room.things.clone();
    if loose > 0 {
        shell.draft.room.things = (0..20).find_map(|_| {
            let things = shuffled(dice, &shell.draft, 1.0)?;
            (things[0] != solved[0] && way_is_clear(&things)).then_some(things)
        })?;
    }
    let room = &shell.draft.room;
    let start = (0..20).find_map(|_| {
        let at = shell.near(dice, (0.6, (floor_end * 0.6).max(1.2)), (1.2, depth - 0.8));
        plan::is_free(room, &room.things, at, 0.5, None).then_some(at)
    })?;
    shell.draft.room.start = start;
    Some((shell.draft, solved))
}

/// Whether some thing's shadow can be got onto at one moment and leads near the goal at another, as far
/// as its outline tells. Most candidates fail at this, and it costs next to nothing.
pub(super) fn promises(draft: &Draft, things: &[Thing]) -> bool {
    /// Moments looked at along the light's way.
    const MOMENTS: u32 = 13;
    let wall = &draft.walls[0];
    let solid = |i: usize| {
        let solid = &draft.room.solids[i];
        let (a, b) = (wall.foot(solid.from).0.u, wall.foot(solid.to).0.u);
        (a.min(b), a.max(b), solid.to.y)
    };
    let (start, goal) = (solid(draft.start), solid(draft.goal));
    let gap = |a: (f64, f64), b: (f64, f64)| (b.0 - a.1).max(a.0 - b.1).max(0.0);
    let moments: Vec<Vec<(f64, f64, f64)>> = (0..MOMENTS)
        .map(|i| {
            let held = held(things, f64::from(i) / f64::from(MOMENTS - 1));
            let (of, lights) = scene::lights(&held);
            let moving = of.iter().position(|&i| held[i].motion.is_some());
            let light = lights.get(moving.unwrap_or(0));
            let cast = |i: usize| {
                let pose = scene::pose(&held, i, 0.0);
                let shadows = held[i].prop().casts.iter().filter_map(|piece| {
                    let corners: Vec<P3> = piece.iter().map(|&p| pose.place(p)).collect();
                    Some(light?.cast(wall, &corners)?.bounds())
                });
                shadows.fold((f64::MAX, f64::MIN, f64::MIN), |all, (low, high)| {
                    (all.0.min(low.u), all.1.max(high.u), all.2.max(high.v))
                })
            };
            (0..held.len()).map(cast).collect()
        })
        .collect();
    let on = |&(from, to, top): &(f64, f64, f64)| {
        (start.2 - 0.2..start.2 + 1.8).contains(&top) && gap((from, to), (start.0, start.1)) < 1.5
    };
    let off = |&(from, to, top): &(f64, f64, f64)| {
        (goal.2 - 1.4..goal.2 + 2.0).contains(&top) && gap((from, to), (goal.0, goal.1)) < 2.0
    };
    let repeats = things
        .iter()
        .any(|thing| thing.motion.is_some_and(|m| m.repeats()));
    (0..things.len()).any(|i| {
        let ons = moments.iter().position(|moment| on(&moment[i]));
        let offs = moments.iter().rposition(|moment| off(&moment[i]));
        matches!((ons, offs), (Some(on), Some(off)) if repeats || on < off)
    })
}

/// Puts a thing into the room if it fits there.
pub(super) fn put(shell: &mut Shell, new: Thing, margin: f64) -> bool {
    let things = &mut shell.draft.room.things;
    things.push(new);
    let last = things.len() - 1;
    let fits = stands(&shell.draft.room, &shell.draft.room.things, last, margin);
    if !fits {
        shell.draft.room.things.pop();
    }
    fits
}

/// The things with everything that moves held still at a share of its way.
pub(super) fn held(things: &[Thing], share: f64) -> Vec<Thing> {
    let mut things = things.to_vec();
    for motion in things.iter_mut().filter_map(|thing| thing.motion.as_mut()) {
        *motion = motion.held(share);
    }
    things
}

/// Where along its way a light is held still, to see that it has to go: what goes to and fro
/// everywhere, or one had only to hop on and off at the right moment; what is started at both ends,
/// where it stands before and after; what swings or turns as it hangs at first.
fn shares(things: &[Thing], boards: bool) -> Vec<f64> {
    // What one steps out onto has to come there: at the other end it may as well stand.
    if boards {
        return vec![0.0];
    }
    let mut motions = things.iter().filter_map(|thing| thing.motion);
    match motions.next().map(|motion| motion.gait) {
        Some(Gait::Once { .. }) => vec![0.0, 1.0],
        Some(Gait::Round { .. }) => vec![0.0],
        // A table is a bridge at some angle: one waits for it.
        _ if things.iter().any(|thing| {
            (thing.motion).is_some_and(|motion| matches!(motion.path, Path::Wheel { .. }))
        }) =>
        {
            vec![0.0]
        }
        _ => (0..HOLDS)
            .map(|i| f64::from(i) / f64::from(HOLDS - 1))
            .collect(),
    }
}

/// The things with every clockwork started.
pub(super) fn going(things: &[Thing]) -> Vec<Thing> {
    let mut things = things.to_vec();
    for motion in things.iter_mut().filter_map(|thing| thing.motion.as_mut()) {
        motion.start();
    }
    things
}

enum Task {
    /// Whether the room holds with the things so arranged and the light held at this one of its
    /// places: at first the one it has before it is started.
    Hold(u32, Vec<Thing>),
    /// Looking for a way with things so arranged.
    Hunt(Box<Hunt>, Vec<Thing>),
    /// Whether it holds with the light going and the things left alone.
    Leave,
    /// Whether this one of two motions does it alone, while the other is held.
    Alone(usize),
    /// The bot plays, for one of the [`TIMINGS`] after the other.
    Try(usize, Box<Trial>),
}

struct Trial {
    bot: Bot,
    game: Game,
    tape: Vec<Input>,
}

/// A candidate being looked at.
pub(super) struct Watch {
    draft: Draft,
    /// How things are to lie, as it was designed: the first arrangement tried.
    solved: Vec<Thing>,
    room: Arc<Room>,
    level: Level,
    /// The thing onto which one steps out of the wall, if that is the way.
    board: Option<usize>,
    /// The arrangement to begin with is known to be good, and the room to hold.
    trusted: Option<u32>,
    drawn: u32,
    hits: u32,
    /// Which draw the best arrangement was, and the arrangement.
    best: Option<(u32, Vec<Thing>)>,
    task: Option<Task>,
    solution: Vec<Input>,
    ideas: Vec<Idea>,
}

/// What became of a candidate.
pub(super) enum Verdict {
    Rejected(Reject),
    Good(Box<Good>),
}

pub(super) struct Good {
    pub room: Room,
    pub acts: Vec<Act>,
    pub tape: Vec<Input>,
    pub changes: usize,
    pub share: f64,
    pub draw: u32,
}

impl Watch {
    pub fn new(
        (draft, solved): (Draft, Vec<Thing>),
        board: Option<usize>,
        level: Level,
        trusted: Option<u32>,
    ) -> Self {
        Self {
            room: Arc::new(draft.room.clone()),
            draft,
            solved,
            level,
            board,
            trusted,
            drawn: 0,
            hits: 0,
            best: None,
            task: None,
            solution: Vec::new(),
            ideas: Vec::new(),
        }
    }

    /// The number of the surface one is to come out on.
    fn onto(&self, things: &[Thing]) -> usize {
        let top = |i| plan::top_of(&self.room, things, i);
        self.board.map_or(self.draft.goal, top)
    }

    fn is_loose(&self) -> bool {
        let mut things = self.room.things.iter();
        things.any(|thing| !thing.fixed && thing.motion.is_none())
    }

    /// How many arrangements are tried.
    fn draws(&self) -> u32 {
        if self.is_loose() { 10 } else { 1 }
    }

    /// Does a small piece of the work.
    pub fn work(&mut self, dice: &mut Dice) -> Option<Verdict> {
        match self.task.take() {
            None => return self.next_draw(dice),
            Some(Task::Hold(number, things)) => return self.hold(number, things),
            Some(Task::Hunt(mut hunt, things)) => match hunt.work() {
                None => self.task = Some(Task::Hunt(hunt, things)),
                Some(None) => {}
                Some(Some(_)) => {
                    self.hits += 1;
                    self.best.get_or_insert((self.drawn - 1, things));
                }
            },
            Some(Task::Leave) => {
                let things = going(&self.room.things);
                let walls = &self.draft.walls;
                let open = reel::reachable(&self.room, walls, &things, self.room.start);
                if has_goal(&self.room, &open) {
                    return Some(Verdict::Rejected(Reject::Shortcut));
                }
                self.task = Some(Task::Alone(0));
            }
            Some(Task::Alone(number)) => {
                if self.passes_alone(number) {
                    return Some(Verdict::Rejected(Reject::Still));
                }
            }
            Some(Task::Try(number, trial)) => return self.play(number, trial),
        }
        None
    }

    /// Whether the room is passable with only one of two motions going, the other standing where it
    /// begins; it goes on to the bot when each has been looked at.
    fn passes_alone(&mut self, number: usize) -> bool {
        let things = going(self.best.as_ref().map_or(&self.solved, |best| &best.1));
        let moving: Vec<usize> = (0..things.len())
            .filter(|&i| things[i].motion.is_some())
            .collect();
        let both = self.level.ideas().contains(&Idea::Both) && moving.len() > 1;
        if !both || number == moving.len() {
            self.try_out(0);
            return false;
        }
        let goes = moving[number];
        let mut alone = held(&things, 0.0);
        alone[goes] = things[goes].clone();
        let open = reel::reachable(&self.room, &self.draft.walls, &alone, self.room.start);
        self.task = Some(Task::Alone(number + 1));
        has_goal(&self.room, &open)
    }

    fn hold(&mut self, number: u32, things: Vec<Thing>) -> Option<Verdict> {
        if number > ONLY {
            return None;
        }
        if number == HOLDS {
            let me = self.standing(&things);
            let (from, onto) = (self.draft.start, self.onto(&things));
            let hunt = Hunt::new(&self.room, &going(&things), me, from, onto);
            self.task = Some(Task::Hunt(Box::new(hunt), things));
            return None;
        }
        let shares = shares(&things, self.board.is_some());
        let share = shares[(number % ONLY) as usize];
        let (walls, held) = (&self.draft.walls, held(&things, share));
        let open = plan::reachable(&self.room, walls, &held, self.room.start);
        if !has_goal(&self.room, &open) {
            let last = number % ONLY + 1 == u32::try_from(shares.len()).unwrap_or(HOLDS);
            let next = if last {
                number / ONLY * ONLY + HOLDS
            } else {
                number + 1
            };
            self.task = Some(Task::Hold(next, things));
        } else if number.is_multiple_of(ONLY) || !self.is_loose() {
            // However the things lie, nobody gets through without the motion.
            return Some(Verdict::Rejected(Reject::Still));
        }
        None
    }

    fn next_draw(&mut self, dice: &mut Dice) -> Option<Verdict> {
        if self.drawn == self.draws() || self.trusted.is_some_and(|draw| self.drawn > draw) {
            if self.best.is_none() {
                return Some(Verdict::Rejected(Reject::Unsolved));
            }
            let many = f64::from(self.hits) > 0.7 * f64::from(self.drawn);
            if self.trusted.is_some() {
                self.try_out(0);
            } else if !self.is_loose() {
                self.task = Some(Task::Alone(0));
            } else if many {
                return Some(Verdict::Rejected(Reject::Easy));
            } else {
                self.task = Some(Task::Leave);
            }
            return None;
        }
        // Others are only drawn to see whether any would do.
        if self.trusted.is_none() && self.hits == 0 && self.drawn >= 1 {
            return Some(Verdict::Rejected(Reject::Unsolved));
        }
        let number = self.drawn;
        self.drawn += 1;
        let things = if number > 0 {
            self.another(dice)
        } else {
            Some(self.solved.clone())
        };
        if self.trusted.is_some_and(|draw| draw != number) {
            return None;
        }
        let things = things.filter(|things| {
            way_is_clear(things) && super::carried::ways_are_clear(&self.room, things)
        })?;
        if self.is_loose() && things == self.room.things {
            return None;
        }
        let blinks = things.iter().any(|thing| thing.kind == "lamp.turning");
        // What turns, and what goes along the wall between two others, only a search can tell.
        let turns = |thing: &Thing| {
            let motion = thing.motion.as_ref().map(|motion| motion.path);
            let along = matches!(motion, Some(Path::Line { from, to })
                if self.draft.walls[0].foot(from).0.u.to_bits() != self.draft.walls[0].foot(to).0.u.to_bits());
            matches!(thing.kind.as_str(), "carrier.table" | "carrier.swing")
                || thing.kind == "carrier.cart" && along
        };
        let blinks = blinks
            || self.board.is_some()
            || things.iter().any(turns)
            || self.level.ideas().contains(&Idea::Both);
        let worth = blinks || promises(&self.draft, &things);
        if self.trusted.is_some() {
            self.best = Some((number, things));
            return None;
        }
        // What leads nowhere with the motion may still do so without it.
        if worth || self.is_loose() {
            self.task = Some(Task::Hold(if worth { 0 } else { ONLY }, things));
        }
        None
    }

    /// Another arrangement: other things on an empty deck, or everything loose elsewhere.
    fn another(&self, dice: &mut Dice) -> Option<Vec<Thing>> {
        let Some(on) = self.solved.iter().find_map(|thing| thing.on) else {
            return shuffled(dice, &self.draft, 0.75);
        };
        let mut things = self.room.things.clone();
        let loose: Vec<usize> = (0..things.len())
            .filter(|&i| !things[i].fixed && things[i].motion.is_none() && things[i].on.is_none())
            .collect();
        if loose.is_empty() {
            return shuffled(dice, &self.draft, 0.75);
        }
        let thing = &mut things[dice.pick(&loose)];
        thing.at = self.solved.iter().find(|thing| thing.on.is_some())?.at;
        thing.on = Some(on);
        if thing.prop().turns {
            thing.turn = dice.pick(&[0, 2, 4, 6]);
        }
        let thing = thing.clone();
        let deck = things[on].prop().deck.as_ref()?;
        scene::bears(deck, &thing).then_some(things)
    }

    /// Where the player is when everything is arranged and started.
    fn standing(&self, things: &[Thing]) -> P3 {
        let started = |thing: &&Thing| thing.motion.is_some() && !thing.fixed;
        let moved = |(now, was): (&Thing, &Thing)| {
            (now != was).then(|| now.on.map_or(now.at, |_| self.room.start))
        };
        things.iter().find(started).map_or_else(
            || {
                let mut moved = things.iter().zip(&self.room.things).filter_map(moved);
                moved.next_back().unwrap_or(self.room.start)
            },
            |thing| p3(thing.at.x, 0.0, thing.at.z),
        )
    }

    /// The changes to the room, in their order.
    fn changes(&self) -> Vec<Act> {
        let Some((_, things)) = &self.best else {
            return Vec::new();
        };
        let moved = (0..things.len()).filter(|&i| things[i] != self.room.things[i]);
        let mut acts: Vec<Act> = moved
            .map(|i| match things[i].on {
                Some(on) => Act::Load {
                    thing: i,
                    on,
                    turn: things[i].turn,
                },
                None => Act::Put {
                    thing: i,
                    at: things[i].at,
                    turn: things[i].turn,
                },
            })
            .collect();
        let started = |(i, thing): (usize, &Thing)| {
            (thing.motion.is_some() && !thing.fixed).then_some(Act::Start { thing: i })
        };
        acts.extend(things.iter().enumerate().filter_map(started));
        acts
    }

    fn acts(&self) -> Vec<Act> {
        let mut acts = self.changes();
        let things = self.best.as_ref().map_or(&self.solved, |best| &best.1);
        acts.push(Act::Cross {
            from: self.draft.start,
            onto: self.onto(things),
        });
        if self.board.is_some() {
            acts.push(Act::Climb {
                onto: self.draft.goal,
            });
        }
        acts.push(Act::Walk {
            to: plan::goal_foot(&self.room),
        });
        acts
    }

    fn try_out(&mut self, number: usize) {
        let trial = Trial {
            bot: Bot::new(self.acts()).late(TIMINGS[number]),
            game: Game::new(Arc::clone(&self.room)),
            tape: Vec::new(),
        };
        self.task = Some(Task::Try(number, Box::new(trial)));
    }

    fn play(&mut self, number: usize, mut trial: Box<Trial>) -> Option<Verdict> {
        let why = if number == 0 {
            Reject::Clumsy
        } else {
            Reject::Tight
        };
        for _ in 0..60 {
            match trial.bot.next(&trial.game) {
                Ok(Turn::Do(input)) => {
                    trial.tape.push(input);
                    trial.game.tick(input);
                }
                Ok(Turn::Think) => break,
                Ok(Turn::Done) | Err(_) => return Some(Verdict::Rejected(why)),
            }
            if trial.game.solved() {
                break;
            }
        }
        if !trial.game.solved() {
            self.task = Some(Task::Try(number, trial));
            return None;
        }
        if number == 0 {
            self.ideas = self.lessons(&trial.bot);
            let needed = self.level.ideas().iter();
            if !needed.clone().all(|idea| self.ideas.contains(idea)) {
                return Some(Verdict::Rejected(Reject::Shortcut));
            }
            self.solution = trial.tape;
        }
        // What the store vouches for has passed the other timings before.
        if number + 1 < TIMINGS.len() && self.trusted.is_none() {
            self.try_out(number + 1);
            return None;
        }
        let mut room = self.draft.room.clone();
        room.ideas.clone_from(&self.ideas);
        // Who touches nothing does not get out by accident.
        let strays = |i| wanders_out(&room, i, 1200);
        if self.trusted.is_none() && self.level >= Level::CARRIED && (0..4).any(strays) {
            return Some(Verdict::Rejected(Reject::Untouched));
        }
        Some(Verdict::Good(Box::new(Good {
            room,
            acts: self.acts(),
            tape: std::mem::take(&mut self.solution),
            changes: self.changes().len(),
            share: f64::from(self.hits) / f64::from(self.drawn),
            draw: self.best.as_ref().map_or(0, |best| best.0),
        })))
    }

    /// What the solution makes use of.
    fn lessons(&self, bot: &Bot) -> Vec<Idea> {
        let mut found = Found {
            things: self
                .best
                .as_ref()
                .map(|best| best.1.clone())
                .unwrap_or_default(),
            first: Vec::new(),
            then: Vec::new(),
        };
        let moved = |&i: &usize| found.things[i] != self.room.things[i];
        found.first = (0..found.things.len()).filter(moved).collect();
        let mut ideas = super::ideas(&self.room, &found, self.level);
        if bot.carried > 1.0 {
            ideas.push(Idea::Ride);
        }
        if bot.lifted > 0.6 {
            ideas.push(Idea::Rise);
        }
        let motions = || {
            self.room
                .things
                .iter()
                .filter(|thing| thing.motion.is_some())
        };
        if motions().any(|t| {
            matches!(
                t.motion,
                Some(Motion {
                    gait: Gait::Round { .. },
                    ..
                })
            )
        }) {
            ideas.push(Idea::Rhythm);
        }
        if motions().any(|thing| !thing.fixed) {
            ideas.push(Idea::Start);
        }
        for motion in motions().filter(|t| t.prop().deck.is_some()) {
            ideas.push(match motion.motion.map(|motion| motion.path) {
                Some(Path::Wheel { .. }) => Idea::Whirl,
                Some(Path::Line { from, to }) if (from.y - to.y).abs() < 0.1 => Idea::Travel,
                _ => Idea::Hoist,
            });
        }
        if motions().count() > 1 {
            ideas.push(Idea::Both);
        }
        if self.board.is_some() {
            ideas.push(Idea::Board);
        }
        if (0..found.things.len()).any(|i| found.things[i].on != self.room.things[i].on) {
            ideas.push(Idea::Load);
        }
        ideas.sort_unstable();
        ideas.dedup();
        ideas
    }
}
