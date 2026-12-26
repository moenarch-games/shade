//! What a shadow-player can reach on a wall whose shadows move. The wall is looked at ten times a
//! second for as long as it takes, or once round if its motions repeat, and [`plan`](crate::plan)'s
//! columns are made of every look. A figure is then a place *and a moment*: it stands and is
//! carried, walks, jumps and falls from look to look, always on along the time.

use crate::body::Placed;
use crate::game::{BODY, CROSSING, DROP, FALL, LIFT, REACH, RUN};
use crate::math::{P2, P3, p2, p3};
use crate::plan::{COLUMN, Columns, Place, SURE, Skill, Surface, UTMOST, is_free, surfaces};
use crate::room::{Room, Thing};
use crate::shadow::{Light, Shadows, Spot, Wall};
use crate::{TICK, ground, scene};
use std::sync::Arc;

/// Ticks between two looks. Repeating motions take a multiple of it.
pub const STEP: u32 = 6;
/// The longest that is looked ahead, in looks.
const HORIZON: usize = 480;
/// Looks that going in takes.
const GOING_IN: usize = (CROSSING as usize + 1).div_ceil(STEP as usize);
/// How far below the planned figure's sole its ground may be: it is planned a little too stout.
const SINK: f64 = 0.12;

/// The steepest ground a sure figure stands on: what it rises from one column to the next. The real
/// one slides off what is a little steeper.
const STEEP: f64 = 1.1 * COLUMN;

/// The wall at one moment.
struct Look {
    lights: Vec<Light>,
    /// What throws the shadows, and the things as they are: shared by all looks if only light moves.
    pieces: Arc<Vec<Vec<P3>>>,
    things: Arc<Vec<Thing>>,
    shadows: Shadows,
    columns: Columns,
}

/// A wall from now on.
pub struct Reel {
    wall: Wall,
    skill: Skill,
    room: Arc<Room>,
    /// Whether things go, and not only light.
    goes: bool,
    looks: Vec<Look>,
    /// The things at the moment of the next look.
    things: Vec<Thing>,
    /// How many looks there are, and which comes after the last: none if nobody looks farther.
    length: usize,
    again: Option<usize>,
}

/// Where the figure stands at a look.
#[derive(Clone, Copy, Debug)]
struct Stance {
    look: usize,
    at: P2,
    place: Place,
    /// What bears it, if that can move.
    spot: Option<Spot>,
    /// Which way it is walking already: 1 to the right, -1 to the left, 0 not at all.
    pace: i8,
}

/// How it got from one stance to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Move {
    /// Stepping in from this stand, that many looks from the first.
    In(usize),
    Stay,
    Walk(bool),
    /// Off the ground: jumped or only walked off.
    Air(bool),
}

/// A place on the wall and what bears it: when the ground goes, the mark goes with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    at: P2,
    /// The spot that bears it, and where that was then.
    spot: Option<(Spot, P2)>,
}

impl Mark {
    /// Where it is with the lights and pieces as they are given.
    #[must_use]
    pub fn now(&self, wall: &Wall, lights: &[Light], pieces: &[Vec<P3>]) -> P2 {
        let moved = self
            .spot
            .and_then(|(spot, was)| Some(spot.at(wall, lights, pieces)? - was));
        self.at + moved.unwrap_or_default()
    }
}

/// How a leg of the way is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gait {
    /// Stand and be carried.
    Stay,
    Walk,
    /// Walk off an edge.
    Drop,
    Jump,
}

/// A part of a way through a moving wall. Its times are ticks from when the way was planned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leg {
    pub gait: Gait,
    pub from: Mark,
    pub to: Mark,
    pub at: u32,
    pub until: u32,
}

/// A way through a wall whose shadows move.
#[derive(Clone, Debug, PartialEq)]
pub struct Passage {
    pub wall: usize,
    /// Where the player stands to step in, and when.
    pub stand: P3,
    pub enter: u32,
    pub legs: Vec<Leg>,
    /// When to step out.
    pub leave: u32,
    /// How far shadows carried it sideways and upwards while it stood on them.
    pub carried: f64,
    pub lifted: f64,
}

/// The least common multiple.
fn common(a: u32, b: u32) -> u32 {
    let (mut x, mut y) = (a, b);
    while y > 0 {
        (x, y) = (y, x % y);
    }
    a / x * b
}

