//! Candidates in which a cast moves: on a cart, a turning table, a platform that rises or swings.
//! It is drawn so that its shadow leads to the goal while a lamp stands still, or moves in step;
//! [`super::moving`] then looks whether it does, as with the lights that move.

use super::moving::{Aim, Light, motion, promises, put, seconds, thing};
use super::{Dice, Draft, Level, Shape, Shell, shell};
use crate::math::{P3, p2, p3};
use crate::motion::{Gait, Motion, Path};
use crate::plan::{self, stands};
use crate::room::{Room, Thing};
use crate::scene;

/// What carries the cast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Carrier {
    /// A cart along the wall, and one from the wall towards the lamp.
    Along,
    Towards,
    Hoist,
    Swing,
    Table,
    /// A cart close to the wall, or a hoist, onto whose load one steps out of the wall.
    Ferry,
    Lift,
}

struct Recipe {
    carriers: &'static [Carrier],
    /// The shares of rooms in which the player has to start it, and has to load it.
    started: f64,
    loaded: f64,
    /// The share of rooms whose lamp moves as well.
    double: f64,
}

impl Recipe {
    fn of(level: Level) -> Self {
        use Carrier::{Along, Ferry, Hoist, Lift, Swing, Table, Towards};
        let recipe = |carriers, started, loaded, double| Self {
            carriers,
            started,
            loaded,
            double,
        };
        match level.0 {
            16 => recipe(&[Along], 0.0, 0.0, 0.0),
            17 => recipe(&[Table], 0.0, 0.0, 0.0),
            18 => recipe(&[Hoist, Swing, Swing, Towards, Towards], 0.0, 0.0, 0.0),
            19 => recipe(&[Ferry, Ferry, Lift], 0.5, 0.0, 0.0),
            20 => recipe(&[Along, Hoist, Towards, Table], 1.0, 1.0, 0.0),
            21 => recipe(&[Hoist], 0.0, 0.0, 1.0),
            _ => recipe(
                &[Along, Hoist, Towards, Table, Swing, Ferry, Lift],
                0.7,
                0.5,
                0.25,
            ),
        }
    }
}

/// A candidate, how its things have to lie, and the carrier onto whose load one steps out if that is
/// its way.
pub(super) struct Drawn {
    pub draft: Draft,
    pub solved: Vec<Thing>,
    pub board: Option<usize>,
}

/// How far what moves keeps from everything else.
const APART: f64 = 0.12;
/// A platform's place at its lowest.
const LOW: f64 = 0.25;

/// Whether no carrier meets anything on its way, whatever moment it is.
pub(super) fn ways_are_clear(room: &Room, things: &[Thing]) -> bool {
    use crate::body::Placed;
    let solids: Vec<Placed> = (room.solids.iter())
        .map(|solid| Placed::between(solid.from, solid.to))
        .collect();
    let size = room.size;
    (0..things.len()).all(|i| {
        let Some(motion) = things[i].motion.filter(|_| things[i].prop().deck.is_some()) else {
            return true;
        };
        let mut others = Vec::new();
        for j in 0..things.len() {
            let (own, deck) = scene::placed(things, j, 0.0);
            if scene::root(things, j) != i || i == j {
                others.extend(own);
            }
            if i != j {
                others.extend(deck);
            }
        }
        let mut now = things.to_vec();
        (0..=24).all(|moment| {
            now[i].motion = Some(motion.held(f64::from(moment) / 24.0));
            scene::carried(&now, i, 0.0).iter().all(|part| {
                let (x, z) = part.extent();
                let inside = part.at.x > x + 0.05
                    && part.at.z > z + 0.05
                    && part.at.x < size.x - x - 0.05
                    && part.at.z < size.z - z - 0.05
                    && part.at.y + part.half.y < size.y - 0.3;
                inside
                    && others.iter().all(|other| !part.meets(other, APART))
                    && solids.iter().all(|solid| !part.meets(solid, -0.011))
            })
        })
    })
}

/// The lamps one can stand a cast before, and how high each burns.
const LAMPS: [(&str, f64); 4] = [
    ("lamp.stand", 1.6),
    ("lamp.low", 0.6),
    ("lamp.stand", 1.6),
    ("lamp.lantern", 0.2),
];

