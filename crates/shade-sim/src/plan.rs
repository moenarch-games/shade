//! What a shadow-player can reach on a wall, worked out without playing.
//!
//! The wall is cut into narrow columns. In each, the places the figure's feet cannot be are the
//! shadows widened by the figure's outline, which for convex shapes is exact; what is left are the
//! column's gaps. The figure stands at the foot of a gap, walks to the next column's, falls, and
//! jumps along the arcs the game's own numbers give. A [`Skill`] makes the figure a little worse
//! than the player's (then a way that is found exists) or a little better (then a way that is not
//! found does not).

use crate::body::Pose;
use crate::convex::Convex;
use crate::game::{ASIDE, DROP, FALL, LEAP, LIFT, REACH, RUN, SHADOW};
use crate::math::{P2, P3, p2, p3};
use crate::props::Block;
use crate::room::{Room, Thing};
use crate::shadow::{Shadows, Wall};
use crate::{TICK, scene};

/// A column's width (metres).
pub(crate) const COLUMN: f64 = 0.1;

/// How the planned figure differs from the real one.
#[derive(Clone, Copy, Debug)]
pub struct Skill {
    pub(crate) leap: f64,
    /// Added to its outline.
    pub(crate) girth: f64,
    /// How high it steps, also from the air.
    pub(crate) step: f64,
    /// How much closer than the game asks it keeps when crossing.
    pub(crate) care: f64,
}

/// A way this figure finds, the player has.
pub const SURE: Skill = Skill {
    leap: LEAP as f64 * 0.95,
    girth: 0.03,
    step: 0.28,
    care: 0.08,
};
/// Where this figure cannot get, the player cannot.
pub const UTMOST: Skill = Skill {
    leap: LEAP as f64 * 1.04,
    girth: -0.03,
    step: 0.5,
    care: -0.08,
};

/// A flat place in the room to stand on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    pub from: P3,
    pub to: P3,
}

/// The tops of the solids, and with `things` those of what stands about, too.
#[must_use]
pub fn surfaces(room: &Room, things: Option<&[Thing]>) -> Vec<Surface> {
    let top = |from: P3, to: P3| Surface {
        from: p3(from.x, to.y, from.z),
        to,
    };
    let mut all: Vec<Surface> = room.solids.iter().map(|s| top(s.from, s.to)).collect();
    let things = things.unwrap_or_default();
    for (i, thing) in things.iter().enumerate() {
        let deck = thing.deck(0.0);
        let own = (&thing.prop().boxes, scene::pose(things, i, 0.0));
        let deck = deck.map(|(deck, pose)| (&deck.boxes, pose));
        for (blocks, pose) in [Some(own), deck].into_iter().flatten() {
            all.extend(blocks.iter().map(|block| upper(block, &pose)));
        }
    }
    all
}

/// The top of a block of something at `pose`.
fn upper(block: &Block, pose: &Pose) -> Surface {
    let (mut low, mut high) = (p3(1e9, 1e9, 1e9), p3(-1e9, -1e9, -1e9));
    for (x, z) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        let corner = p3(block.half.x * x, block.half.y, block.half.z * z);
        let p = pose.place(block.at + corner);
        low = p3(low.x.min(p.x), p.y, low.z.min(p.z));
        high = p3(high.x.max(p.x), p.y, high.z.max(p.z));
    }
    Surface {
        from: low,
        to: high,
    }
}

/// The number [`surfaces`] gives the top of thing `i`: of its first box, or of its deck.
#[must_use]
pub fn top_of(room: &Room, things: &[Thing], i: usize) -> usize {
    let blocks = |thing: &Thing| {
        let deck = thing
            .prop()
            .deck
            .as_ref()
            .filter(|_| thing.motion.is_some());
        thing.prop().boxes.len() + deck.map_or(0, |deck| deck.boxes.len())
    };
    let own = things[i].prop().deck.as_ref();
    room.solids.len()
        + things[..i].iter().map(blocks).sum::<usize>()
        + own.map_or(0, |_| things[i].prop().boxes.len())
}