/// How many looks it takes to see everything `things` do, and which look comes after the last.
fn span(things: &[Thing]) -> (usize, Option<usize>) {
    let running = things
        .iter()
        .filter_map(|thing| thing.motion.as_ref())
        .filter(|motion| motion.running);
    let (mut round, mut run) = (STEP, 0);
    for motion in running {
        if motion.repeats() {
            round = common(round, motion.length());
        } else {
            run = run.max(motion.length() - motion.clock);
        }
    }
    let looks = |ticks: u32| ticks.div_ceil(STEP) as usize;
    if run == 0 && looks(round) <= HORIZON {
        (looks(round), Some(0))
    } else if round == STEP {
        // One more, of the wall at rest again.
        (looks(run) + 1, Some(looks(run)))
    } else {
        (HORIZON, None)
    }
}

/// Whether the ground at `v` in a column is good to stand on: not too steep, and no brink so near that
/// the figure's middle is hardly over it.
fn is_firm(columns: &Columns, column: usize, v: f64) -> bool {
    /// The columns that must bear on either side, and what is too deep beside it.
    const BESIDE: usize = 2;
    const DEEP: f64 = 0.4;
    let rise = |other: usize| {
        let gap = columns.gap_at(other, v, 0.5)?;
        Some(columns.gaps[other][gap].0 - v)
    };
    let left = |off: usize| column.checked_sub(off).and_then(rise);
    let right = |off: usize| rise(column + off);
    if [left(BESIDE), right(BESIDE)]
        .iter()
        .flatten()
        .any(|&to| to < -DEEP)
    {
        return false;
    }
    let (Some(left), Some(right)) = (left(1), right(1)) else {
        return true;
    };
    !(left > STEEP && right < -STEEP || right > STEEP && left < -STEEP)
}

impl Reel {
    fn new(room: &Arc<Room>, wall: &Wall, things: &[Thing], skill: Skill) -> Self {
        let (length, again) = span(things);
        Self {
            wall: *wall,
            skill,
            room: Arc::clone(room),
            goes: scene::bodies_move(things),
            looks: Vec::new(),
            things: things.to_vec(),
            length,
            again,
        }
    }

    /// Looks as far ahead as `look`.
    fn develop(&mut self, look: usize) {
        while self.looks.len() < self.length.min(look + 1) {
            let (_, lights) = scene::lights(&self.things);
            let last = self.looks.last();
            let (pieces, things) = match last {
                Some(last) if !self.goes => (Arc::clone(&last.pieces), Arc::clone(&last.things)),
                _ => (
                    Arc::new(scene::pieces(&self.room, &self.things)),
                    Arc::new(self.things.clone()),
                ),
            };
            let shadows = match last {
                None => Shadows::new(&self.wall, &lights, &pieces),
                Some(last) => {
                    let mut shadows = last.shadows.clone();
                    let moved = |i: usize| lights[i] != last.lights[i];
                    let shifted = |i: usize| self.goes && pieces[i] != last.pieces[i];
                    shadows.recast(&self.wall, &lights, &pieces, moved, shifted);
                    shadows
                }
            };
            let columns = Columns::new(&self.wall, &shadows, self.skill);
            self.looks.push(Look {
                lights,
                pieces,
                things,
                shadows,
                columns,
            });
            scene::advance(&mut self.things, STEP);
        }
    }

    /// Which of the looks shows the wall at `look`, however far on that is.
    fn index(&self, look: usize) -> Option<usize> {
        if look < self.length {
            return Some(look);
        }
        let again = self.again?;
        Some(again + (look - again) % (self.length - again))
    }

    fn look(&self, look: usize) -> Option<&Look> {
        self.looks.get(self.index(look)?)
    }

    fn spot(&self, look: &Look, at: P2) -> Option<Spot> {
        let (lights, pieces) = (&look.lights, &look.pieces);
        ground::under(&self.wall, &look.shadows, lights, pieces, at, SINK)
    }

    /// How far a spot goes between two looks.
    fn travel(&self, spot: Option<Spot>, from: usize, to: usize) -> P2 {
        let at = |look: usize| {
            let look = self.look(look)?;
            spot?.at(&self.wall, &look.lights, &look.pieces)
        };
        match (at(from), at(to)) {
            (Some(a), Some(b)) => b - a,
            _ => P2::default(),
        }
    }