/// What a carrier's way is to be.
struct Way {
    path: Path,
    /// The least and most seconds it takes, and how long it rests.
    pace: (f64, f64),
    rest: (f64, f64),
    /// The lamp: its kind, its place and how high it burns; and where that goes if it goes.
    lamp: (&'static str, P3),
    goes: Option<Path>,
    /// A cast that stands still, the first step up to a shadow that is too high to jump onto.
    stone: Option<Thing>,
}

fn round(v: f64) -> f64 {
    (v * 20.0).round() / 20.0
}

/// How high a cast is, and how far it reaches to either side along the wall.
fn size(cast: &Thing, wall: &crate::shadow::Wall) -> (f64, f64) {
    let pose = crate::body::Pose::new(P3::default(), cast.turn);
    let corners = || cast.prop().casts.iter().flatten().map(|&p| pose.place(p));
    let along = |p: P3| (p.x * wall.right.x + p.z * wall.right.z).abs();
    (
        corners().map(|p| p.y).fold(0.0, f64::max),
        corners().map(along).fold(0.0, f64::max),
    )
}

/// The way of a carrier with a cast whose top is `top` above its deck's foot, so that its shadow goes
/// as it is aimed. None if this draw leads nowhere.
#[allow(clippy::too_many_lines)]
fn aimed(
    dice: &mut Dice,
    shell: &Shell,
    carrier: Carrier,
    (top, wide): (f64, f64),
    double: bool,
) -> Option<Way> {
    let Shell {
        length,
        depth,
        floor_end,
        ..
    } = *shell;
    let ceiling = shell.draft.room.size.y;
    let place = |u: f64, y: f64, d: f64| {
        let u = shell.along((u, u)).0;
        shell.wall.point(p2(u, y), d)
    };
    let floor = (0.95, floor_end - 0.95);
    let on_floor = |u: f64| (floor.0..=floor.1).contains(&u);
    let (kind, high) = dice.pick(&LAMPS);
    let at = dice.between(0.7, (floor_end - 0.7).min(length - 0.7));
    let far = dice.between(depth * 0.45, depth - 0.7);
    let aim = |dice: &mut Dice, light| Aim::new(dice, shell, light);
    let goal = &shell.draft.room.solids[shell.draft.goal];
    let (a, b) = (shell.wall.foot(goal.from).0.u, shell.wall.foot(goal.to).0.u);
    let edge = shell.along((a.min(b), a.max(b))).0;
    // Between the wall and a thing one has to get by.
    let near = |k: f64| {
        let near = round(far * (1.0 - 1.0 / k));
        (near >= 1.35 && far - near >= 1.0).then_some(near)
    };
    let back = |shadow: f64, lamp: f64, k: f64| lamp + (shadow - lamp) / k;
    let still = (kind, place(at, 0.0, far));
    if double {
        // The thing goes up and the lamp along: its shadow does both, and neither alone gets there.
        let k = dice.between(1.4, 2.6);
        let near = near(k)?;
        let k = far / (far - near);
        let end = edge - wide * k - dice.between(0.1, 1.2);
        let from = end - dice.between(2.6, 5.0);
        let (low, last) = (dice.between(0.5, 1.4), goal.to.y - dice.between(0.3, 1.2));
        // What is as high as the lamp at first, and how far up the thing goes for its shadow's way.
        let y = round(((LOW + top) * k - low) / (k - 1.0));
        let rise = round((last - low) / k);
        let u = round(dice.between(floor.0, floor.1));
        let lamp = |shadow: f64| round((u * k - shadow) / (k - 1.0));
        let (a, b) = (lamp(from), lamp(end));
        let inside =
            |u: f64| (0.6..length - 0.6).contains(&u) && (0.45..ceiling - 0.7).contains(&y);
        if !inside(a) || !inside(b) || !(0.5..2.6).contains(&rise) {
            return None;
        }
        let pace = (a - b).abs().max(4.0);
        return Some(Way {
            path: Path::Line {
                from: place(u, LOW, near),
                to: place(u, LOW + rise, near),
            },
            pace: (pace, pace * 1.4),
            rest: (1.0, 2.0),
            lamp: ("lamp.trolley", P3::default()),
            goes: Some(Path::Line {
                from: place(a, y, far),
                to: place(b, y, far),
            }),
            stone: None,
        });
    }
    // How many times as high above the lamp as the thing's top its shadow's is.
    let times = |shadow: f64, top: f64| {
        let k = (shadow - high) / (top - high);
        (1.2..4.5).contains(&k).then_some(k)
    };
    let mut stone = None;
    let (path, pace, rest) = match carrier {
        Carrier::Along | Carrier::Swing => {
            let top = if carrier == Carrier::Swing {
                LOW + top
            } else {
                top
            };
            // Too high to jump onto from the floor, and too far from the first step or from the
            // ledge wherever it stops: it has to go.
            let last = goal.to.y - dice.between(0.8, 1.5);
            let near = near(times(last, top)?)?;
            let k = far / (far - near);
            let first = last - dice.between(0.9, 1.5);
            let half = wide * k;
            let to = edge - half - dice.between(0.2, 1.3);
            let from = to - dice.between(2.0, 4.5);
            let stood = from - half - dice.between(0.2, 1.3);
            let at = round(f64::midpoint(from, to) + dice.between(-1.0, 1.0));
            let kind = dice.pick(&["crate", "drum", "steps", "crate"]);
            let mut new = thing(kind, P3::default());
            if new.prop().turns {
                new.turn = dice.pick(&[0, 2, 4, 6]);
            }
            let (its, over) = size(&new, &shell.wall);
            let times = (first - high) / (its - high);
            let near_by = round(far * (1.0 - 1.0 / times));
            if !(0.7..1.75).contains(&first)
                || !(1.1..4.0).contains(&times)
                || !(0.75..near - 1.2).contains(&near_by)
                || !(0.7..length - 0.7).contains(&at)
            {
                return None;
            }
            let u = round(back(stood - over * times, at, times));
            if !(0.7..floor_end - 0.7).contains(&u) {
                return None;
            }
            new.at = place(u, 0.0, near_by);
            stone = Some((new, place(at, 0.0, far)));
            let (from, to) = (round(back(from, at, k)), round(back(to, at, k)));
            let long = (to - from).abs();
            if !on_floor(from) || !on_floor(to) || long < 1.0 {
                return None;
            }
            if carrier == Carrier::Along {
                let path = Path::Line {
                    from: place(from, 0.0, near),
                    to: place(to, 0.0, near),
                };
                (path, (long * 1.6, long * 2.4), (1.0, 2.0))
            } else {
                // It hangs in the middle of its way.
                let hangs = ceiling - 0.33 - LOW;
                let reach = long / 2.0 / hangs;
                if !(0.12..0.5).contains(&reach) {
                    return None;
                }
                let path = Path::Swing {
                    pivot: place(f64::midpoint(from, to), ceiling - 0.33, near),
                    length: hangs,
                    reach: (reach * 50.0).round() / 50.0,
                    along: shell.wall.right,
                    pushed: true,
                };
                (path, (5.0, 8.0), (0.0, 0.0))
            }
        }
        Carrier::Towards => {
            let aim = aim(dice, Light::Towards);
            let low = dice.between(0.9, 1.7);
            let last = goal.to.y - dice.between(0.5, 1.5);
            let (first, last) = (times(low, top)?, times(last, top)?);
            if last < first * 1.3 {
                return None;
            }
            let (first, end) = (near(first)?, near(last)?);
            let u = round(back(aim.to.0, at, far / (far - end)));
            if !on_floor(u) || end - first < 0.8 {
                return None;
            }
            let path = Path::Line {
                from: place(u, 0.0, first),
                to: place(u, 0.0, end),
            };
            (path, (4.0, 7.0), (1.0, 2.0))
        }
        Carrier::Hoist => {
            let aim = aim(dice, Light::Hoist);
            let near = near(dice.between(1.35, 2.6))?;
            let k = far / (far - near);
            let low = high + (LOW + top - high) * k;
            let end = round(high + (aim.to.1 - high) / k - top);
            let u = round(back(aim.to.0, at, k));
            if !on_floor(u) || !(0.3..1.7).contains(&low) || !(LOW + 0.6..2.6).contains(&end) {
                return None;
            }
            let path = Path::Line {
                from: place(u, LOW, near),
                to: place(u, end, near),
            };
            (path, (4.0, 7.0), (1.0, 2.0))
        }
        Carrier::Table => {
            // Broadside it reaches from a jump off the floor to a jump before the goal.
            let near = near(dice.between(1.5, 3.6))?;
            let shadow = if goal.to.y > 0.5 {
                edge - dice.between(1.6, 4.4)
            } else {
                f64::midpoint(edge, floor_end) + dice.between(-0.6, 0.6)
            };
            let u = round(back(shadow, at, far / (far - near)));
            if !on_floor(u) {
                return None;
            }
            let quarter = std::f64::consts::FRAC_PI_2;
            // Broadside to the wall is an angle of 0 on the back wall, a quarter on one beside it.
            let flat = if shell.wall.right.x.abs() > 0.5 {
                0.0
            } else {
                quarter
            };
            let side = dice.pick(&[1.0, -1.0]);
            let path = Path::Wheel {
                at: place(u, 0.0, near),
                from: flat + quarter,
                by: side * if dice.chance(0.5) { 1.0 } else { 4.0 } * quarter,
            };
            (path, (5.0, 7.0), (4.0, 6.0))
        }
        Carrier::Ferry | Carrier::Lift => {
            let room = &shell.draft.room;
            let goal = &room.solids[shell.draft.goal];
            let (a, b) = (shell.wall.foot(goal.from).0.u, shell.wall.foot(goal.to).0.u);
            let edge = shell.along((a.min(b), a.max(b))).0;
            let end = round(edge - 0.5 - dice.between(0.15, 0.45));
            // Whoever comes out here comes out over the cast's middle.
            let near = 0.75;
            let path = if carrier == Carrier::Ferry {
                let from = round(end - dice.between(2.6, 5.0));
                Path::Line {
                    from: place(from, 0.0, near),
                    to: place(end, 0.0, near),
                }
            } else {
                let rise = goal.to.y - top - dice.between(-0.1, 0.3);
                (rise > LOW + 0.5).then_some(())?;
                Path::Line {
                    from: place(end, LOW, near),
                    to: place(end, round(rise), near),
                }
            };
            (path, (4.0, 8.0), (3.0, 5.0))
        }
    };
    // Its lamp stands where the ways of both shadows were reckoned from.
    let (stone, still) = match stone {
        Some((new, at)) => (Some(new), (kind, at)),
        None => (None, still),
    };
    Some(Way {
        path,
        pace,
        rest,
        lamp: still,
        goes: None,
        stone,
    })
}

impl Carrier {
    fn kind(self) -> &'static str {
        match self {
            Self::Along | Self::Towards | Self::Ferry => "carrier.cart",
            Self::Hoist | Self::Lift => "carrier.hoist",
            Self::Swing => "carrier.swing",
            Self::Table => "carrier.table",
        }
    }