impl Surface {
    #[must_use]
    pub fn holds(&self, p: P3) -> bool {
        (p.y - self.to.y).abs() < 0.2
            && p.x >= self.from.x
            && p.x <= self.to.x
            && p.z >= self.from.z
            && p.z <= self.to.z
    }

    /// Whether one gets from here to `other` without the wall: a hop up, or down however far.
    pub(crate) fn leads_to(&self, other: &Self) -> bool {
        let gap = |a: (f64, f64), b: (f64, f64)| (b.0 - a.1).max(a.0 - b.1).max(0.0);
        let x = gap((self.from.x, self.to.x), (other.from.x, other.to.x));
        let z = gap((self.from.z, self.to.z), (other.from.z, other.to.z));
        let rise = other.to.y - self.to.y;
        rise < 0.95 && (x * x + z * z).sqrt() < 1.7 + (-rise).max(0.0) * 0.6
    }

    /// Its stretch along the wall, if one can stand on it within reach of the wall.
    pub(crate) fn along(&self, wall: &Wall, reach: f64) -> Option<(f64, f64)> {
        let (a, da) = wall.foot(self.from);
        let (b, db) = wall.foot(self.to);
        (da.min(db) < reach && da.max(db) > 0.3).then_some((a.u.min(b.u), a.u.max(b.u)))
    }
}

/// How the shadow-player moves on: walk to `to`, or jump and steer there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hop {
    pub jump: bool,
    /// Where it starts and where it ends (feet).
    pub from: P2,
    pub to: P2,
}

/// A place in the columns: the column and the gap in it.
pub(crate) type Place = (usize, usize);

/// The columns of a wall with its shadows.
pub struct Columns {
    skill: Skill,
    wall: Wall,
    /// Where feet can be, in each column, from below.
    pub(crate) gaps: Vec<Vec<(f64, f64)>>,
    /// The number of each column's first gap.
    first: Vec<usize>,
    pub(crate) count: usize,
}

/// The figure's outline about its feet.
fn outline(girth: f64) -> Vec<P2> {
    const D: f64 = std::f64::consts::FRAC_1_SQRT_2;
    let (radius, height) = (SHADOW.0 + girth, SHADOW.1);
    let ring = [
        (1.0, 0.0),
        (D, D),
        (0.0, 1.0),
        (-D, D),
        (-1.0, 0.0),
        (-D, -D),
        (0.0, -1.0),
        (D, -D),
    ];
    let around = |v: f64| ring.map(|(x, y)| p2(x * radius, v + y * radius));
    let mut all = around(SHADOW.0).to_vec();
    all.extend(around(height - SHADOW.0));
    all
}