    /// The stance at `at`, on the ground there, `step` higher at most.
    fn stance(&self, look: usize, at: P2, step: f64) -> Option<Stance> {
        let shown = self.look(look)?;
        let column = shown.columns.column(at.u)?;
        let gap = shown.columns.gap_at(column, at.v, step)?;
        let at = p2(at.u, shown.columns.gaps[column][gap].0);
        if self.skill.care > 0.0 && !is_firm(&shown.columns, column, at.v) {
            return None;
        }
        Some(Stance {
            look,
            at,
            place: (column, gap),
            spot: self.spot(shown, at),
            pace: 0,
        })
    }

    /// Stands until the next look, and goes where the ground does.
    fn stay(&self, from: &Stance) -> Option<Stance> {
        const EVEN: f64 = 0.12;
        let look = from.look + 1;
        let to = from.at + self.travel(from.spot, from.look, look);
        let sure = self.skill.care > 0.0;
        let step = if sure { EVEN } else { self.skill.step };
        if let Some(next) = self.stance(look, to, step) {
            let held = to.v - next.at.v < EVEN;
            return (held || !sure).then(|| Stance {
                // The ground that bore it still does, though its place is measured anew.
                spot: if held {
                    from.spot.or(next.spot)
                } else {
                    next.spot
                },
                ..next
            });
        }
        if sure {
            return None;
        }
        // Something moves into it: it is shoved aside, or squeezed out to the nearest free spot.
        let aside = [1.0, -1.0, 2.0, -2.0, 3.0, -3.0, 4.0, -4.0, 5.0, -5.0];
        aside
            .iter()
            .find_map(|&i| self.stance(look, p2(to.u + i * COLUMN, to.v), step))
    }

    /// Walks until the next look; whether it comes to an edge it would fall from.
    fn walk(&self, from: &Stance, right: bool) -> Result<Stance, bool> {
        /// What it steps down without leaving the ground.
        const DOWN: f64 = 0.25;
        let look = from.look + 1;
        let shown = self.look(look).ok_or(false)?;
        let start = from.at + self.travel(from.spot, from.look, look);
        let sure = self.skill.care > 0.0;
        let speed = f64::from(RUN) * if sure { 0.88 } else { 1.0 };
        let way = if right { 1.0 } else { -1.0 };
        // From standing it takes a moment to get going, and uphill it is slower along the wall.
        let going = f64::from(from.pace) * way > 0.0;
        let mut far =
            speed * f64::from(TICK) * f64::from(STEP) * if going || !sure { 1.0 } else { 0.6 };
        let (mut u, mut v) = (start.u, start.v);
        let mut climb = 0.0;
        while far > 1e-9 {
            let pace = far.min(COLUMN);
            let next = u + way * pace;
            let column = shown.columns.column(next).ok_or(false)?;
            let gap = shown.columns.gap_at(column, v, self.skill.step);
            let foot = shown.columns.gaps[column][gap.ok_or(false)?].0;
            if v - foot > DOWN {
                return Err(true);
            }
            // One step it takes, a slope as steep it does not.
            climb = if foot - v > STEEP {
                climb + foot - v
            } else {
                0.0
            };
            if sure && climb > self.skill.step {
                return Err(false);
            }
            far -= if sure && foot > v {
                libm::hypot(pace, (foot - v).min(COLUMN))
            } else {
                pace
            };
            (u, v) = (next, foot);
        }
        let next = self.stance(look, p2(u, v), 0.02).ok_or(false)?;
        let pace = if right { 1 } else { -1 };
        Ok(Stance { pace, ..next })
    }