    fn boards(self) -> bool {
        matches!(self, Self::Ferry | Self::Lift)
    }

    fn casts(self) -> &'static [&'static str] {
        match self {
            // Only a crate is too high to climb from the deck and wide enough to come out on.
            Self::Ferry | Self::Lift => &["crate"],
            // What is thin one way and wide the other.
            Self::Table => &["frieze", "wing", "arch", "frieze", "steps", "hand"],
            Self::Along => &["crate", "steps", "hand", "drum", "wing", "frieze"],
            Self::Hoist => &["crate", "drum", "steps", "arch", "hand", "frieze"],
            _ => &["crate", "steps", "arch", "hand", "frieze", "wing", "drum"],
        }
    }

    /// The empty room it goes into.
    fn shape(self) -> Shape {
        let shape = Shape {
            gaps: match self {
                Self::Table => 0.5,
                _ => 0.0,
            },
            twice: false,
            width: (6.6, 8.2),
            high: (3.0, 3.9),
            long: (12.5, 15.0),
            second: 0.0,
        };
        match self {
            Self::Ferry => Shape {
                high: (1.2, 1.6),
                ..shape
            },
            Self::Lift => Shape {
                high: (2.4, 3.4),
                ..shape
            },
            // A ledge one cannot climb from any height the shadow stops at.
            Self::Hoist | Self::Towards | Self::Along | Self::Swing => Shape {
                high: (3.4, 4.2),
                ..shape
            },
            Self::Table => Shape {
                width: (7.0, 8.8),
                high: (2.4, 3.8),
                long: (13.0, 16.0),
                ..shape
            },
        }
    }
}

