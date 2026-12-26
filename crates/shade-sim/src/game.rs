//! The game: the player in the room and in the wall, and the rules of going between the two.

use crate::body::{Placed, Pose};
use crate::hash::Hasher;
use crate::math::{P2, P3, p2, p3};
use crate::motion::Motion;
use crate::props::Handling;
use crate::room::{Fitting, Room, SLIDE, Slide, Thing};
use crate::shadow::{Light, Shadows, Wall};
use crate::{TICK, ground, scene};
use physics_engine::BodyId;
use physics_engine::approximate::{
    Autostep, Body, CharacterMove, CharacterMoveResult, CharacterSettings, Config, ConvexHullDesc,
    Material, Quaternion, QueryFilter, QueryPose, Shape, ShapeCast, Vector, World,
};
use std::sync::Arc;

/// The player's capsule in the room (metres).
pub const BODY: (f64, f64) = (0.26, 1.5);
/// The shadow-player's capsule in the wall: radius and height.
pub const SHADOW: (f64, f64) = (0.2, 1.4);
/// How close to the wall one has to stand to step in.
pub const REACH: f64 = 1.0;
/// How far up, and to either side, stepping in looks for room.
pub const LIFT: f64 = 1.0;
pub const ASIDE: f64 = 0.5;
/// How far below the shadow's feet there has to be a floor to step out onto.
pub const DROP: f64 = 1.3;
/// Ticks that going in or out takes.
pub const CROSSING: u16 = 42;

const WALK: f32 = 3.2;
const PUSH: f32 = 1.7;
const JUMP: f32 = 4.4;
const GRAVITY: f32 = 18.0;
/// The shadow-player's movement (metres, seconds).
pub const RUN: f32 = 3.8;
pub const LEAP: f32 = 7.4;
pub const FALL: f32 = 20.0;
/// How fast either speeds up and slows down, on the ground and in the air.
pub const PULL: f32 = 32.0;
/// Edges the shadow-player pulls itself up over, also from the air.
pub const MANTLE: f32 = 0.4;
/// Ticks after leaving the ground, and before reaching it, in which a jump still counts.
const GRACE: u8 = 8;
const CRANK: f64 = 0.45;
/// The body of a thing's box, and how that was turned when it was made.
type Block = (BodyId, (f64, f64));
/// How far from a thing one can take hold of it.
const GRIP: f64 = 0.7;
/// Where a carried thing hangs: before the player and above the feet.
const CARRIED: (f64, f64) = (0.42, 0.7);
/// How long a cast is pushed against what it is to go up on, in ticks.
const PRESS: u8 = 10;
/// How much higher than its own foot a cast goes up onto a deck.
const HEAVE: f64 = 0.5;
/// What moves may touch what it passes by so much.
const BRUSH: f64 = 0.012;
/// Below this the player has fallen into a gap.
const LOST: f64 = -1.2;

/// What the player does in a tick. Buttons are held or not; the game finds the presses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    /// To the right and towards the camera, in hundredths (−100..=100).
    pub x: i8,
    pub z: i8,
    pub jump: bool,
    /// Step into the wall or out of it.
    pub cross: bool,
    /// Take hold, let go; pick up, set down; work a shutter.
    pub hold: bool,
    /// Turn what one holds.
    pub turn: bool,
    /// Back to before the last change.
    pub rewind: bool,
    pub restart: bool,
}

/// Why the player could not do that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// No plaster within reach.
    NoWall,
    /// The wall is in shadow here, up to as high as one gets.
    NoLight,
    /// Nothing to stand on before the wall here.
    NoFooting,
    /// Something stands there.
    NoRoom,
    /// Only from the ground.
    MidAir,
    /// It is on its way already.
    Running,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Jumped,
    Landed,
    SteppedIn,
    SteppedOut,
    TookHold(usize),
    LetGo(usize),
    Turned(usize),
    Shutter(usize),
    /// A clockwork goes.
    Started(usize),
    /// It has got to the other end.
    Arrived(usize),
    /// Something stands in its way, and it waits.
    Blocked(usize),
    /// A cast goes up onto what carries it, or down from it.
    Shifted(usize),
    Refused(Refusal),
    Fell,
    /// Shadows closed on the shadow-player, and it was put back where it stepped in.
    Squeezed,
    Solved,
}

/// Where the player is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Room,
    /// In the wall of this number.
    Wall(usize),
    /// On the way in or out, for so many more ticks.
    Crossing {
        wall: usize,
        into: bool,
        left: u16,
    },
}

/// The figure, in the room or in the wall (there `at` is on the plaster).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Figure {
    /// The feet.
    pub at: P3,
    pub velocity: Vector,
    /// The way it faces, along the floor.
    pub facing: (f32, f32),
    pub grounded: bool,
}

/// What rewinding brings back.
#[derive(Clone, Debug, PartialEq)]
struct Moment {
    things: Vec<Thing>,
    figure: Figure,
}

/// A room being played.
#[derive(Clone, Debug)]
pub struct Game {
    room: Arc<Room>,
    walls: Vec<Wall>,
    things: Vec<Thing>,
    /// The thing held, and what rests on it.
    held: Option<usize>,
    riders: Vec<usize>,
    figure: Figure,
    /// Feet on the wall while in it.
    at: P2,
    mode: Mode,
    shadows: Vec<Shadows>,
    /// What throws them.
    lights: Vec<Light>,
    pieces: Vec<Vec<P3>>,
    /// How far what the shadow-player stands on has carried it in the last tick.
    borne: P2,
    /// The speed along the wall of the ground it jumped from, kept until it lands (metres a second).
    drift: f32,
    /// What the player stands on in the room, if that is a thing, and how that carried it in the last
    /// tick (metres).
    footing: Option<usize>,
    sway: P3,
    /// How that carries it on each tick after it has jumped off.
    leap: P3,
    /// The deck that what is held is pushed against, and for how many ticks.
    pressed: Option<(usize, u8)>,
    /// How many ticks something had to wait for what is in its way.
    holdups: u32,
    /// Counts the changes of the shadows, for who paints them.
    revision: u64,
    solids: World,
    body: BodyId,
    /// The bodies of each thing, its deck's last, and how each stands.
    bodies: Vec<Vec<Block>>,
    /// The wall's world while the player is in it: the shadows as prisms.
    prisms: Option<(World, BodyId)>,
    /// Where the player last stood well.
    safe: P3,
    entered: P3,
    off_ground: u8,
    wants_jump: u8,
    before: Input,
    history: Vec<Moment>,
    ticks: u64,
    solved: bool,
}

#[allow(clippy::cast_possible_truncation)]
fn vector(p: P3) -> Vector {
    Vector(p.x as f32, p.y as f32, p.z as f32)
}

fn point(v: Vector) -> P3 {
    p3(f64::from(v.0), f64::from(v.1), f64::from(v.2))
}

#[allow(clippy::cast_possible_truncation)]
fn capsule((radius, height): (f64, f64)) -> Shape {
    Shape::capsule((height / 2.0 - radius) as f32, radius as f32)
}

fn spin(step: u8) -> Quaternion {
    let half = f32::from(step) * core::f32::consts::FRAC_PI_8;
    Quaternion(0.0, libm::sinf(half), 0.0, libm::cosf(half))
}

/// What a box turned so is to the engine; an eighth of a turn as ever.
#[allow(clippy::cast_possible_truncation)]
fn standing((cos, sin): (f64, f64)) -> Quaternion {
    let step = (0..8).find(|&step| crate::math::eighth(step) == (cos, sin));
    step.map_or_else(
        || {
            let half = libm::atan2(sin, cos) / 2.0;
            Quaternion(0.0, libm::sin(half) as f32, 0.0, libm::cos(half) as f32)
        },
        spin,
    )
}

fn boxed(placed: &Placed) -> Body {
    let mut body = Body::new(Shape::Box(vector(placed.half)), vector(placed.at), 0.0);
    body.orientation = standing(placed.spin);
    body
}

fn world() -> World {
    World::new(Config {
        gravity: Vector::ZERO,
        ..Config::default()
    })
    .expect("a valid configuration")
}