    /// Jumps, or walks off, and steers `reach` along the wall; where it lands, at the next look.
    fn air(&self, from: &Stance, jump: bool, reach: f64) -> Option<Stance> {
        const PACE: u32 = 2;
        let borne = self.travel(from.spot, from.look, from.look + 1);
        let second = f64::from(STEP) * f64::from(TICK);
        let (drift, lift) = (borne.u / second, (borne.v / second).max(0.0));
        let mut drift = drift;
        let dt = f64::from(TICK) * f64::from(PACE);
        let (way, stop) = (reach.signum(), from.at.u + reach);
        let (mut at, mut speed) = (from.at, if jump { self.skill.leap + lift } else { 0.0 });
        // The stop goes along with the ground it left, as the figure does.
        let mut stop = stop;
        for beat in 1..=60_u32 {
            at.v += speed * dt - f64::from(FALL) * dt * dt / 2.0;
            speed -= f64::from(FALL) * dt;
            stop += drift * dt;
            let base = at.u + drift * dt;
            let next = if (stop - base) * way > 0.0 {
                let to = base + way * f64::from(RUN) * dt;
                if (stop - to) * way < 0.0 { stop } else { to }
            } else {
                base
            };
            let look = from.look + (beat * PACE / STEP) as usize;
            let columns = &self.look(look)?.columns;
            let step = if speed < 0.0 { self.skill.step } else { 0.0 };
            let gap = |u: f64| {
                let column = columns.column(u)?;
                Some((column, columns.gap_at(column, at.v, step)?))
            };
            let middle = f64::midpoint(at.u, next);
            let place = match gap(middle).and(gap(next)) {
                Some(place) => {
                    at.u = next;
                    place
                }
                None => {
                    drift = 0.0;
                    gap(at.u)?
                }
            };
            let (low, top) = columns.gaps[place.0][place.1];
            if at.v > top {
                (at.v, speed) = (top, speed.min(0.0));
            }
            if at.v <= low {
                at.v = low;
                let landed = self.spot(self.look(look)?, at);
                let next = from.look + (beat * PACE).div_ceil(STEP) as usize;
                let to = at + self.travel(landed, look, next);
                return self.stance(next, to, 0.15);
            }
        }
        None
    }
}

/// How far it may steer in the air.
const REACHES: [f64; 9] = [0.0, 0.35, 0.7, 1.05, 1.4, 1.8, 2.2, 2.7, 3.3];

struct Node {
    stance: Stance,
    from: usize,
    how: Move,
}

/// Everything found so far: a figure for each place of each look.
struct Search {
    nodes: Vec<Node>,
    /// For each place of each look the node there, counted from one.
    seen: Vec<Vec<usize>>,
}

impl Search {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            seen: Vec::new(),
        }
    }

    /// The node that was there first.
    fn holder(&self, reel: &Reel, stance: &Stance) -> Option<usize> {
        let index = reel.index(stance.look)?;
        let number = reel.looks[index].columns.number(stance.place);
        self.seen.get(index)?.get(number)?.checked_sub(1)
    }

    /// Whether nobody was there at that moment yet. The next node is the one that is now.
    fn is_new(&mut self, reel: &Reel, stance: &Stance) -> bool {
        let Some(index) = reel.index(stance.look) else {
            return false;
        };
        let columns = &reel.looks[index].columns;
        if self.seen.len() <= index {
            self.seen.resize_with(index + 1, Vec::new);
        }
        let seen = &mut self.seen[index];
        seen.resize(columns.count, 0);
        let first = &mut seen[columns.number(stance.place)];
        let is_new = *first == 0;
        if is_new {
            *first = self.nodes.len() + 1;
        }
        is_new
    }
}

/// Everything one can do from a stance, by the kind of move.
fn onward(reel: &Reel, from: &Stance, leaps: bool, mut found: impl FnMut(Move, Stance)) {
    if let Some(next) = reel.stay(from) {
        found(Move::Stay, next);
    }
    for right in [true, false] {
        let way = if right { 1.0 } else { -1.0 };
        match reel.walk(from, right) {
            Ok(next) => found(Move::Walk(right), next),
            Err(true) => {
                for reach in [0.5, 1.0, 1.8] {
                    if let Some(next) = reel.air(from, false, way * reach) {
                        found(Move::Air(false), next);
                    }
                }
            }
            Err(false) => {}
        }
        if !leaps {
            continue;
        }
        let mut short: Option<Place> = None;
        for reach in REACHES {
            if reach == 0.0 && !right {
                continue;
            }
            let Some(next) = reel.air(from, true, way * reach) else {
                continue;
            };
            // Farther stops change nothing once it no longer got as far as this one.
            let stuck = (from.at.u + way * reach - next.at.u) * way > 0.3;
            found(Move::Air(true), next);
            if stuck && short.replace(next.place) == Some(next.place) {
                break;
            }
        }
    }
}