/// Whether there is a way while everything is held at `share` of its way.
fn leads(shell: &Shell, share: f64) -> bool {
    let Draft { room, walls, .. } = &shell.draft;
    let things = super::moving::held(&room.things, share);
    // From somewhere on the floor: where the player starts is not settled yet.
    let u = shell.along((0.7, 0.7)).0;
    let start = shell.wall.point(p2(u, 0.0), shell.depth * 0.5);
    plan::has_goal(room, &plan::reachable(room, walls, &things, start))
}

/// The carrier with its cast on it, and the lamp for it.
fn design(
    dice: &mut Dice,
    shell: &mut Shell,
    carrier: Carrier,
    (started, double): (bool, bool),
) -> Option<()> {
    const TRIES: u32 = 160;
    let empty = shell.draft.room.things.len();
    for _ in 0..TRIES {
        shell.draft.room.things.truncate(empty);
        let mut cast = thing(dice.pick(carrier.casts()), P3::default());
        let upright = shell.wall.right.x.abs() < 0.5;
        if cast.prop().turns && carrier != Carrier::Table {
            cast.turn = dice.pick(&[0, 0, 4, 2]);
            // Along the wall is another way on a wall beside.
            cast.turn = (cast.turn + if upright { 2 } else { 0 }) % 8;
        } else if carrier == Carrier::Table {
            cast.turn = dice.pick(&[0, 4]);
        }
        let mut bearer = thing(carrier.kind(), P3::default());
        let deck = bearer.prop().deck.as_ref().map_or(0.0, |deck| deck.top());
        let (tall, wide) = size(&cast, &shell.wall);
        cast.at = p3(0.0, deck, 0.0);
        let Some(way) = aimed(dice, shell, carrier, (deck + tall, wide), double) else {
            continue;
        };
        bearer.fixed = !started;
        let mut moves = motion(dice, way.path, way.pace, started);
        match (&mut moves.gait, way.path) {
            (Gait::Shuttle { rest, .. }, _) => *rest = seconds(dice, way.rest.0, way.rest.1),
            (gait @ Gait::Round { .. }, Path::Wheel { by, .. }) if by.abs() < 2.0 => {
                let travel = seconds(dice, way.pace.0 * 0.7, way.pace.1 * 0.7);
                *gait = if started {
                    let lead = seconds(dice, 4.0, 6.0);
                    Gait::Once { lead, travel }
                } else {
                    let rest = seconds(dice, way.rest.0, way.rest.1);
                    Gait::Shuttle { travel, rest }
                };
            }
            // All the way round, four times as long.
            (Gait::Round { period }, Path::Wheel { .. }) => *period *= 4,
            _ => {}
        }
        bearer.motion = Some(moves);
        bearer.at = if bearer.prop().boxes.is_empty() {
            let mut under = moves.held(0.0).place(0.0);
            under.y = 0.0;
            under
        } else {
            P3::default()
        };
        let base = shell.draft.room.things.len();
        cast.on = Some(base + 1);
        // The cast comes first: what may lie elsewhere, comes before what it lies on.
        let (end, depth) = (shell.floor_end, shell.depth);
        shell.draft.room.things.extend([cast, bearer]);
        let i = base + 1;
        if !ways_are_clear(&shell.draft.room, &shell.draft.room.things) {
            continue;
        }
        if way.stone.is_some_and(|new| !put(shell, new, 0.3)) {
            continue;
        }
        let mut lamp = thing(way.lamp.0, way.lamp.1);
        if let Some(path) = way.goes {
            lamp.motion = Some(Motion {
                path,
                ..shell.draft.room.things[i].motion?
            });
            lamp.fixed = !started;
        }
        // Both clockworks stand towards the front, where one gets to them.
        let mut stood = lamp.motion.is_some() || put(shell, lamp.clone(), 0.3);
        if lamp.motion.is_some() {
            stood = (0..6).any(|_| {
                let at = shell.near(dice, (0.7, end - 0.7), (depth * 0.5, depth - 0.6));
                put(shell, Thing { at, ..lamp.clone() }, 0.35)
            });
        }
        if !stood {
            continue;
        }
        if carrier != Carrier::Swing {
            let placed = (0..8).any(|_| {
                let at = shell.near(dice, (0.7, end - 0.7), (depth * 0.45, depth - 0.6));
                let things = &mut shell.draft.room.things;
                things[i].at = at;
                stands(&shell.draft.room, &shell.draft.room.things, i, 0.35)
                    && ways_are_clear(&shell.draft.room, &shell.draft.room.things)
            });
            if !placed {
                continue;
            }
        }
        let things = super::moving::going(&shell.draft.room.things);
        let good = match carrier {
            // Held broadside it has to lead there; whether one gets there in time shows later.
            Carrier::Table => {
                let quarter = matches!(way.path, Path::Wheel { by, .. } if by.abs() < 2.0);
                leads(shell, if quarter { 1.0 } else { 0.25 }) && !leads(shell, 0.0)
            }
            _ if double || matches!(carrier, Carrier::Along | Carrier::Swing) => {
                let shares = [0.0, 0.5, 1.0];
                !shares.into_iter().any(|at| leads(shell, at))
            }
            _ => carrier.boards() || promises(&shell.draft, &things),
        };
        if good && super::moving::way_is_clear(&things) {
            return Some(());
        }
    }
    None
}