/// Adds a character with its feet at `feet`.
fn character(world: &mut World, size: (f64, f64), feet: P3, slope: f32) -> BodyId {
    let centre = p3(feet.x, feet.y + size.1 / 2.0, feet.z);
    let mut body = Body::keyed(u64::MAX, capsule(size), vector(centre), 1.0);
    body.external = true;
    let id = world.add_body(body).expect("a figure in the room");
    let settings = CharacterSettings {
        max_slope: slope,
        snap_to_ground: Some(0.12),
        ..world.character_settings()
    };
    world
        .add_character(id, settings)
        .expect("a figure can walk");
    id
}

/// Moves a character and reports it; a move the engine cannot make is none.
fn walk(
    world: &mut World,
    body: BodyId,
    desired: Vector,
    step: Option<f32>,
) -> CharacterMoveResult {
    let mut results = Vec::with_capacity(1);
    let autostep = step.map(|max_height| Autostep {
        max_height,
        min_width: 0.08,
    });
    let once = CharacterMove {
        body,
        desired,
        exclude: None,
        autostep,
    };
    let moved = world.move_characters(&[once], &mut results);
    debug_assert!(moved.is_ok(), "{moved:?}");
    results.pop().unwrap_or(CharacterMoveResult {
        body,
        translation: Vector::ZERO,
        depenetration: Vector::ZERO,
        pushed: Vector::ZERO,
        grounded: true,
        ground_contact: true,
        support: None,
        contacts: 0,
        tether: Vector::ZERO,
    })
}

fn approach(value: f32, to: f32, by: f32) -> f32 {
    if value < to {
        (value + by).min(to)
    } else {
        (value - by).max(to)
    }
}

/// Whether the shadow-player fits with its feet at `feet`, `margin` from everything solid.
#[must_use]
pub fn fits(wall: &Wall, shadows: &Shadows, feet: P2, margin: f64) -> bool {
    let (radius, height) = SHADOW;
    let (low, high) = (
        p2(feet.u, feet.v + radius),
        p2(feet.u, feet.v + height - radius),
    );
    feet.u >= wall.from.u + radius + margin
        && feet.u <= wall.to.u - radius - margin
        && feet.v >= wall.from.v
        && feet.v + height <= wall.to.v
        && shadows
            .solids()
            .all(|solid| solid.distance(low, high) > radius + margin)
}

/// Where the shadow-player appears when the player steps into the wall at `foot`: there, or as
/// little aside and above as it takes.
#[must_use]
pub fn way_in(wall: &Wall, shadows: &Shadows, foot: P2) -> Option<P2> {
    const STEP: f64 = 0.05;
    let (up, aside) = (LIFT / STEP, ASIDE / STEP);
    for lift in 0..=up as u32 {
        for off in 0..=aside as u32 {
            for sign in [1.0, -1.0] {
                let at = p2(
                    foot.u + sign * f64::from(off) * STEP,
                    foot.v + 0.01 + f64::from(lift) * STEP,
                );
                if fits(wall, shadows, at, 0.005) {
                    return Some(at);
                }
            }
        }
    }
    None
}

impl Game {
    /// Starts `room`.
    #[must_use]
    pub fn new(room: impl Into<Arc<Room>>) -> Self {
        let room = room.into();
        let figure = Figure {
            at: room.start,
            velocity: Vector::ZERO,
            facing: (0.0, -1.0),
            grounded: true,
        };
        let mut solids = world();
        let body = character(&mut solids, BODY, figure.at, 0.8);
        let mut game = Self {
            walls: room.walls(),
            things: room.things.clone(),
            held: None,
            riders: Vec::new(),
            figure,
            at: P2::default(),
            mode: Mode::Room,
            shadows: Vec::new(),
            lights: Vec::new(),
            pieces: Vec::new(),
            borne: P2::default(),
            drift: 0.0,
            footing: None,
            sway: P3::default(),
            leap: P3::default(),
            pressed: None,
            holdups: 0,
            revision: 0,
            solids,
            body,
            bodies: Vec::new(),
            prisms: None,
            safe: figure.at,
            entered: figure.at,
            off_ground: 0,
            wants_jump: 0,
            before: Input::default(),
            history: Vec::new(),
            ticks: 0,
            solved: false,
            room,
        };
        game.build();
        game.cast();
        game
    }

    #[must_use]
    pub fn room(&self) -> &Room {
        &self.room
    }

    #[must_use]
    pub fn shared_room(&self) -> &Arc<Room> {
        &self.room
    }

    #[must_use]
    pub fn walls(&self) -> &[Wall] {
        &self.walls
    }

    #[must_use]
    pub fn things(&self) -> &[Thing] {
        &self.things
    }

    #[must_use]
    pub fn held(&self) -> Option<usize> {
        self.held
    }

    #[must_use]
    pub fn figure(&self) -> &Figure {
        &self.figure
    }

    /// The shadow-player's feet on the wall it is in.
    #[must_use]
    pub fn on_wall(&self) -> P2 {
        self.at
    }

    #[must_use]
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The shadows of each of [`Self::walls`].
    #[must_use]
    pub fn shadows(&self) -> &[Shadows] {
        &self.shadows
    }

    /// The lights that throw them, by the numbers the shadows know them by.
    #[must_use]
    pub fn lights(&self) -> &[Light] {
        &self.lights
    }

    /// The convex pieces that throw them, likewise.
    #[must_use]
    pub fn pieces(&self) -> &[Vec<P3>] {
        &self.pieces
    }

    /// Whether anything goes on by itself just now.
    #[must_use]
    pub fn is_moving(&self) -> bool {
        self.things.iter().any(|thing| {
            thing.slide.is_some()
                || thing
                    .motion
                    .is_some_and(|motion| motion.goes() && !motion.waits)
        })
    }

    /// How many ticks something had to wait, so far, for what was in its way.
    #[must_use]
    pub fn holdups(&self) -> u32 {
        self.holdups
    }

    /// The thing the player stands on in the room, if it stands on any.
    #[must_use]
    pub fn footing(&self) -> Option<usize> {
        self.footing
    }

    /// The shadows `early` ticks before the last one played, for who shows moments between two:
    /// the very projection the player stands on.
    #[must_use]
    pub fn shadows_before(&self, early: f64) -> Vec<Shadows> {
        let (_, lights) = scene::lights_at(&self.things, -early);
        let pieces = scene::pieces_at(&self.room, &self.things, -early);
        let mut shadows = self.shadows.clone();
        for (wall, shadows) in self.walls.iter().zip(&mut shadows) {
            let moved = |i: usize| lights[i] != self.lights[i];
            let shifted = |i: usize| pieces[i] != self.pieces[i];
            shadows.recast(wall, &lights, &pieces, moved, shifted);
        }
        shadows
    }

    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    #[must_use]
    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    #[must_use]
    pub fn solved(&self) -> bool {
        self.solved
    }

    /// How many changes can be taken back.
    #[must_use]
    pub fn rewinds(&self) -> usize {
        self.history.len()
    }

    /// The room's collision anew: solids, outer walls, things (but what is held) and the player.
    fn build(&mut self) {
        let mut solids = world();
        let size = self.room.size;
        let mut wall = |from: P3, to: P3| {
            let (centre, half) = ((from + to) * 0.5, (to - from) * 0.5);
            let body = Body::new(Shape::Box(vector(half)), vector(centre), 0.0);
            solids.add_body(body).expect("a box of the room");
        };
        for solid in &self.room.solids {
            wall(solid.from, solid.to);
        }
        let (low, high) = (self.room.bottom - 1.0, size.y + 2.0);
        wall(p3(-1.0, low, -1.0), p3(size.x + 1.0, high, 0.0));
        wall(p3(-1.0, low, size.z), p3(size.x + 1.0, high, size.z + 1.0));
        wall(p3(-1.0, low, 0.0), p3(0.0, high, size.z));
        wall(p3(size.x, low, 0.0), p3(size.x + 1.0, high, size.z));
        self.bodies = (0..self.things.len())
            .map(|i| {
                if self.held == Some(i) || self.riders.contains(&i) {
                    return Vec::new();
                }
                let (own, deck) = scene::placed(&self.things, i, 0.0);
                let add = |placed: &Placed| {
                    let id = solids.add_body(boxed(placed)).expect("a box of a thing");
                    (id, placed.spin)
                };
                own.iter().chain(&deck).map(add).collect()
            })
            .collect();
        self.body = character(&mut solids, BODY, self.figure.at, 0.8);
        self.solids = solids;
    }

