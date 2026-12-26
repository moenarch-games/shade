//! Shade's deterministic simulation. A [`Room`] is data: solids, things, lamps, a start and a goal.
//! [`Game`] plays it from [`Input`]s at a fixed rate: the player in the room, the [`shadow`]s the
//! room casts on its plaster walls, and the player as a shadow among them. [`forge`] makes rooms
//! from seeds and [`plan`] solves them by the game's own rules. It draws nothing, reads no clock
//! and takes no input but [`Input`]s.

pub mod body;
pub mod bot;
pub mod convex;
pub mod forge;
pub mod game;
pub mod ground;
mod hash;
pub mod math;
pub mod motion;
pub mod plan;
pub mod props;
pub mod reel;
pub mod room;
pub mod scene;
pub mod shadow;

pub use bot::{Act, Bot};
pub use forge::{Forge, Forged, Level};
pub use game::{Event, Game, Input, Mode, Refusal};
pub use room::{Idea, Room};

/// A tick's length in seconds.
pub const TICK: f32 = 1.0 / 60.0;
