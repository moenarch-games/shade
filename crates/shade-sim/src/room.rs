//! Rooms as data, written by the generator or by hand (they read and write JSON).
//!
//! x runs to the right, y up, z from the back wall (0) towards the camera. The back wall and one
//! or both side walls may be plaster: only plaster takes the player in.

use crate::math::{P3, p2, p3};
use crate::motion::Motion;
use crate::shadow::Wall;
use serde::{Deserialize, Serialize};

/// Which wall of the room.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Back,
    Left,
    Right,
}

/// A fixed box: floors, ledges.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Solid {
    /// What the client draws it as: `floor`, `ledge`, `terrace`.
    pub look: String,
    pub from: P3,
    pub to: P3,
}

/// What a lamp has besides its place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fitting {
    /// Its light runs from `from` (at 0) to `to` (at 1), by the crank at `crank`.
    Rail {
        from: P3,
        to: P3,
        crank: P3,
        at: f64,
    },
    /// A window: light from `source` through the `opening`, if `open`; `handle` works the shutter.
    Window {
        source: P3,
        opening: [P3; 4],
        handle: P3,
        open: bool,
    },
}

/// A thing in the room.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thing {
    /// Its name in [`crate::props`].
    pub kind: String,
    /// Its foot.
    pub at: P3,
    /// Eighths of a turn.
    #[serde(default)]
    pub turn: u8,
    /// Bolted to the floor: it cannot be moved, whatever it is.
    #[serde(default)]
    pub fixed: bool,
    /// On a turntable: it can be turned there but not taken away.
    #[serde(default)]
    pub swivel: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fitting: Option<Fitting>,
    /// What moves of it by itself, or once it is started: a lamp's light, or the deck of what
    /// carries things. `at` is the clockwork's place then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<Motion>,
    /// The thing it stands on and goes with, by its number: `at` and `turn` are as that one has them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<usize>,
    /// On its way up onto a deck or down from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slide: Option<Slide>,
}

/// A thing's short way from where it was to where it is put.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slide {
    /// Where it comes from, in the same terms as its new place.
    pub from: P3,
    /// Ticks still to go.
    pub left: u8,
}

/// How many ticks a [`Slide`] takes.
pub const SLIDE: u8 = 36;

impl Thing {
    /// A thing that stands on a floor.
    #[must_use]
    pub fn new(kind: &str, at: P3) -> Self {
        Self {
            kind: kind.to_owned(),
            at,
            turn: 0,
            fixed: false,
            swivel: false,
            fitting: None,
            motion: None,
            on: None,
            slide: None,
        }
    }

    /// Where it is in its own terms, `late` ticks from now.
    #[must_use]
    pub fn foot(&self, late: f64) -> P3 {
        let Some(slide) = self.slide else {
            return self.at;
        };
        let gone = (1.0 - (f64::from(slide.left) - late) / f64::from(SLIDE)).clamp(0.0, 1.0);
        let (first, last) = if self.at.y > slide.from.y {
            // Up first and then across, or across and then down.
            ((gone * 2.5).min(1.0), ((gone - 0.3) / 0.7).max(0.0))
        } else {
            (((gone - 0.6) * 2.5).max(0.0), (gone / 0.7).min(1.0))
        };
        let eased = |x: f64| x * x * (3.0 - 2.0 * x);
        let mut at = slide.from.lerp(self.at, eased(last));
        at.y = slide.from.y + (self.at.y - slide.from.y) * eased(first);
        at
    }
}

/// What a room asks the player to understand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Idea {
    /// Step in, walk on a shadow, step out.
    Cross,
    /// A thing moved aside, nearer the light or farther from it.
    Thing,
    /// A lamp moved closer or aside.
    Lamp,
    /// A lamp raised or lowered.
    Height,
    /// A thing turned: another outline.
    Turn,
    /// Two things, two platforms.
    Two,
    /// Two lights, two shadows of one thing.
    Lights,
    /// Out on a ledge on the way, and in again.
    Twice,
    /// Carried along by a shadow that moves aside.
    Ride,
    /// Lifted by a shadow that grows.
    Rise,
    /// Shadows that come and go in a rhythm.
    Rhythm,
    /// A motion the player starts.
    Start,
    /// A cast that is carried past a light.
    Travel,
    /// A cast that turns, and its shadow with it.
    Whirl,
    /// A cast that rises and sinks, or swings.
    Hoist,
    /// Out of the wall onto something that has moved there.
    Board,
    /// A cast the player puts on what carries it.
    Load,
    /// Two motions at once.
    Both,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Room {
    /// Width, height and depth.
    pub size: P3,
    pub plaster: Vec<Side>,
    /// How far down the walls go: below 0 in a room with a gap.
    pub bottom: f64,
    pub solids: Vec<Solid>,
    pub things: Vec<Thing>,
    /// Where the player stands at first.
    pub start: P3,
    /// The doorway: the player's feet have to come between these corners.
    pub goal: (P3, P3),
    /// Which side the doorway is in.
    pub door: Side,
    pub ideas: Vec<Idea>,
}

impl Room {
    /// # Errors
    ///
    /// If the text is no room.
    pub fn from_json(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|error| error.to_string())
    }

    /// # Panics
    ///
    /// Never: a room is plain data.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a room is plain data")
    }

    /// The plaster of a side, whether or not it has any.
    #[must_use]
    pub fn wall(&self, side: Side) -> Wall {
        let P3 { x, y, z } = self.size;
        let (origin, right, normal, length) = match side {
            Side::Back => (p3(0.0, 0.0, 0.0), p3(1.0, 0.0, 0.0), p3(0.0, 0.0, 1.0), x),
            Side::Left => (p3(0.0, 0.0, z), p3(0.0, 0.0, -1.0), p3(1.0, 0.0, 0.0), z),
            Side::Right => (p3(x, 0.0, 0.0), p3(0.0, 0.0, 1.0), p3(-1.0, 0.0, 0.0), z),
        };
        Wall {
            origin,
            right,
            normal,
            from: p2(0.0, self.bottom),
            to: p2(length, y),
        }
    }

    /// The walls that take the player in.
    #[must_use]
    pub fn walls(&self) -> Vec<Wall> {
        self.plaster.iter().map(|&side| self.wall(side)).collect()
    }

    #[must_use]
    pub fn is_goal(&self, feet: P3) -> bool {
        let (a, b) = self.goal;
        let within = |p: f64, a: f64, b: f64| p >= a && p <= b;
        within(feet.x, a.x, b.x) && within(feet.y, a.y, b.y) && within(feet.z, a.z, b.z)
    }
}

impl Solid {
    #[must_use]
    pub fn corners(&self) -> Vec<P3> {
        let (a, b) = (self.from, self.to);
        let mut corners = Vec::with_capacity(8);
        for x in [a.x, b.x] {
            for y in [a.y, b.y] {
                corners.extend([a.z, b.z].map(|z| p3(x, y, z)));
            }
        }
        corners
    }

    /// Whether `at` is over (or under) it, with `room` to spare.
    #[must_use]
    pub fn covers(&self, at: P3, room: f64) -> bool {
        at.x > self.from.x - room
            && at.x < self.to.x + room
            && at.z > self.from.z - room
            && at.z < self.to.z + room
    }
}