impl Columns {
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn new(wall: &Wall, shadows: &Shadows, skill: Skill) -> Self {
        let count = ((wall.to.u - wall.from.u) / COLUMN).floor() as usize;
        let at = |i: usize| wall.from.u + (i as f64 + 0.5) * COLUMN;
        let mut blocked: Vec<Vec<(f64, f64)>> = vec![Vec::new(); count];
        let outline = outline(skill.girth);
        for solid in shadows.solids() {
            // Feet at p touch the solid where p lies in the solid less the outline.
            let sums = solid
                .corners()
                .iter()
                .flat_map(|&c| outline.iter().map(move |&o| c - o));
            let Some(wide) = Convex::hull(sums.collect()) else {
                continue;
            };
            let (low, high) = wide.bounds();
            let first = ((low.u - wall.from.u) / COLUMN - 0.5).ceil().max(0.0) as usize;
            let last = ((high.u - wall.from.u) / COLUMN - 0.5).floor();
            if last < 0.0 {
                continue;
            }
            for (i, column) in blocked
                .iter_mut()
                .enumerate()
                .take(last as usize + 1)
                .skip(first)
            {
                let u = at(i);
                let mut span = (f64::MAX, f64::MIN);
                for (a, b) in wide.edges() {
                    if (a.u <= u) != (b.u <= u) {
                        let v = a.v + (b.v - a.v) * (u - a.u) / (b.u - a.u);
                        span = (span.0.min(v), span.1.max(v));
                    }
                }
                if span.0 < span.1 {
                    column.push(span);
                }
            }
        }
        let radius = SHADOW.0 + skill.girth;
        let mut first = Vec::with_capacity(count);
        let mut number = 0;
        let gaps: Vec<Vec<(f64, f64)>> = blocked
            .into_iter()
            .enumerate()
            .map(|(i, mut spans)| {
                first.push(number);
                let mut gaps = Vec::new();
                let u = at(i);
                if u > wall.from.u + radius && u < wall.to.u - radius {
                    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
                    let top = wall.to.v - SHADOW.1;
                    let mut foot = wall.from.v;
                    for (low, high) in spans {
                        if low.min(top) > foot + 0.02 {
                            gaps.push((foot, low.min(top)));
                        }
                        foot = foot.max(high);
                    }
                    if top > foot + 0.02 {
                        gaps.push((foot, top));
                    }
                }
                number += gaps.len();
                gaps
            })
            .collect();
        Self {
            skill,
            wall: *wall,
            gaps,
            first,
            count: number,
        }
    }

    #[allow(clippy::cast_precision_loss)]
    pub(crate) fn u(&self, column: usize) -> f64 {
        self.wall.from.u + (column as f64 + 0.5) * COLUMN
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub(crate) fn column(&self, u: f64) -> Option<usize> {
        let i = ((u - self.wall.from.u) / COLUMN).floor();
        (i >= 0.0 && (i as usize) < self.gaps.len()).then_some(i as usize)
    }

    pub(crate) fn at(&self, (column, gap): Place) -> P2 {
        p2(self.u(column), self.gaps[column][gap].0)
    }

    pub(crate) fn number(&self, (column, gap): Place) -> usize {
        self.first[column] + gap
    }

    /// The gap of `column` that holds `v`, or whose foot a figure at `v` steps up to.
    pub(crate) fn gap_at(&self, column: usize, v: f64, step: f64) -> Option<usize> {
        let gaps = self.gaps.get(column)?;
        gaps.iter()
            .position(|&(foot, top)| v >= foot - step && v <= top.max(foot + 0.02))
    }

    /// Whether a figure standing at `place` can be there: below is ground, not the gap's bottom.
    pub(crate) fn is_lost(&self, place: Place) -> bool {
        self.at(place).v < -0.9
    }

    /// Where it comes in from feet at `foot` on the wall.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub(crate) fn entry(&self, foot: P2) -> Option<Place> {
        let (lift, aside) = (LIFT - self.skill.care, ASIDE - self.skill.care);
        // The game looks ever higher, and at each height ever farther aside.
        let mut best: Option<(f64, f64, Place)> = None;
        let columns = (aside / COLUMN).floor() as isize;
        let middle = self.column(foot.u)? as isize;
        for off in -columns..=columns {
            let Ok(column) = usize::try_from(middle + off) else {
                continue;
            };
            let Some(gaps) = self.gaps.get(column) else {
                continue;
            };
            for (i, &(low, top)) in gaps.iter().enumerate() {
                let up = (low - foot.v).max(0.0);
                if up <= lift && foot.v <= top {
                    #[allow(clippy::cast_precision_loss)]
                    let key = ((up * 20.0).ceil(), (off as f64).abs());
                    if best.is_none_or(|(u, o, _)| key < (u, o)) {
                        best = Some((key.0, key.1, (column, i)));
                    }
                    break;
                }
            }
        }
        best.map(|(_, _, place)| place)
    }