    fn cast(&mut self) {
        self.lights = scene::lights(&self.things).1;
        self.pieces = scene::pieces(&self.room, &self.things);
        let shadows = |wall| Shadows::new(wall, &self.lights, &self.pieces);
        self.shadows = self.walls.iter().map(shadows).collect();
        self.revision += 1;
        if let Mode::Wall(wall) = self.mode {
            self.settle(wall);
        }
    }

    /// Lets what moves by itself go on for a tick, its shadows with it, and the player with what it
    /// stands on: in the room a thing, in the wall a shadow.
    fn pass(&mut self, events: &mut Vec<Event>) {
        let mut stirred = false;
        self.sway = P3::default();
        for i in 0..self.things.len() {
            if let Some(slide) = &mut self.things[i].slide {
                slide.left -= 1;
                if slide.left == 0 {
                    self.things[i].slide = None;
                }
                self.follow(i);
                stirred = true;
            }
            let Some(was) = self.things[i].motion.filter(|motion| motion.running) else {
                continue;
            };
            let borne = self
                .footing
                .filter(|_| matches!(self.mode, Mode::Room | Mode::Crossing { into: false, .. }))
                .filter(|&on| scene::root(&self.things, on) == i)
                .map(|on| {
                    let pose = scene::footing(&self.things, on, 0.0);
                    (on, pose.local(self.figure.at))
                });
            let bears = self.things[i].prop().deck.is_some();
            let before = if bears {
                scene::carried(&self.things, i, 0.0)
            } else {
                Vec::new()
            };
            let motion = self.things[i].motion.as_mut().expect("it runs");
            motion.advance(1);
            let arrived = !motion.running;
            if bears {
                let feet =
                    borne.map(|(on, local)| scene::footing(&self.things, on, 0.0).place(local));
                if self.is_barred(i, &before, feet) {
                    self.holdups += 1;
                    if !was.waits {
                        events.push(Event::Blocked(i));
                    }
                    self.things[i].motion = Some(Motion { waits: true, ..was });
                    continue;
                }
                for j in 0..self.things.len() {
                    if scene::root(&self.things, j) == i {
                        self.follow(j);
                    }
                }
                if let Some(feet) = feet {
                    self.sway = feet - self.figure.at;
                    self.set(feet);
                }
            }
            stirred = true;
            if arrived {
                events.push(Event::Arrived(i));
            }
        }
        self.borne = P2::default();
        if !stirred {
            return;
        }
        let (_, lights) = scene::lights(&self.things);
        let pieces = scene::pieces(&self.room, &self.things);
        let moved: Vec<bool> = lights
            .iter()
            .zip(&self.lights)
            .map(|(now, was)| now != was)
            .collect();
        let shifted: Vec<bool> = pieces
            .iter()
            .zip(&self.pieces)
            .map(|(now, was)| now != was)
            .collect();
        if !moved.contains(&true) && !shifted.contains(&true) {
            return;
        }
        let inside = match self.mode {
            Mode::Wall(wall)
            | Mode::Crossing {
                wall, into: true, ..
            } => Some(wall),
            _ => None,
        };
        let bearing = inside.filter(|_| self.figure.grounded).and_then(|wall| {
            let (plane, shadows) = (&self.walls[wall], &self.shadows[wall]);
            let spot = ground::under(
                plane,
                shadows,
                &self.lights,
                &self.pieces,
                self.at,
                ground::SOLE,
            )?;
            let was = spot.at(plane, &self.lights, &self.pieces)?;
            Some(spot.at(plane, &lights, &pieces)? - was)
        });
        (self.lights, self.pieces) = (lights, pieces);
        for (wall, shadows) in self.walls.iter().zip(&mut self.shadows) {
            let (lights, pieces) = (&self.lights, &self.pieces);
            shadows.recast(wall, lights, pieces, |i| moved[i], |i| shifted[i]);
        }
        self.revision += 1;
        if let Some(wall) = inside {
            self.borne = bearing.unwrap_or_default();
            self.bear(wall, events);
        }
    }

    /// Whether something is in the way of the carrier `i` where it is now: a solid, another thing,
    /// the player before it, or something before the player it carries, whose feet are at `feet`.
    fn is_barred(&self, i: usize, before: &[Placed], feet: Option<P3>) -> bool {
        let things = &self.things;
        let group = scene::carried(things, i, 0.0);
        let size = self.room.size;
        let outside = |placed: &Placed| {
            let (x, z) = placed.extent();
            placed.at.x - x < -BRUSH
                || placed.at.z - z < -BRUSH
                || placed.at.x + x > size.x + BRUSH
                || placed.at.z + z > size.z + BRUSH
        };
        if group.iter().any(outside) {
            return true;
        }
        let mut others: Vec<Placed> = self
            .room
            .solids
            .iter()
            .map(|solid| Placed::between(solid.from, solid.to))
            .collect();
        for j in 0..things.len() {
            let (own, deck) = scene::placed(things, j, 0.0);
            if j == i || scene::root(things, j) != i {
                others.extend(own);
            }
            if j != i {
                others.extend(deck);
            }
        }
        if (group.iter()).any(|part| others.iter().any(|other| part.meets(other, -BRUSH))) {
            return true;
        }
        let height = BODY.1;
        match (feet, self.mode) {
            (Some(feet), _) => {
                let r = BODY.0 - BRUSH;
                feet.x < r
                    || feet.z < r
                    || feet.x > size.x - r
                    || feet.z > size.z - r
                    || others
                        .iter()
                        .any(|other| other.touches(feet, BODY.0 - 0.02, height))
            }
            (None, Mode::Wall(_) | Mode::Crossing { into: true, .. }) => false,
            // Whoever leans on it does not hold it up, unless it comes nearer.
            _ => group.iter().zip(before).any(|(now, was)| {
                let gap = now.gap(self.figure.at, height);
                gap.is_some_and(|gap| {
                    let was = was.gap(self.figure.at, height).unwrap_or(f64::MAX);
                    gap < BODY.0 + BRUSH && gap < was - 1e-9
                })
            }),
        }
    }

    /// Puts the bodies of thing `i` where it is now.
    fn follow(&mut self, i: usize) {
        if self.bodies[i].is_empty() {
            return;
        }
        let (own, deck) = scene::placed(&self.things, i, 0.0);
        for (body, placed) in self.bodies[i].iter_mut().zip(own.iter().chain(&deck)) {
            if body.1 == placed.spin {
                let moved = self.solids.set_static_position(body.0, vector(placed.at));
                debug_assert!(moved.is_ok(), "{moved:?}");
            } else {
                self.solids.remove_body(body.0);
                let id = self.solids.add_body(boxed(placed));
                *body = (id.expect("a box of a thing"), placed.spin);
            }
        }
    }

    /// Moves the shadow-player with its ground, and out of the way of what moves into it.
    fn bear(&mut self, wall: usize, events: &mut Vec<Event>) {
        let (plane, shadows) = (&self.walls[wall], &self.shadows[wall]);
        let to = self.at + self.borne;
        let place = ground::make_room(plane, shadows, to)
            .or_else(|| ground::nearest_free(plane, shadows, to));
        if let Some(at) = place {
            self.at = at;
            self.fill(wall);
            self.show(wall);
        } else {
            events.push(Event::Squeezed);
            self.thrown_out();
        }
    }

    /// Whether the boxes of `thing`, which stands on none, are clear of the room and the other
    /// things, and of the player but if `around` it.
    fn is_clear(&self, thing: &Thing, around: bool) -> bool {
        const SLACK: f64 = 0.012;
        let mut hits = Vec::new();
        let filter = QueryFilter {
            exclude: around.then_some(self.body),
            ..QueryFilter::default()
        };
        let stands = Pose::new(thing.at, thing.turn);
        thing.prop().boxes.iter().all(|block| {
            let half = block.half - p3(SLACK, SLACK, SLACK);
            let mut at = stands.place(block.at);
            at.y += SLACK;
            let pose = QueryPose {
                orientation: spin(thing.turn),
                ..QueryPose::new(Shape::Box(vector(half)), vector(at))
            };
            hits.clear();
            let asked = self.solids.overlap_shape(pose, filter, &mut hits);
            asked.is_ok() && hits.is_empty()
        })
    }