/// Draws a candidate; none if its things do not fit into it.
pub(super) fn draft(dice: &mut Dice, level: Level) -> Option<Drawn> {
    const ANY: [&str; 7] = ["crate", "drum", "steps", "hand", "arch", "frieze", "wing"];
    let recipe = Recipe::of(level);
    let carrier = dice.pick(recipe.carriers);
    let double = !carrier.boards() && carrier == Carrier::Hoist && dice.chance(recipe.double);
    let started = carrier == Carrier::Swing && level.0 > 18 || dice.chance(recipe.started);
    let loaded = !double && carrier != Carrier::Swing && dice.chance(recipe.loaded);
    let shape = carrier.shape();
    let mut shell = shell(dice, shape);
    let goal = shell.draft.room.solids[shell.draft.goal].to.y;
    if shell.draft.room.size.y < goal + 1.7 {
        return None;
    }
    design(dice, &mut shell, carrier, (started, double))?;
    let (depth, floor_end) = (shell.depth, shell.floor_end);
    // One or two others about: with an empty deck to load, one more to choose from.
    let others = u32::from(loaded) + u32::from(dice.chance(0.5)) + u32::from(dice.chance(0.2));
    for i in 0..others {
        let placed = (0..12).any(|_| {
            let at = shell.near(dice, (0.7, floor_end - 0.7), (1.0, depth * 0.6));
            let mut new = thing(dice.pick(&ANY), at);
            if new.prop().turns {
                new.turn = dice.pick(&[0, 0, 2, 4, 6]);
            }
            new.fixed = i > 0 || !loaded;
            put(&mut shell, new, 0.35)
        });
        if !placed {
            return None;
        }
    }
    let room = &mut shell.draft.room;
    let bearer = room.things.iter().position(|t| t.prop().deck.is_some())?;
    room.things[0].fixed = !loaded;
    let solved = room.things.clone();
    if loaded {
        // It stands somewhere on the floor at first.
        let cast = room.things[0].clone();
        let stood = (0..24).any(|_| {
            let at = shell.near(dice, (0.7, floor_end - 0.7), (1.0, depth - 0.9));
            let room = &mut shell.draft.room;
            room.things[0] = Thing {
                at,
                on: None,
                turn: if cast.prop().turns {
                    dice.pick(&[0, 2, 4, 6])
                } else {
                    0
                },
                ..cast.clone()
            };
            stands(room, &room.things, 0, 0.45)
        });
        stood.then_some(())?;
    }
    let room = &shell.draft.room;
    if !ways_are_clear(room, &solved) || !ways_are_clear(room, &room.things) {
        return None;
    }
    let swept = scene::sweep(&solved, bearer);
    let start = (0..20).find_map(|_| {
        let at = shell.near(dice, (0.6, (floor_end * 0.6).max(1.2)), (1.2, depth - 0.8));
        let free = plan::is_free(room, &room.things, at, 0.5, None)
            && !swept.iter().any(|part| part.touches(at, 0.5, 1.5));
        free.then_some(at)
    })?;
    shell.draft.room.start = start;
    Some(Drawn {
        draft: shell.draft,
        solved,
        board: carrier.boards().then_some(0),
    })
}