/// The surfaces the player could get to while the things do what they do, at the utmost.
#[must_use]
pub fn reachable(room: &Arc<Room>, walls: &[Wall], things: &[Thing], start: P3) -> Vec<Surface> {
    let all = surfaces(room, Some(things));
    // The tops of what goes are elsewhere at every look.
    let goes = scene::bodies_move(things);
    let mut seen: Vec<bool> = all.iter().map(|s| s.holds(start)).collect();
    let mut reels: Vec<(Reel, Search, usize)> = walls
        .iter()
        .map(|wall| {
            let mut reel = Reel::new(room, wall, things, UTMOST);
            reel.develop(HORIZON);
            (reel, Search::new(), 0)
        })
        .collect();
    let tops: Vec<Vec<Surface>> = match reels.first() {
        Some((reel, ..)) if goes => reel
            .looks
            .iter()
            .map(|look| surfaces(room, Some(&look.things)))
            .collect(),
        _ => Vec::new(),
    };
    let leads = |i: usize, j: usize| {
        let now = |all: &Vec<Surface>| all[i].leads_to(&all[j]);
        if goes {
            tops.iter().step_by(3).any(now)
        } else {
            now(&all)
        }
    };
    let at = |look: usize| tops.get(look).unwrap_or(&all);
    let mut entered = vec![false; all.len()];
    loop {
        for i in 0..all.len() {
            for j in 0..all.len() {
                if seen[i] && !seen[j] && leads(i, j) {
                    seen[j] = true;
                }
            }
        }
        let fresh: Vec<usize> = (0..all.len()).filter(|&i| seen[i] && !entered[i]).collect();
        if fresh.is_empty() {
            break;
        }
        for (reel, search, next) in &mut reels {
            for &i in &fresh {
                for look in (0..reel.looks.len()).step_by(2) {
                    let top = at(look)[i];
                    let Some((from, to)) = top.along(&reel.wall, REACH) else {
                        continue;
                    };
                    let columns = &reel.looks[look].columns;
                    for column in 0..columns.gaps.len() {
                        let u = columns.u(column);
                        if !(from..=to).contains(&u) {
                            continue;
                        }
                        let Some(place) = columns.entry(p2(u, top.to.y)) else {
                            continue;
                        };
                        let at = columns.at(place);
                        let stance = Stance {
                            look,
                            at,
                            place,
                            spot: reel.spot(&reel.looks[look], at),
                            pace: 0,
                        };
                        if search.is_new(reel, &stance) {
                            search.nodes.push(Node {
                                stance,
                                from: 0,
                                how: Move::Stay,
                            });
                        }
                    }
                }
            }
            while let Some(node) = search.nodes.get(*next) {
                *next += 1;
                let from = node.stance;
                let columns = &reel.looks[reel.index(from.look).unwrap_or(0)].columns;
                if columns.is_lost(from.place) {
                    continue;
                }
                if let Some(i) = columns.exit(from.place, at(from.look)) {
                    seen[i] = true;
                }
                let leaps = (from.place.0 + from.look).is_multiple_of(2);
                let mut news = Vec::new();
                onward(reel, &from, leaps, |how, mut stance| {
                    // Round and round: the moments repeat.
                    let Some(look) = reel.index(stance.look) else {
                        return;
                    };
                    stance.look = look;
                    news.push((how, stance));
                });
                for (how, stance) in news {
                    if search.is_new(reel, &stance) {
                        search.nodes.push(Node {
                            stance,
                            from: 0,
                            how,
                        });
                    }
                }
            }
        }
        for i in fresh {
            entered[i] = true;
        }
    }
    let kept = all.into_iter().zip(seen);
    kept.filter_map(|(surface, seen)| seen.then_some(surface))
        .collect()
}

/// Looks from now until a player at `me` can have got to `stand`, at an easy walk.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn walking(me: P3, stand: P3) -> usize {
    let off = stand - me;
    let far = p3(off.x, 0.0, off.z).length();
    ((far * 1.35 / 3.0 + 0.8) / (f64::from(TICK) * f64::from(STEP))).ceil() as usize
}