    /// Every way on from standing at `place`.
    fn onward(&self, place: Place, mut found: impl FnMut(bool, Place)) {
        let (column, gap) = place;
        let (foot, _) = self.gaps[column][gap];
        for next in [column.wrapping_sub(1), column + 1] {
            if let Some(gap) = self.gap_at(next, foot, self.skill.step) {
                found(false, (next, gap));
            }
        }
        let (dt, run) = (f64::from(TICK) * 2.0, f64::from(RUN));
        for way in [-1.0, 1.0] {
            let mut short = None;
            // Steering on until so far away, and then straight down.
            for reach in [0.35, 0.7, 1.05, 1.4, 1.8, 2.2, 2.7, 3.3] {
                let stop = self.u(column) + way * reach;
                let (mut u, mut v, mut speed) = (self.u(column), foot, self.skill.leap);
                let mut here = place;
                loop {
                    v += speed * dt - f64::from(FALL) * dt * dt / 2.0;
                    speed -= f64::from(FALL) * dt;
                    let next = if (stop - u) * way > 0.0 {
                        let to = u + way * run * dt;
                        if (stop - to) * way < 0.0 { stop } else { to }
                    } else {
                        u
                    };
                    let (low, top) = self.gaps[here.0][here.1];
                    if v > top {
                        (v, speed) = (top, speed.min(0.0));
                    }
                    if v <= low {
                        break;
                    }
                    let step = if speed < 0.0 { self.skill.step } else { 0.0 };
                    if let Some(column) = self.column(next)
                        && (column == here.0 || self.gap_at(column, v, step).is_some())
                    {
                        if column != here.0 {
                            // Two columns are crossed at once now and then: neither may block.
                            let between = column.abs_diff(here.0) > 1
                                && self.gap_at(column.min(here.0) + 1, v, step).is_none();
                            if between {
                                continue;
                            }
                            here = (column, self.gap_at(column, v, step).unwrap_or(0));
                            v = v.max(self.gaps[here.0][here.1].0);
                        }
                        u = next;
                    }
                }
                // Farther stops change nothing once it no longer got as far as this one.
                if short.replace(here) == Some(here) && (stop - u) * way > 0.2 {
                    break;
                }
                if here != place {
                    found(true, here);
                }
            }
        }
    }

    /// The places reached from the `entries`, each with the one before it and how.
    fn flood(&self, entries: impl IntoIterator<Item = Place>) -> Flood {
        let mut came: Vec<Option<(bool, Place)>> = vec![None; self.count];
        let mut order = Vec::new();
        for place in entries {
            let number = self.number(place);
            if came[number].is_none() {
                came[number] = Some((false, place));
                order.push(place);
            }
        }
        let mut next = 0;
        while let Some(&place) = order.get(next) {
            next += 1;
            if self.is_lost(place) {
                continue;
            }
            self.onward(place, |jump, to| {
                let number = self.number(to);
                if came[number].is_none() {
                    came[number] = Some((jump, place));
                    order.push(to);
                }
            });
        }
        Flood { came, order }
    }

    /// The hops that lead to `place`, walks run together.
    fn hops(&self, flood: &Flood, mut place: Place) -> Vec<Hop> {
        let mut hops: Vec<Hop> = Vec::new();
        while let Some((jump, before)) = flood.came[self.number(place)] {
            if before == place {
                break;
            }
            let (from, to) = (self.at(before), self.at(place));
            match hops.last_mut() {
                Some(hop)
                    if !jump && !hop.jump && (hop.to.u - hop.from.u) * (to.u - from.u) > 0.0 =>
                {
                    hop.from = from;
                }
                _ => hops.push(Hop { jump, from, to }),
            }
            place = before;
        }
        hops.reverse();
        hops
    }

