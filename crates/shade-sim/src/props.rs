//! The things of the rooms, by their names in the kit: how one may move them, the boxes they
//! collide with and the convex pieces that cast their shadows. `props.json` has the form of the
//! kit's descriptor, so what is drawn, what collides and what casts have one source.

use crate::math::P3;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// How a thing is moved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Handling {
    /// Not at all.
    #[default]
    Fixed,
    /// Along the floor, held.
    Push,
    /// Picked up and set down.
    Carry,
    /// A lamp that runs along its rail while one turns its crank.
    Crank,
    /// A shutter that opens and closes.
    Shutter,
    /// A lamp that goes its way by itself once its clockwork is started.
    Start,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Block {
    pub at: P3,
    pub half: P3,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Prop {
    pub handling: Handling,
    /// What it collides with, about its foot.
    #[serde(default)]
    pub boxes: Vec<Block>,
    /// Convex pieces, by their corners, that cast its shadow.
    #[serde(default)]
    pub casts: Vec<Vec<P3>>,
    /// Where its light burns, if it is a lamp.
    #[serde(default)]
    pub light: Option<P3>,
    /// Whether turning it changes anything.
    #[serde(default)]
    pub turns: bool,
}

static PROPS: LazyLock<BTreeMap<String, Prop>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("props.json")).expect("props.json is what the kit writes")
});

/// The thing of this name.
#[must_use]
pub fn prop(name: &str) -> Option<&'static Prop> {
    PROPS.get(name)
}

/// Every thing's name.
pub fn names() -> impl Iterator<Item = &'static str> {
    PROPS.keys().map(String::as_str)
}