/// Looks for the quickest sure way from the solid `from` through a wall onto the solid `onto` for a
/// player at `me`, while the things do what they do from now on; a little at a time.
pub struct Hunt {
    room: Arc<Room>,
    things: Vec<Thing>,
    me: P3,
    from: usize,
    onto: usize,
    surfaces: Vec<Surface>,
    /// The walls still to be searched, and the one being searched.
    walls: Vec<(usize, Wall)>,
    here: Option<Wallwork>,
    best: Option<Passage>,
}

/// The search of one wall.
struct Wallwork {
    number: usize,
    reel: Reel,
    search: Search,
    /// Where one can stand to step in, and from which look on.
    stands: Vec<(P3, usize)>,
    /// The nodes of each look that nobody went on from yet.
    due: Vec<Vec<usize>>,
    first: usize,
    last: usize,
    look: usize,
    /// How many of the look's nodes were gone on from.
    followed: usize,
}

/// Looks between two chances to step in.
const CHANCE: usize = 8;
/// The longest one waits before the wall, and half the longest one is in it, in looks.
const PATIENCE: usize = 220;

/// [`Hunt`]s to the end.
#[must_use]
pub fn passage(
    room: &Arc<Room>,
    things: &[Thing],
    me: P3,
    from: usize,
    onto: usize,
) -> Option<Passage> {
    let mut hunt = Hunt::new(room, things, me, from, onto);
    loop {
        if let Some(found) = hunt.work() {
            return found;
        }
    }
}

impl Hunt {
    #[must_use]
    pub fn new(room: &Arc<Room>, things: &[Thing], me: P3, from: usize, onto: usize) -> Self {
        let mut walls: Vec<(usize, Wall)> = room.walls().into_iter().enumerate().collect();
        walls.reverse();
        Self {
            room: Arc::clone(room),
            things: things.to_vec(),
            me,
            from,
            onto,
            surfaces: surfaces(room, (onto >= room.solids.len()).then_some(things)),
            walls,
            here: None,
            best: None,
        }
    }

    /// Goes on by one look; what was found, when it is done.
    pub fn work(&mut self) -> Option<Option<Passage>> {
        let Some(here) = &mut self.here else {
            let Some((number, wall)) = self.walls.pop() else {
                return Some(self.best.take());
            };
            self.here = self.begin(number, &wall);
            return None;
        };
        match here.work(&self.room, self.onto, &self.surfaces) {
            Ok(false) => {}
            Ok(true) => self.here = None,
            Err(found) => {
                if self.best.as_ref().is_none_or(|b| found.leave < b.leave) {
                    self.best = Some(*found);
                }
                self.here = None;
            }
        }
        None
    }

    fn begin(&self, number: usize, wall: &Wall) -> Option<Wallwork> {
        let floor = &self.surfaces[self.from];
        let (low, high) = floor.along(wall, 0.5)?;
        let mut reel = Reel::new(&self.room, wall, &self.things, SURE);
        reel.develop(0);
        let columns = &reel.looks[0].columns;
        // Every third column will do: in the wall one walks quickly.
        // Where nothing comes by while one waits.
        let swept: Vec<_> = (0..self.things.len())
            .filter(|&i| reel.goes && self.things[i].motion.is_some_and(|m| m.running))
            .flat_map(|i| scene::sweep(&self.things, i))
            .collect();
        let stands: Vec<(P3, usize)> = (0..columns.gaps.len())
            .step_by(3)
            .filter_map(|i| {
                let u = columns.u(i);
                let stand = wall.point(p2(u, floor.to.y), 0.45);
                let fits = u >= low + 0.35 && u <= high - 0.35;
                let passed = |part: &Placed| part.touches(stand, 0.32, BODY.1);
                (fits
                    && is_free(&self.room, &self.things, stand, 0.32, None)
                    && !swept.iter().any(passed))
                .then(|| (stand, walking(self.me, stand)))
            })
            .collect();
        let first = stands.iter().map(|&(_, at)| at).min()?;
        Some(Wallwork {
            number,
            search: Search::new(),
            stands,
            due: Vec::new(),
            first,
            // Whoever waits before the wall for one round has seen everything.
            last: first + (reel.length + CHANCE).min(PATIENCE),
            look: first,
            followed: 0,
            reel,
        })
    }
}