    /// The surface one comes out on from `place`, if any.
    pub(crate) fn exit(&self, place: Place, surfaces: &[Surface]) -> Option<usize> {
        let feet = self.at(place);
        let care = self.skill.care;
        let under = |(i, s): (usize, &Surface)| {
            let (from, to) = s.along(&self.wall, 0.42 - care)?;
            let depth = [s.from, s.to].map(|p| self.wall.foot(p).1);
            let y = s.to.y;
            let fits = feet.u > from + care
                && feet.u < to - care
                && depth[0].max(depth[1]) > 0.42 + care
                && y <= feet.v + 0.3 - care
                && y >= feet.v - DROP + care;
            fits.then_some((y, i))
        };
        let below = surfaces.iter().enumerate().filter_map(under);
        below.max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, i)| i)
    }
}

struct Flood {
    came: Vec<Option<(bool, Place)>>,
    order: Vec<Place>,
}

/// One way through a wall.
#[derive(Clone, Debug, PartialEq)]
pub struct Crossing {
    pub wall: usize,
    /// Where the player stands to step in.
    pub stand: P3,
    pub hops: Vec<Hop>,
    /// Which surface it comes out on.
    pub onto: usize,
}

/// The surfaces the player could get to with the things as they are and left alone, at the
/// utmost: whether the goal's is among them says whether the room is passable so.
#[must_use]
pub fn reachable(room: &Room, walls: &[Wall], things: &[Thing], start: P3) -> Vec<Surface> {
    let shadows = scene::shadows(room, walls, things);
    let all = surfaces(room, Some(things));
    let columns: Vec<Columns> = walls
        .iter()
        .zip(&shadows)
        .map(|(wall, shadows)| Columns::new(wall, shadows, UTMOST))
        .collect();
    let mut seen: Vec<bool> = all.iter().map(|s| s.holds(start)).collect();
    loop {
        let before = seen.iter().filter(|&&s| s).count();
        for i in 0..all.len() {
            for j in 0..all.len() {
                if seen[i] && !seen[j] && all[i].leads_to(&all[j]) {
                    seen[j] = true;
                }
            }
        }
        for columns in &columns {
            let mut entries = Vec::new();
            for (surface, _) in all.iter().zip(&seen).filter(|(_, seen)| **seen) {
                let Some((from, to)) = surface.along(&columns.wall, REACH) else {
                    continue;
                };
                let within = |i: &usize| (from..=to).contains(&columns.u(*i));
                let feet = (0..columns.gaps.len()).filter(within);
                entries.extend(feet.filter_map(|i| columns.entry(p2(columns.u(i), surface.to.y))));
            }
            let flood = columns.flood(entries);
            for &place in &flood.order {
                if columns.is_lost(place) {
                    continue;
                }
                if let Some(i) = columns.exit(place, &all) {
                    seen[i] = true;
                }
            }
        }
        if seen.iter().filter(|&&s| s).count() == before {
            break;
        }
    }
    let kept = all.into_iter().zip(seen);
    kept.filter_map(|(surface, seen)| seen.then_some(surface))
        .collect()
}

/// Whether the room's goal is on one of `surfaces`.
#[must_use]
pub fn has_goal(room: &Room, surfaces: &[Surface]) -> bool {
    let foot = goal_foot(room);
    surfaces.iter().any(|surface| surface.holds(foot))
}

/// The middle of the goal, on its floor.
#[must_use]
pub fn goal_foot(room: &Room) -> P3 {
    let (a, b) = room.goal;
    p3((a.x + b.x) / 2.0, a.y + 0.1, (a.z + b.z) / 2.0)
}