    /// The top of what is under `at` within `down`, seen from `at`.
    fn floor_under(&self, at: P3, down: f64) -> Option<f64> {
        self.ground_under(at, down).map(|(top, _)| top)
    }

    /// The thing whose body this is, unless it is a carrier's clockwork.
    fn owner(&self, body: BodyId) -> Option<usize> {
        let of = |(i, bodies): (usize, &Vec<Block>)| {
            let part = bodies.iter().position(|&(id, _)| id == body)?;
            let prop = self.things[i].prop();
            (prop.deck.is_none() || part >= prop.boxes.len()).then_some(i)
        };
        self.bodies.iter().enumerate().find_map(of)
    }

    /// The same, and the thing it is.
    fn ground_under(&self, at: P3, down: f64) -> Option<(f64, Option<usize>)> {
        let ball = 0.05;
        let cast = ShapeCast::new(
            QueryPose::new(Shape::Sphere(ball), vector(at)),
            Vector(0.0, -(down as f32), 0.0),
        );
        let filter = QueryFilter {
            exclude: Some(self.body),
            ..QueryFilter::default()
        };
        let mut hits = Vec::new();
        self.solids.cast_shape(cast, filter, &mut hits).ok()?;
        let hit = hits.first()?;
        (hit.normal.1 > 0.7 && !hit.starts_overlapping).then(|| {
            let top = at.y - f64::from(hit.fraction) * down - f64::from(ball);
            (top, self.owner(hit.body))
        })
    }