impl Wallwork {
    fn put(&mut self, stance: Stance, from: usize, how: Move) {
        if self.search.is_new(&self.reel, &stance) {
            if self.due.len() <= stance.look {
                self.due.resize_with(stance.look + 1, Vec::new);
            }
            self.due[stance.look].push(self.search.nodes.len());
            self.search.nodes.push(Node { stance, from, how });
        } else if !matches!(how, Move::Air(_)) {
            // Who gets to the same place in the same time on foot need not leap: a leap comes down
            // looks later and so is told of first. Nothing leads on from there yet.
            let holder = self.search.holder(&self.reel, &stance);
            if let Some(node) = holder.and_then(|i| self.search.nodes.get_mut(i))
                && node.stance.look == stance.look
                && matches!(node.how, Move::Air(_))
            {
                *node = Node { stance, from, how };
            }
        }
    }

    /// Where one stands who steps in at a look from in front of `foot`.
    fn entered(&self, look: usize, foot: P2) -> Option<Stance> {
        let shown = self.reel.look(look)?;
        let place = shown.columns.entry(foot)?;
        let at = shown.columns.at(place);
        let mut stance = Stance {
            look,
            at,
            place,
            spot: self.reel.spot(shown, at),
            pace: 0,
        };
        if at.v - foot.v >= LIFT {
            return None;
        }
        for _ in 0..GOING_IN {
            stance = self.reel.stay(&stance)?;
        }
        Some(stance)
    }

    /// Those who step in at this look, and would get onto the same ground a little later.
    fn step_in(&mut self) {
        for i in 0..self.stands.len() {
            let (stand, soonest) = self.stands[i];
            if soonest > self.look {
                continue;
            }
            let foot = p2(self.reel.wall.foot(stand).0.u, stand.y);
            let Some(stance) = self.entered(self.look, foot) else {
                continue;
            };
            let later = self.entered(self.look + LATER, foot);
            if later.is_some_and(|later| ground_of(&later) == ground_of(&stance)) {
                self.put(stance, 0, Move::In(i));
            }
        }
    }

    /// Goes on by one look. True when there is no way, an error with the way if there is one.
    fn work(&mut self, room: &Room, onto: usize, all: &[Surface]) -> Result<bool, Box<Passage>> {
        /// Looks ahead a leap may need.
        const AHEAD: usize = 28;
        /// Figures followed at a time: whoever plays meanwhile must not feel it.
        const BITE: usize = 24;
        if self.reel.looks.len() < self.reel.length.min(self.look + AHEAD) {
            self.reel.develop(self.reel.looks.len() + 1);
            return Ok(false);
        }
        let look = self.look;
        if self.followed == 0 && look <= self.last && (look - self.first).is_multiple_of(CHANCE) {
            self.step_in();
        }
        let due = self
            .due
            .get(look)
            .map_or(&[][..], |due| &due[self.followed..]);
        let more = due.len() > BITE;
        let bite = due[..due.len().min(BITE)].to_vec();
        self.followed += bite.len();
        for node in bite {
            let stance = self.search.nodes[node].stance;
            let Some(shown) = self.reel.look(look) else {
                continue;
            };
            if shown.columns.is_lost(stance.place) {
                continue;
            }
            if leaves(room, &self.reel, &stance, onto, all) {
                let stands = (self.number, &self.stands[..]);
                return Err(Box::new(tell(&self.reel, &self.search, node, stands)));
            }
            let leaps = (stance.place.0 + look).is_multiple_of(2);
            let mut news = Vec::new();
            onward(&self.reel, &stance, leaps, |how, next| {
                news.push((how, next));
            });
            for (how, next) in news {
                let leaps = matches!(how, Move::Air(_));
                if leaps
                    && (self.search.holder(&self.reel, &next).is_some()
                        || !forgives(&self.reel, &stance, how, &next))
                {
                    continue;
                }
                self.put(next, node, how);
            }
        }
        if more {
            return Ok(false);
        }
        self.followed = 0;
        if let Some(due) = self.due.get_mut(look) {
            *due = Vec::new();
        }
        self.look += 1;
        let nothing = self.due.iter().skip(self.look).all(Vec::is_empty);
        Ok(self.look > self.last && nothing || self.look > self.first + 2 * PATIENCE)
    }
}