/// The surest short way from the solid `from` through a wall onto the solid `onto`, with the
/// things as they are.
#[must_use]
pub fn crossing(
    room: &Room,
    walls: &[Wall],
    things: &[Thing],
    from: usize,
    onto: usize,
) -> Option<Crossing> {
    let shadows = scene::shadows(room, walls, things);
    let all = surfaces(room, None);
    for (wall, plane) in walls.iter().enumerate() {
        let columns = Columns::new(plane, &shadows[wall], SURE);
        let Some((low, high)) = all[from].along(plane, 0.5) else {
            continue;
        };
        let mut entries = Vec::new();
        for i in 0..columns.gaps.len() {
            let u = columns.u(i);
            if u < low + 0.35 || u > high - 0.35 {
                continue;
            }
            let stand = plane.point(p2(u, all[from].to.y), 0.45);
            if is_free(room, things, stand, 0.32, None) {
                entries.extend(columns.entry(p2(u, stand.y)).map(|place| (place, stand)));
            }
        }
        let flood = columns.flood(entries.iter().map(|&(place, _)| place));
        let out = |place: &&Place| {
            let feet = columns.at(**place);
            columns.exit(**place, &all) == Some(onto)
                && is_free(
                    room,
                    things,
                    plane.point(p2(feet.u, all[onto].to.y), 0.42),
                    0.3,
                    None,
                )
                && !columns.is_lost(**place)
        };
        let Some(&last) = flood.order.iter().find(out) else {
            continue;
        };
        let hops = columns.hops(&flood, last);
        let mut first = last;
        while let Some((_, before)) = flood.came[columns.number(first)] {
            if before == first {
                break;
            }
            first = before;
        }
        // Of the places that lead in here, the one straight before it.
        let u = columns.at(first).u;
        let near = |stand: &P3| (plane.foot(*stand).0.u - u).abs();
        let (_, stand) = entries
            .iter()
            .filter(|(place, _)| *place == first)
            .min_by(|a, b| near(&a.1).total_cmp(&near(&b.1)))?;
        return Some(Crossing {
            wall,
            stand: *stand,
            hops,
            onto,
        });
    }
    None
}

/// Whether a figure `radius` wide can stand at `at` among the solids and the things (but `but`).
#[must_use]
pub fn is_free(room: &Room, things: &[Thing], at: P3, radius: f64, but: Option<usize>) -> bool {
    let size = room.size;
    let inside = at.x > radius && at.x < size.x - radius && at.z > radius && at.z < size.z - radius;
    let overlaps = |low: f64, high: f64| at.y + 0.02 < high && at.y + 1.55 > low;
    inside
        && room
            .solids
            .iter()
            .all(|solid| !(overlaps(solid.from.y, solid.to.y) && solid.covers(at, radius)))
        && things.iter().enumerate().all(|(i, thing)| {
            let clear = |blocks: &[Block], pose: &Pose| {
                blocks.iter().all(|block| {
                    let off = pose.local(at) - block.at;
                    let x = (off.x.abs() - block.half.x).max(0.0);
                    let z = (off.z.abs() - block.half.z).max(0.0);
                    let middle = pose.at.y + block.at.y;
                    !overlaps(middle - block.half.y, middle + block.half.y)
                        || x * x + z * z > radius * radius
                })
            };
            but == Some(i)
                || clear(&thing.prop().boxes, &scene::pose(things, i, 0.0))
                    && (thing.deck(0.0)).is_none_or(|(deck, pose)| clear(&deck.boxes, &pose))
        })
}

/// The box around a thing's own boxes: its half width and depth in the room.
#[must_use]
pub fn extent(thing: &Thing) -> (f64, f64) {
    let (cos, sin) = crate::math::eighth(thing.turn);
    thing
        .prop()
        .boxes
        .iter()
        .fold((0.0, 0.0), |(x, z): (f64, f64), block| {
            let at = crate::math::turned(block.at, thing.turn);
            let half = block.half;
            (
                x.max(at.x.abs() + half.x * cos.abs() + half.z * sin.abs()),
                z.max(at.z.abs() + half.z * cos.abs() + half.x * sin.abs()),
            )
        })
}