    /// The thing the player would take hold of.
    #[must_use]
    pub fn focus(&self) -> Option<usize> {
        if self.held.is_some() || self.mode != Mode::Room {
            return None;
        }
        let me = self.figure.at;
        let score = |(i, thing): (usize, &Thing)| {
            let handling = thing.prop().handling;
            if thing.fixed || handling == Handling::Fixed {
                return None;
            }
            let grip = scene::grip(&self.things, i);
            if (grip.y - me.y).abs() > 1.4 {
                return None;
            }
            let off = p3(me.x - grip.x, 0.0, me.z - grip.z);
            let pose = scene::pose(&self.things, i, 0.0);
            let hangs = thing.prop().boxes.is_empty();
            let blocks = match &thing.prop().deck {
                Some(deck) if hangs => &deck.boxes,
                _ => &thing.prop().boxes,
            };
            let boxes = blocks.iter().map(|block| {
                // The gap to the box, in the thing's own frame.
                let local = pose.local(pose.at + off) - block.at;
                let x = (local.x.abs() - block.half.x).max(0.0);
                let z = (local.z.abs() - block.half.z).max(0.0);
                (x * x + z * z).sqrt()
            });
            let light = thing.prop().light.is_some();
            let gap = match handling {
                Handling::Crank | Handling::Shutter | Handling::Start if !hangs || light => {
                    (off.length() - 0.3).max(0.0)
                }
                _ => boxes.fold(f64::INFINITY, f64::min),
            };
            let toward = off * (-1.0 / off.length().max(0.01));
            let facing = f64::from(self.figure.facing.0) * toward.x
                + f64::from(self.figure.facing.1) * toward.z;
            // A small thing on a big one is meant when both are near.
            let small = if handling == Handling::Carry {
                0.25
            } else {
                0.0
            };
            (gap <= GRIP).then_some((gap - 0.35 * facing - small, i))
        };
        let near = self.things.iter().enumerate().filter_map(score);
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, i)| i)
    }

    /// The plaster wall the player could step into here, and how far off it is.
    #[must_use]
    pub fn wall_near(&self) -> Option<(usize, P2)> {
        let near = |(i, wall): (usize, &Wall)| {
            let (foot, distance) = wall.foot(self.figure.at);
            let inside = foot.u > wall.from.u && foot.u < wall.to.u;
            (inside && distance <= REACH).then_some((distance, i, foot))
        };
        let walls = self.walls.iter().enumerate().filter_map(near);
        walls
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i, foot)| (i, foot))
    }

    /// Where the player would come out of the wall from here.
    ///
    /// # Errors
    ///
    /// If there is no footing before the wall, or no room.
    pub fn way_out(&self, wall: usize) -> Result<P3, Refusal> {
        self.out(wall).map(|(feet, _)| feet)
    }

    /// The same, and the thing it would come out on.
    fn out(&self, wall: usize) -> Result<(P3, Option<usize>), Refusal> {
        let plane = &self.walls[wall];
        let mut why = Refusal::NoFooting;
        for aside in [0.0, 0.15, -0.15, 0.3, -0.3] {
            for distance in [0.42, 0.6] {
                let from = plane.point(p2(self.at.u + aside, self.at.v + 0.3), distance);
                let Some((floor, on)) = self.ground_under(from, DROP + 0.3) else {
                    // Something may stand there that is higher than one steps out over.
                    let above = from + p3(0.0, BODY.1, 0.0);
                    if self.floor_under(above, BODY.1).is_some() {
                        why = Refusal::NoRoom;
                    }
                    continue;
                };
                let feet = p3(from.x, floor + 0.01, from.z);
                let centre = p3(feet.x, feet.y + BODY.1 / 2.0, feet.z);
                let pose = QueryPose::new(capsule(BODY), vector(centre));
                let filter = QueryFilter {
                    exclude: Some(self.body),
                    ..QueryFilter::default()
                };
                let mut hits = Vec::new();
                let asked = self.solids.overlap_shape(pose, filter, &mut hits);
                if asked.is_ok() && hits.is_empty() {
                    return Ok((feet, on));
                }
                why = Refusal::NoRoom;
            }
        }
        Err(why)
    }

    /// Where the shadow-player would appear if the player stepped in from here.
    #[must_use]
    pub fn entry(&self) -> Option<(usize, P2)> {
        if self.mode != Mode::Room || !self.figure.grounded {
            return None;
        }
        let (wall, foot) = self.wall_near()?;
        way_in(&self.walls[wall], &self.shadows[wall], foot).map(|at| (wall, at))
    }

    /// Whether, and why not, the player could cross here.
    ///
    /// # Errors
    ///
    /// The reason it cannot.
    pub fn can_cross(&self) -> Result<(), Refusal> {
        match self.mode {
            Mode::Room => {
                if !self.figure.grounded {
                    return Err(Refusal::MidAir);
                }
                let (wall, foot) = self.wall_near().ok_or(Refusal::NoWall)?;
                way_in(&self.walls[wall], &self.shadows[wall], foot)
                    .map(|_| ())
                    .ok_or(Refusal::NoLight)
            }
            Mode::Wall(_) if !self.figure.grounded => Err(Refusal::MidAir),
            Mode::Wall(wall) => self.way_out(wall).map(|_| ()),
            Mode::Crossing { .. } => Err(Refusal::MidAir),
        }
    }

    /// Plays one tick.
    pub fn tick(&mut self, input: Input) -> Vec<Event> {
        let was = std::mem::replace(&mut self.before, input);
        let mut events = Vec::new();
        self.ticks += 1;
        if input.jump && !was.jump {
            self.wants_jump = GRACE;
        }
        if input.restart && !was.restart {
            self.over();
            return events;
        }
        if input.rewind && !was.rewind {
            self.back();
            return events;
        }
        self.pass(&mut events);
        match self.mode {
            Mode::Crossing { wall, into, left } => {
                self.figure.velocity = Vector::ZERO;
                let moves = |thing: &Thing| thing.motion.is_some() || thing.slide.is_some();
                if into && self.things.iter().any(moves) {
                    // On its way in it is a shadow already, and goes with its ground.
                    self.run(wall, Input::default(), &mut events);
                    if self.mode == Mode::Room {
                        return events;
                    }
                }
                self.mode = match (left, into) {
                    (0, true) => Mode::Wall(wall),
                    (0, false) => Mode::Room,
                    _ => Mode::Crossing {
                        wall,
                        into,
                        left: left - 1,
                    },
                };
            }
            Mode::Room => {
                if input.cross && !was.cross {
                    self.step_in(&mut events);
                } else {
                    if input.hold && !was.hold {
                        self.grasp(&mut events);
                    }
                    if input.turn && !was.turn {
                        self.turn(&mut events);
                    }
                    self.walk(input, &mut events);
                }
            }
            Mode::Wall(wall) => {
                if input.cross && !was.cross {
                    self.step_out(wall, &mut events);
                } else {
                    self.run(wall, input, &mut events);
                }
            }
        }
        if !self.solved && self.mode == Mode::Room && self.room.is_goal(self.figure.at) {
            self.solved = true;
            events.push(Event::Solved);
        }
        events
    }

    /// Puts the things elsewhere from outside the player's hands, all at once. A shadow-player goes
    /// to the nearest free place or out of the wall.
    pub fn rearrange(&mut self, things: Vec<Thing>) {
        self.held = None;
        self.riders.clear();
        self.things = things;
        self.build();
        self.cast();
    }

    fn remember(&mut self) {
        let moment = Moment {
            things: self.things.clone(),
            figure: self.figure,
        };
        if self.history.last() != Some(&moment) {
            self.history.push(moment);
        }
    }

    /// Starts the room over: everything where it was at first, the clocks too.
    fn over(&mut self) {
        self.history.clear();
        self.bring_back(Moment {
            things: self.room.things.clone(),
            figure: Figure {
                at: self.room.start,
                velocity: Vector::ZERO,
                facing: (0.0, -1.0),
                grounded: true,
            },
        });
    }

    /// Takes back the last change: what moves by itself is where it was then, and goes on.
    fn back(&mut self) {
        if let Some(moment) = self.history.pop() {
            self.bring_back(moment);
        }
    }

    fn bring_back(&mut self, moment: Moment) {
        self.held = None;
        self.riders.clear();
        self.pressed = None;
        self.footing = None;
        self.things = moment.things;
        self.figure = moment.figure;
        (self.sway, self.leap) = (P3::default(), P3::default());
        self.figure.velocity = Vector::ZERO;
        self.safe = self.figure.at;
        self.mode = Mode::Room;
        self.prisms = None;
        self.solved = false;
        self.build();
        self.cast();
    }

    fn step_in(&mut self, events: &mut Vec<Event>) {
        if let Err(why) = self.can_cross() {
            events.push(Event::Refused(why));
            return;
        }
        if let Some(thing) = self.held {
            self.grasp(events);
            if self.held == Some(thing) {
                return;
            }
        }
        // What was let go may have changed the light.
        let Some((wall, foot)) = self.wall_near() else {
            return;
        };
        let Some(at) = way_in(&self.walls[wall], &self.shadows[wall], foot) else {
            events.push(Event::Refused(Refusal::NoLight));
            return;
        };
        self.remember();
        self.entered = self.figure.at;
        self.at = at;
        self.enter(wall);
        self.mode = Mode::Crossing {
            wall,
            into: true,
            left: CROSSING,
        };
        events.push(Event::SteppedIn);
    }

    /// Puts the shadow-player into the wall, at rest.
    fn enter(&mut self, wall: usize) {
        self.fill(wall);
        self.figure.velocity = Vector::ZERO;
        self.figure.grounded = true;
        self.off_ground = 0;
        self.wants_jump = 0;
        self.drift = 0.0;
        self.show(wall);
    }

    /// Builds the wall's world around the shadow-player.
    fn fill(&mut self, wall: usize) {
        let plane = self.walls[wall];
        let mut prisms = world();
        let mut fixed = |from: P2, to: P2| {
            let half = vector(p3((to.u - from.u) / 2.0, (to.v - from.v) / 2.0, 1.0));
            let centre = vector(p3((from.u + to.u) / 2.0, (from.v + to.v) / 2.0, 0.0));
            prisms
                .add_body(Body::new(Shape::Box(half), centre, 0.0))
                .expect("the wall's edge");
        };
        let (a, b) = (plane.from, plane.to);
        fixed(p2(a.u - 1.0, a.v - 1.0), p2(b.u + 1.0, a.v));
        fixed(p2(a.u - 1.0, b.v), p2(b.u + 1.0, b.v + 1.0));
        fixed(p2(a.u - 1.0, a.v), p2(a.u, b.v));
        fixed(p2(b.u, a.v), p2(b.u + 1.0, b.v));
        for solid in self.shadows[wall].solids() {
            let (low, high) = solid.bounds();
            let centre = vector(p3((low.u + high.u) / 2.0, (low.v + high.v) / 2.0, 0.0));
            let corner = |p: &P2, z: f64| vector(p3(p.u, p.v, z)) - centre;
            let corners = solid.corners().iter();
            let vertices = corners
                .flat_map(|p| [corner(p, -1.0), corner(p, 1.0)])
                .collect();
            let hull = ConvexHullDesc {
                vertices,
                position: centre,
                material: Material::default(),
            };
            // Only a sliver is refused: nothing one could stand on.
            let _ = prisms.add_convex_hull(hull, None);
        }
        let feet = p3(self.at.u, self.at.v, 0.0);
        let body = character(&mut prisms, SHADOW, feet, 0.96);
        self.prisms = Some((prisms, body));
    }

    /// Puts the figure where the shadow is.
    fn show(&mut self, wall: usize) {
        self.figure.at = self.walls[wall].point(self.at, 0.0);
    }

    /// The shadows changed under the shadow-player: it goes to the nearest place that has room,
    /// or is thrown out where it came in.
    fn settle(&mut self, wall: usize) {
        match way_in(&self.walls[wall], &self.shadows[wall], self.at) {
            Some(at) => {
                self.at = at;
                self.enter(wall);
            }
            None => self.thrown_out(),
        }
    }

    fn thrown_out(&mut self) {
        self.prisms = None;
        self.mode = Mode::Room;
        self.stand_clear(self.entered);
    }

    /// Puts the player into the room at `feet`, or as near as there is room by now.
    fn stand_clear(&mut self, feet: P3) {
        const STEP: f64 = 0.15;
        let free = |x: f64, z: f64| {
            let from = p3(feet.x + x, feet.y + 0.6, feet.z + z);
            let (floor, on) = self.ground_under(from, 0.9)?;
            let at = p3(from.x, floor + 0.01, from.z);
            let centre = p3(at.x, at.y + BODY.1 / 2.0, at.z);
            let filter = QueryFilter {
                exclude: Some(self.body),
                ..QueryFilter::default()
            };
            let mut hits = Vec::new();
            let pose = QueryPose::new(capsule(BODY), vector(centre));
            let asked = self.solids.overlap_shape(pose, filter, &mut hits);
            (asked.is_ok() && hits.is_empty()).then_some((at, on))
        };
        // Where nothing moves nothing has come to stand there.
        let moves = self.things.iter().any(|thing| thing.prop().deck.is_some());
        let place = moves.then(|| {
            (0..12).find_map(|ring| {
                let far = f64::from(ring) * STEP;
                (0..8).find_map(|way| {
                    let (x, z) = crate::math::eighth(way);
                    free(x * far, z * far)
                })
            })
        });
        let (at, on) = place.flatten().unwrap_or((feet, None));
        self.stand(at);
        self.footing = on;
    }

    /// Puts the player into the room at `feet`.
    fn stand(&mut self, feet: P3) {
        self.set(feet);
        self.footing = None;
        self.sway = P3::default();
        self.leap = P3::default();
        self.figure.velocity = Vector::ZERO;
        self.figure.grounded = true;
        self.off_ground = 0;
        self.wants_jump = 0;
    }

    /// Moves the player's body in the room to `feet`.
    fn set(&mut self, feet: P3) {
        self.figure.at = feet;
        let centre = p3(feet.x, feet.y + BODY.1 / 2.0, feet.z);
        let placed = self
            .solids
            .set_kinematic_position(self.body, vector(centre));
        debug_assert!(placed.is_ok(), "{placed:?}");
    }

    fn step_out(&mut self, wall: usize, events: &mut Vec<Event>) {
        if !self.figure.grounded {
            events.push(Event::Refused(Refusal::MidAir));
            return;
        }
        match self.out(wall) {
            Ok((feet, on)) => {
                self.prisms = None;
                self.stand(feet);
                self.footing = on;
                self.safe = feet;
                let out = self.walls[wall].normal;
                #[allow(clippy::cast_possible_truncation)]
                let facing = (out.x as f32, out.z as f32);
                self.figure.facing = facing;
                self.mode = Mode::Crossing {
                    wall,
                    into: false,
                    left: CROSSING,
                };
                events.push(Event::SteppedOut);
            }
            Err(why) => events.push(Event::Refused(why)),
        }
    }

    /// Takes hold of what is in focus, or lets go.
    fn grasp(&mut self, events: &mut Vec<Event>) {
        if let Some(i) = self.held {
            if self.things[i].prop().handling == Handling::Carry {
                let Some((at, on)) = self.place_for(i) else {
                    events.push(Event::Refused(Refusal::NoRoom));
                    return;
                };
                self.things[i].at = at;
                if let Some(on) = on.filter(|&on| self.goes(on)) {
                    self.lay(i, on);
                }
                self.cast();
            }
            self.held = None;
            self.riders.clear();
            self.build();
            events.push(Event::LetGo(i));
            return;
        }
        let Some(i) = self.focus() else {
            return;
        };
        let handling = self.things[i].prop().handling;
        if handling == Handling::Start && self.things[i].motion.is_none_or(|m| m.running) {
            events.push(Event::Refused(Refusal::Running));
            return;
        }
        if handling == Handling::Push && self.things[i].on.is_some() {
            self.unload(i, events);
            return;
        }
        self.remember();
        if handling == Handling::Shutter {
            if let Some(Fitting::Window { open, .. }) = &mut self.things[i].fitting {
                *open = !*open;
            }
            events.push(Event::Shutter(i));
            self.cast();
            return;
        }
        if handling == Handling::Start {
            self.things[i].motion.as_mut().map(Motion::start);
            events.push(Event::Started(i));
            return;
        }
        if self.things[i].on.is_some() {
            let pose = scene::pose(&self.things, i, 0.0);
            let thing = &mut self.things[i];
            (thing.at, thing.turn, thing.on) = (pose.at, pose.nearest_eighth(), None);
        }
        self.held = Some(i);
        self.pressed = None;
        self.riders = if handling == Handling::Push {
            self.resting_on(i)
        } else {
            Vec::new()
        };
        if handling != Handling::Crank {
            self.build();
        }
        events.push(Event::TookHold(i));
    }

    /// Whether thing `i` is a carrier, or goes with one.
    fn goes(&self, i: usize) -> bool {
        let root = scene::root(&self.things, i);
        self.things[root].prop().deck.is_some()
    }

    /// From now on thing `i`, which stands in the room, goes with thing `on`.
    fn lay(&mut self, i: usize, on: usize) {
        let base = scene::footing(&self.things, on, 0.0);
        let turned = Pose::new(P3::default(), base.nearest_eighth());
        let thing = &mut self.things[i];
        thing.at = base.local(thing.at);
        thing.turn = (thing.turn + 8 - turned.turn) % 8;
        thing.on = Some(on);
    }

    /// The deck a cast held at `at` would be pushed against: one at rest, with nothing on it.
    fn deck_at(&self, i: usize, at: P3) -> Option<usize> {
        let mut thing = self.things[i].clone();
        thing.at = at;
        let me = scene::placed(std::slice::from_ref(&thing), 0, 0.0).0;
        (0..self.things.len()).find(|&j| {
            let rests = self.things[j].motion.is_some_and(|motion| !motion.running);
            let empty = self.things.iter().all(|other| other.on != Some(j));
            let deck = scene::placed(&self.things, j, 0.0).1;
            let borne = self.things[j].prop().deck.as_ref();
            rests
                && empty
                && borne.is_some_and(|deck| scene::bears(deck, &thing))
                && deck.iter().any(|part| {
                    let rise = part.at.y + part.half.y - at.y;
                    (0.0..HEAVE).contains(&rise) && me.iter().any(|block| part.meets(block, 0.0))
                })
        })
    }

    /// Whether what is held stands before a deck it could be pushed up onto.
    #[must_use]
    pub fn could_load(&self) -> bool {
        let near = |i: usize| {
            [(0.4, 0.0), (-0.4, 0.0), (0.0, 0.4), (0.0, -0.4)]
                .iter()
                .any(|&(x, z)| {
                    let at = self.things[i].at + p3(x, 0.0, z);
                    self.deck_at(i, at).is_some()
                })
        };
        self.held
            .is_some_and(|i| self.things[i].prop().handling == Handling::Push && near(i))
    }

    /// Whether the cast `i`, standing as `things` have it, is clear of all but itself, what it
    /// stands on and what stands on it.
    fn has_room(&self, things: &[Thing], i: usize) -> bool {
        let root = scene::root(things, i);
        let mine = scene::placed(things, i, 0.0).0;
        let size = self.room.size;
        let solids = self.room.solids.iter();
        let mut others: Vec<Placed> = solids
            .map(|solid| Placed::between(solid.from, solid.to))
            .collect();
        for j in (0..things.len()).filter(|&j| j != i && things[j].on != Some(i)) {
            let (own, deck) = scene::placed(things, j, 0.0);
            others.extend(own);
            if j != root {
                others.extend(deck);
            }
        }
        mine.iter().all(|part| {
            let (x, z) = part.extent();
            part.at.x > x
                && part.at.z > z
                && part.at.x < size.x - x
                && part.at.z < size.z - z
                && !part.touches(self.figure.at, BODY.0, BODY.1)
                && others.iter().all(|other| !part.meets(other, -BRUSH))
        })
    }

    /// The cast held goes up onto the deck `on`, if there is room.
    fn load(&mut self, i: usize, on: usize, events: &mut Vec<Event>) {
        let mut things = self.things.clone();
        let base = scene::footing(&things, on, 0.0);
        let from = base.local(things[i].at);
        let top = things[on].prop().deck.as_ref().map_or(0.0, |d| d.top());
        let thing = &mut things[i];
        thing.turn = (thing.turn + 8 - base.nearest_eighth()) % 8;
        (thing.at, thing.on) = (p3(0.0, top, 0.0), Some(on));
        if !self.has_room(&things, i) {
            events.push(Event::Refused(Refusal::NoRoom));
            return;
        }
        // What stands on it goes along.
        let was = Pose::new(self.things[i].at, self.things[i].turn);
        for &rider in self.riders.iter().filter(|&&j| self.things[j].on.is_none()) {
            let thing = &mut things[rider];
            thing.at = was.local(thing.at);
            thing.turn = (thing.turn + 8 - was.turn) % 8;
            thing.on = Some(i);
        }
        things[i].slide = Some(Slide { from, left: SLIDE });
        self.things = things;
        self.release(i, events);
    }

    /// Takes the cast `i` down from what bears it, to the side away from the player if it can.
    fn unload(&mut self, i: usize, events: &mut Vec<Event>) {
        let root = scene::root(&self.things, i);
        if self.things[root]
            .motion
            .is_some_and(|motion| motion.running)
            || self.things[i].slide.is_some()
        {
            events.push(Event::Refused(Refusal::Running));
            return;
        }
        let pose = scene::pose(&self.things, i, 0.0);
        let reach = |boxes: &[Placed]| {
            boxes.iter().fold((0.0_f64, 0.0_f64), |(x, z), part| {
                let (px, pz) = part.extent();
                let off = part.at - pose.at;
                (x.max(off.x.abs() + px), z.max(off.z.abs() + pz))
            })
        };
        let turn = pose.nearest_eighth();
        let mut down = self.things.clone();
        (down[i].at, down[i].turn, down[i].on) = (pose.at, turn, None);
        let mine = reach(&scene::placed(&down, i, 0.0).0);
        let deck = reach(&scene::placed(&self.things, root, 0.0).1);
        let away = pose.at - self.figure.at;
        let mut ways = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];
        ways.sort_by(|a, b| {
            let along = |way: &(f64, f64)| way.0 * away.x + way.1 * away.z;
            along(b).total_cmp(&along(a))
        });
        for (x, z) in ways {
            let far = x.abs() * (mine.0 + deck.0) + z.abs() * (mine.1 + deck.1) + 0.06;
            let from = pose.at + p3(x * far, 0.1, z * far);
            let Some((floor, None)) = self.ground_under(from, 0.1 + HEAVE + 0.3) else {
                continue;
            };
            let at = p3(from.x, floor, from.z);
            let edges = [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)];
            let held = edges.iter().all(|&(x, z)| {
                let corner = at + p3(x * mine.0 * 0.9, 0.2, z * mine.1 * 0.9);
                self.floor_under(corner, 0.3).is_some()
            });
            down[i].at = at;
            if held && self.has_room(&down, i) {
                self.remember();
                down[i].slide = Some(Slide {
                    from: pose.at,
                    left: SLIDE,
                });
                self.things = down;
                self.release(i, events);
                return;
            }
        }
        events.push(Event::Refused(Refusal::NoRoom));
    }

    fn release(&mut self, i: usize, events: &mut Vec<Event>) {
        self.held = None;
        self.pressed = None;
        self.riders.clear();
        self.build();
        self.cast();
        events.push(Event::Shifted(i));
    }

    /// The things that stand on thing `i`.
    fn resting_on(&self, i: usize) -> Vec<usize> {
        let base = &self.things[i];
        let over = |thing: &Thing| {
            base.prop().boxes.iter().any(|block| {
                let local = crate::math::turned(thing.at - base.at, (8 - base.turn % 8) % 8);
                let off = local - block.at;
                off.x.abs() < block.half.x + 0.1
                    && off.z.abs() < block.half.z + 0.1
                    && (off.y - block.half.y).abs() < 0.08
            })
        };
        let others = self.things.iter().enumerate();
        others
            .filter(|(j, thing)| {
                *j != i
                    && (thing.on == Some(i)
                        || thing.on.is_none() && thing.at.y > 0.05 && over(thing))
            })
            .map(|(j, _)| j)
            .collect()
    }

    /// Where the carried thing would be set down: on whatever is before the player.
    fn place_for(&self, i: usize) -> Option<(P3, Option<usize>)> {
        let (x, z) = (
            f64::from(self.figure.facing.0),
            f64::from(self.figure.facing.1),
        );
        let me = self.figure.at;
        for ahead in [0.6, 0.75, 0.5, 0.9] {
            let from = p3(me.x + x * ahead, me.y + 1.45, me.z + z * ahead);
            let Some((top, on)) = self.ground_under(from, 1.8) else {
                continue;
            };
            let mut thing = self.things[i].clone();
            thing.at = p3(from.x, top, from.z);
            if self.is_clear(&thing, false) {
                return Some((thing.at, on));
            }
        }
        None
    }

    fn turn(&mut self, events: &mut Vec<Event>) {
        let Some(i) = self.held else { return };
        let mut thing = self.things[i].clone();
        if !thing.prop().turns || thing.prop().handling != Handling::Push {
            return;
        }
        thing.turn = (thing.turn + 1) % 8;
        if self.is_clear(&thing, false) {
            self.things[i] = thing;
            self.cast();
            events.push(Event::Turned(i));
        } else {
            events.push(Event::Refused(Refusal::NoRoom));
        }
    }

    /// Moves what is held by as much of `by` as there is room for, and says how much that was.
    fn push(&mut self, i: usize, by: Vector) -> Vector {
        let mut gone = Vector::ZERO;
        if self.things[i].swivel {
            return gone;
        }
        for step in [Vector(by.0, 0.0, 0.0), Vector(0.0, 0.0, by.2)] {
            if step == Vector::ZERO {
                continue;
            }
            let mut thing = self.things[i].clone();
            thing.at = thing.at + point(gone + step);
            // It keeps to the floor it stands on.
            let edge = thing.prop().boxes.iter().fold(0.0, |most: f64, block| {
                most.max(block.half.x.min(block.half.z))
            });
            let floor = |x: f64, z: f64| {
                let from = p3(thing.at.x + x, thing.at.y + 0.2, thing.at.z + z);
                self.floor_under(from, 0.3).is_some()
            };
            let held = [(edge, 0.0), (-edge, 0.0), (0.0, edge), (0.0, -edge)];
            if self.is_clear(&thing, true) && held.iter().all(|&(x, z)| floor(x, z)) {
                gone += step;
            }
        }
        gone
    }

    fn walk(&mut self, input: Input, events: &mut Vec<Event>) {
        if let (Some((deck, PRESS..)), Some(i)) =
            (self.pressed.take_if(|p| p.1 >= PRESS), self.held)
        {
            self.load(i, deck, events);
        }
        let handling = self.held.map(|i| (i, self.things[i].prop().handling));
        let (mut x, mut z) = (f32::from(input.x) / 100.0, f32::from(input.z) / 100.0);
        let length = (x * x + z * z).sqrt();
        if length > 1.0 {
            (x, z) = (x / length, z / length);
        }
        if let Some((i, Handling::Crank)) = handling {
            self.crank(i, f64::from(x), f64::from(z));
            (x, z) = (0.0, 0.0);
        }
        let pushing = matches!(handling, Some((_, Handling::Push)));
        let speed = if pushing { PUSH } else { WALK };
        let velocity = &mut self.figure.velocity;
        velocity.0 = approach(velocity.0, x * speed, PULL * TICK);
        velocity.2 = approach(velocity.2, z * speed, PULL * TICK);
        velocity.1 -= GRAVITY * TICK;
        if length > 0.1 && !pushing && (x, z) != (0.0, 0.0) {
            self.figure.facing = (x / length.min(1.0), z / length.min(1.0));
            let (fx, fz) = self.figure.facing;
            let whole = (fx * fx + fz * fz).sqrt().max(1e-3);
            self.figure.facing = (fx / whole, fz / whole);
        }
        self.wants_jump = self.wants_jump.saturating_sub(1);
        self.off_ground = self.off_ground.saturating_add(1);
        if self.figure.grounded {
            self.off_ground = 0;
        }
        let mut rises = false;
        if self.wants_jump > 0 && self.off_ground < GRACE && handling.is_none() {
            #[allow(clippy::cast_possible_truncation)]
            let lift = self.sway.y.max(0.0) as f32 / TICK;
            self.figure.velocity.1 = JUMP + lift;
            self.wants_jump = 0;
            self.off_ground = GRACE;
            rises = true;
            events.push(Event::Jumped);
        }
        let mut desired = self.figure.velocity * TICK;
        if let (true, Some((i, _))) = (pushing, handling) {
            let gone = self.push(i, desired);
            self.press(i, desired, gone);
            desired = Vector(gone.0, desired.1, gone.2);
        }
        // Off the ground it keeps the way of what it jumped from; on it, that has moved it already.
        let was = self.figure.grounded;
        if was {
            self.leap = p3(self.sway.x, 0.0, self.sway.z);
        }
        let carry = if was && !rises {
            P3::default()
        } else {
            self.leap
        };
        if carry != P3::default() {
            desired += vector(carry);
        }
        let step = (was && !rises).then_some(0.28);
        let mut moved = walk(&mut self.solids, self.body, desired, step);
        if carry != P3::default() {
            let gone = moved.translation;
            if (gone.0 - desired.0).abs() + (gone.2 - desired.2).abs() > 1e-4 {
                self.leap = P3::default();
            }
            moved.translation = gone - vector(carry);
        }
        let centre = self
            .solids
            .body(self.body)
            .map_or(Vector::ZERO, |b| b.position);
        let mut feet = point(centre);
        feet.y -= BODY.1 / 2.0;
        self.figure.at = feet;
        self.after(&moved, was, rises, events);
        if was && !rises && !pushing {
            self.step_up(x, z);
        }
        self.footing = if self.figure.grounded {
            moved.support.map_or_else(
                || self.ground_under(feet + p3(0.0, 0.2, 0.0), 0.4)?.1,
                |body| self.owner(body),
            )
        } else {
            None
        };
        if let (true, Some((i, _))) = (pushing, handling) {
            let by = Vector(moved.translation.0, 0.0, moved.translation.2);
            if by != Vector::ZERO {
                self.shift(i, point(by));
            }
        }
        if let Some((i, Handling::Carry)) = handling {
            let (fx, fz) = self.figure.facing;
            let at = p3(
                feet.x + f64::from(fx) * CARRIED.0,
                feet.y + CARRIED.1,
                feet.z + f64::from(fz) * CARRIED.0,
            );
            if self.things[i].at != at {
                self.things[i].at = at;
                self.cast();
            }
        }
        let well = |x: f64, z: f64| {
            let from = p3(feet.x + x, feet.y + 0.3, feet.z + z);
            self.floor_under(from, 0.5).is_some()
        };
        if self.figure.grounded
            && self.ticks.is_multiple_of(8)
            && [(0.4, 0.0), (-0.4, 0.0), (0.0, 0.4), (0.0, -0.4)]
                .iter()
                .all(|&(x, z)| well(x, z))
        {
            self.safe = feet;
        }
        if feet.y < LOST {
            events.push(Event::Fell);
            self.stand_clear(self.safe);
        }
    }

    /// Hops onto a deck that is no higher than a step and stops whoever walks on. The engine's own
    /// step-up leaves a round sole on the step's edge, where it slips off again:
    /// <https://github.com/moritzbrantner/physics-engine/issues/664>.
    fn step_up(&mut self, x: f32, z: f32) {
        const STEP: std::ops::Range<f64> = 0.05..0.28;
        let velocity = self.figure.velocity;
        let long = libm::hypotf(x, z);
        if long < 0.3 || velocity.0 * x + velocity.2 * z > 0.5 * WALK * long * long {
            return;
        }
        let ahead = |far: f64| {
            let to = self.figure.at + p3(f64::from(x / long), 0.0, f64::from(z / long)) * far;
            (0..self.things.len())
                .flat_map(|i| scene::placed(&self.things, i, 0.0).1)
                .filter(|deck| deck.gap(p3(to.x, deck.at.y - 0.1, to.z), 0.2) == Some(0.0))
                .map(|deck| deck.at.y + deck.half.y - self.figure.at.y)
                .find(|rise| STEP.contains(rise))
        };
        if let Some(rise) = ahead(BODY.0 + 0.08) {
            #[allow(clippy::cast_possible_truncation)]
            let lift = libm::sqrt(2.0 * f64::from(GRAVITY) * (rise + 0.05)) as f32;
            self.figure.velocity.1 = lift;
            self.figure.grounded = false;
        }
    }

    /// Counts how long the held cast is pushed against a deck at rest, and then puts it there.
    fn press(&mut self, i: usize, by: Vector, gone: Vector) {
        let kept = |want: f32, got: f32| want.abs() > 0.004 && got.abs() < 0.1 * want.abs();
        let way = p3(
            if kept(by.0, gone.0) {
                by.0.signum().into()
            } else {
                0.0
            },
            0.0,
            if kept(by.2, gone.2) {
                by.2.signum().into()
            } else {
                0.0
            },
        );
        let ahead = self.things[i].at + way * 0.06;
        let deck = (way != P3::default()).then(|| self.deck_at(i, ahead));
        self.pressed = deck.flatten().map(|deck| match self.pressed {
            Some((before, ticks)) if before == deck => (deck, ticks + 1),
            _ => (deck, 0),
        });
    }

    /// Moves the held thing and what rests on it.
    fn shift(&mut self, i: usize, by: P3) {
        self.things[i].at = self.things[i].at + by;
        for &rider in &self.riders {
            // What is laid on it goes with it anyway.
            if self.things[rider].on.is_none() {
                self.things[rider].at = self.things[rider].at + by;
            }
        }
        self.cast();
    }

    /// Turns a rail lamp's crank: the lamp goes the way one pushes, up being away.
    fn crank(&mut self, i: usize, x: f64, z: f64) {
        let Some(Fitting::Rail { from, to, at, .. }) = &mut self.things[i].fitting else {
            return;
        };
        let along = *to - *from;
        let length = along.length().max(0.01);
        let push = (along.x * x + along.y * -z + along.z * z) / length;
        let next = (*at + push * CRANK * f64::from(TICK) * 2.0 / length).clamp(0.0, 1.0);
        if push.abs() > 0.1 && next.to_bits() != at.to_bits() {
            *at = next;
            self.cast();
        }
    }

    /// Takes over what a move did.
    fn after(
        &mut self,
        moved: &CharacterMoveResult,
        was: bool,
        rises: bool,
        events: &mut Vec<Event>,
    ) {
        let velocity = &mut self.figure.velocity;
        let real = moved.translation * (1.0 / TICK);
        // Against a wall the speed is lost, but a step up is no jump.
        if real.0.abs() < velocity.0.abs() {
            velocity.0 = real.0;
        }
        if real.2.abs() < velocity.2.abs() {
            velocity.2 = real.2;
        }
        if velocity.1 > 0.0 && real.1 < velocity.1 * 0.5 {
            velocity.1 = 0.0;
        }
        self.figure.grounded = moved.grounded && !rises && velocity.1 <= 0.0;
        if self.figure.grounded {
            velocity.1 = 0.0;
            if !was {
                events.push(Event::Landed);
            }
        }
    }

    /// The shadow-player's tick.
    fn run(&mut self, wall: usize, input: Input, events: &mut Vec<Event>) {
        let Some((mut prisms, body)) = self.prisms.take() else {
            return;
        };
        let was = self.figure.grounded;
        self.wants_jump = self.wants_jump.saturating_sub(1);
        self.off_ground = if was {
            0
        } else {
            self.off_ground.saturating_add(1)
        };
        let velocity = &mut self.figure.velocity;
        velocity.0 = approach(velocity.0, f32::from(input.x) / 100.0 * RUN, PULL * TICK);
        velocity.1 -= FALL * TICK;
        velocity.2 = 0.0;
        // It has its ground's speed: along the wall until it lands, upwards in the jump.
        #[allow(clippy::cast_possible_truncation)]
        let borne = Vector(self.borne.u as f32, self.borne.v as f32, 0.0) * (1.0 / TICK);
        if was {
            self.drift = borne.0;
        }
        let mut rises = false;
        if self.wants_jump > 0 && self.off_ground < GRACE {
            velocity.1 = LEAP + borne.1.max(0.0);
            self.wants_jump = 0;
            self.off_ground = GRACE;
            rises = true;
            events.push(Event::Jumped);
        }
        let mut desired = self.figure.velocity * TICK;
        let drifts = (!was || rises) && self.drift != 0.0;
        if drifts {
            desired.0 += self.drift * TICK;
        }
        let step = (self.figure.velocity.1 <= 2.0).then_some(MANTLE);
        let mut moved = walk(&mut prisms, body, desired, step);
        if drifts {
            if (desired.0 - moved.translation.0).abs() > 1e-4 {
                self.drift = 0.0;
            }
            moved.translation.0 -= self.drift * TICK;
        }
        let centre = prisms.body(body).map_or(Vector::ZERO, |b| b.position);
        self.at = p2(f64::from(centre.0), f64::from(centre.1) - SHADOW.1 / 2.0);
        self.prisms = Some((prisms, body));
        self.after(&moved, was, rises, events);
        if self.figure.grounded && !was {
            self.drift = 0.0;
        }
        if input.x != 0 {
            let right = self.walls[wall].right;
            let sign = f32::from(input.x.signum());
            #[allow(clippy::cast_possible_truncation)]
            let facing = (right.x as f32 * sign, right.z as f32 * sign);
            self.figure.facing = facing;
        }
        self.show(wall);
        if self.at.v < LOST {
            events.push(Event::Fell);
            self.thrown_out();
        }
    }

    /// A number that is equal for equal states.
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        let mut hasher = Hasher::new();
        let mut real = |value: f64| hasher.word(value.to_bits());
        for p in [self.figure.at, point(self.figure.velocity)] {
            [p.x, p.y, p.z].into_iter().for_each(&mut real);
        }
        real(self.at.u);
        real(self.at.v);
        for thing in &self.things {
            if let Some(on) = thing.on {
                real(1.0 + on as f64);
            }
            if let Some(slide) = thing.slide {
                real(f64::from(slide.left));
            }
            let at = thing.at;
            [at.x, at.y, at.z, f64::from(thing.turn)]
                .into_iter()
                .for_each(&mut real);
            if let Some(motion) = &thing.motion {
                real(f64::from(motion.clock));
                real(f64::from(
                    u8::from(motion.running) + 2 * u8::from(motion.back),
                ));
            }
            match &thing.fitting {
                Some(Fitting::Rail { at, .. }) => real(*at),
                Some(Fitting::Window { open, .. }) => real(f64::from(u8::from(*open))),
                None => {}
            }
        }
        for shadows in &self.shadows {
            for p in shadows.solids().flat_map(|solid| solid.corners()) {
                real(p.u);
                real(p.v);
            }
        }
        let mode = match self.mode {
            Mode::Room => 0,
            Mode::Wall(wall) => 1 + 2 * wall as u64,
            Mode::Crossing { left, .. } => 1_000 + u64::from(left),
        };
        hasher.word(mode);
        hasher.word(u64::from(self.solved));
        hasher.finish()
    }
}