/// How many looks later things must still go the same way.
const LATER: usize = 4;

/// The shadow a figure stands on.
fn ground_of(stance: &Stance) -> Option<(usize, usize)> {
    stance.spot.map(|spot| (spot.light, spot.piece))
}

/// Whether the same leap, begun a moment later, lands on the same ground.
fn forgives(reel: &Reel, from: &Stance, how: Move, to: &Stance) -> bool {
    let mut later = *from;
    for _ in 0..LATER {
        match reel.stay(&later) {
            Some(next) => later = next,
            None => return false,
        }
    }
    let aim = to.at.u + reel.travel(to.spot, to.look, to.look + LATER).u - later.at.u;
    // Less a little for the speed the ground itself gives it.
    reel.air(&later, how == Move::Air(true), aim)
        .is_some_and(|other| {
            ground_of(&other) == ground_of(to) && (other.at.v - to.at.v).abs() < 0.6
        })
}

/// Whether one can step out here onto `onto`, now and for a moment longer.
fn leaves(room: &Room, reel: &Reel, stance: &Stance, onto: usize, all: &[Surface]) -> bool {
    let mut stance = *stance;
    for _ in 0..3 {
        let Some(shown) = reel.look(stance.look) else {
            return false;
        };
        // What goes takes its top along.
        let fresh = onto >= room.solids.len() && reel.goes;
        let now = fresh.then(|| surfaces(room, Some(&shown.things)));
        let all = now.as_deref().unwrap_or(all);
        let out = reel.wall.point(p2(stance.at.u, all[onto].to.y), 0.42);
        let good = stance.at.v - all[onto].to.y < DROP
            && shown.columns.exit(stance.place, all) == Some(onto)
            && is_free(room, &shown.things, out, 0.3, None);
        if !good {
            return false;
        }
        match reel.stay(&stance) {
            Some(next) => stance = next,
            None => return false,
        }
    }
    true
}

/// The way that led to a node, in as few legs as it has.
#[allow(clippy::cast_possible_truncation)]
fn tell(
    reel: &Reel,
    search: &Search,
    last: usize,
    (wall, stands): (usize, &[(P3, usize)]),
) -> Passage {
    let mut nodes = vec![last];
    let mut node = last;
    let stand = loop {
        match search.nodes[node].how {
            Move::In(i) => break stands[i].0,
            _ => node = search.nodes[node].from,
        }
        nodes.push(node);
    };
    nodes.reverse();
    let ticks = |look: usize| look as u32 * STEP;
    let mark = |stance: &Stance| Mark {
        at: stance.at,
        spot: stance.spot.and_then(|spot| {
            let look = reel.look(stance.look)?;
            Some((spot, spot.at(&reel.wall, &look.lights, &look.pieces)?))
        }),
    };
    let mut legs: Vec<Leg> = Vec::new();
    let (mut carried, mut lifted) = (0.0, 0.0);
    // A step aside while one waits is no leg of its own, whatever way it goes.
    for pair in nodes.windows(2) {
        let (from, to) = (&search.nodes[pair[0]].stance, &search.nodes[pair[1]].stance);
        let gait = match search.nodes[pair[1]].how {
            Move::In(_) | Move::Stay => Gait::Stay,
            Move::Walk(_) => Gait::Walk,
            Move::Air(true) => Gait::Jump,
            Move::Air(false) => Gait::Drop,
        };
        let borne = reel.travel(from.spot, from.look, to.look);
        if gait != Gait::Jump && gait != Gait::Drop {
            carried += borne.u;
            lifted += borne.v;
        }
        match legs.last_mut() {
            Some(leg) if leg.gait == gait && matches!(gait, Gait::Stay | Gait::Walk) => {
                leg.to = mark(to);
                leg.until = ticks(to.look);
            }
            _ => legs.push(Leg {
                gait,
                from: mark(from),
                to: mark(to),
                at: ticks(from.look),
                until: ticks(to.look),
            }),
        }
    }
    let entered = search.nodes[nodes[0]].stance.look - GOING_IN;
    Passage {
        wall,
        stand,
        enter: ticks(entered),
        legs,
        leave: ticks(search.nodes[last].stance.look),
        carried: f64::abs(carried),
        lifted,
    }
}