/// Whether thing `i` can stand where it is: on one floor, clear of everything else by `margin`.
#[must_use]
pub fn stands(room: &Room, things: &[Thing], i: usize, margin: f64) -> bool {
    let thing = &things[i];
    let (x, z) = extent(thing);
    let (x, z) = (x + margin, z + margin);
    let at = thing.at;
    let top = thing
        .prop()
        .boxes
        .iter()
        .fold(0.0, |top: f64, b| top.max(b.at.y + b.half.y));
    let size = room.size;
    let inside = at.x > x && at.x < size.x - x && at.z > z && at.z < size.z - z;
    let apart = |centre: P3, half: (f64, f64)| {
        (at.x - centre.x).abs() > x + half.0 || (at.z - centre.z).abs() > z + half.1
    };
    let on_floor = room.solids.iter().any(|solid| {
        (solid.to.y - at.y).abs() < 0.01
            && at.x - x > solid.from.x - 0.02
            && at.x + x < solid.to.x + 0.02
            && at.z - z > solid.from.z - 0.02
            && at.z + z < solid.to.z + 0.02
    });
    inside
        && on_floor
        && room.solids.iter().all(|solid| {
            let half = (solid.to - solid.from) * 0.5;
            solid.to.y <= at.y + 0.01
                || solid.from.y >= at.y + top
                || apart(solid.from + half, (half.x, half.z))
        })
        && things.iter().enumerate().all(|(j, other)| {
            let swept = || {
                let sweep = scene::sweep(things, j);
                (sweep.iter()).all(|part| apart(part.at, (part.half.x, part.half.z)))
            };
            other.fitting.is_some()
                || j == i
                || other.on.is_some()
                || apart(other.at, extent(other)) && swept()
        })
}

/// A way about a floor: from `from` to `to` over a grid, through what `free` allows, as few
/// straight legs. The last point is `to` itself.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
pub fn route(size: P3, from: P3, to: P3, free: impl Fn(P3) -> bool) -> Option<Vec<P3>> {
    const CELL: f64 = 0.2;
    let (nx, nz) = ((size.x / CELL) as i32, (size.z / CELL) as i32);
    let at = |(x, z): (i32, i32)| {
        p3(
            from.x + f64::from(x) * CELL,
            from.y,
            from.z + f64::from(z) * CELL,
        )
    };
    let clear = |a: P3, b: P3| {
        let steps = ((b - a).length() / 0.08).ceil().max(1.0);
        (0..=steps as i32).all(|i| free(a.lerp(b, f64::from(i) / steps)))
    };
    if !free(to) {
        return None;
    }
    if clear(from, to) {
        return Some(vec![to]);
    }
    let index = |(x, z): (i32, i32)| ((x + nx) * (2 * nz + 1) + z + nz) as usize;
    let mut came = vec![None; ((2 * nx + 1) * (2 * nz + 1)) as usize];
    let mut queue = std::collections::VecDeque::from([(0, 0)]);
    came[index((0, 0))] = Some((0, 0));
    let mut end = None;
    while let Some(cell) = queue.pop_front() {
        let here = at(cell);
        if (here - to).length() < CELL && clear(here, to) {
            end = Some(cell);
            break;
        }
        for (dx, dz) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ] {
            let next = (cell.0 + dx, cell.1 + dz);
            if next.0.abs() > nx || next.1.abs() > nz || came[index(next)].is_some() {
                continue;
            }
            if free(at(next)) && free(here.lerp(at(next), 0.5)) {
                came[index(next)] = Some(cell);
                queue.push_back(next);
            }
        }
    }
    let mut cell = end?;
    let mut points = vec![to, at(cell)];
    while let Some(before) = came[index(cell)] {
        if before == cell {
            break;
        }
        cell = before;
        points.push(at(cell));
    }
    points.reverse();
    // Straight legs as long as they go.
    let mut legs = Vec::new();
    let mut here = 0;
    while here + 1 < points.len() {
        let next = (here + 1..points.len())
            .rev()
            .find(|&j| j == here + 1 || clear(points[here], points[j]))?;
        legs.push(points[next]);
        here = next;
    }
    Some(legs)
}
