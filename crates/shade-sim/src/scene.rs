//! What the things of a room cast and shine: the one place that turns an arrangement into
//! shadows, for the game, the solver and the painter.

use crate::math::{P3, turned};
use crate::props::{Prop, prop};
use crate::room::{Fitting, Room, Thing};
use crate::shadow::{Light, Shadows, Source, Wall};

impl Thing {
    /// What it is.
    ///
    /// # Panics
    ///
    /// If the kit has no thing of this name; the generator uses none such.
    #[must_use]
    pub fn prop(&self) -> &'static Prop {
        prop(&self.kind).expect("a thing of the kit")
    }

    /// A point of the thing in the room.
    #[must_use]
    pub fn place(&self, local: P3) -> P3 {
        self.at + turned(local, self.turn)
    }

    /// Where its light burns, if it is a lamp and lit.
    #[must_use]
    pub fn light(&self) -> Option<Light> {
        let bulb = self.prop().light?;
        let point = |at| Light {
            source: Source::Point(at),
            aperture: None,
        };
        match &self.fitting {
            None => Some(point(self.place(bulb))),
            Some(Fitting::Rail { from, to, at, .. }) => Some(point(from.lerp(*to, *at))),
            Some(Fitting::Window {
                source,
                opening,
                open,
                ..
            }) => open.then(|| Light {
                source: Source::Point(*source),
                aperture: Some(opening.to_vec()),
            }),
        }
    }

    /// Where one stands to move it.
    #[must_use]
    pub fn grip(&self) -> P3 {
        match &self.fitting {
            Some(Fitting::Rail { crank, .. }) => *crank,
            Some(Fitting::Window { handle, .. }) => *handle,
            None => self.at,
        }
    }
}

/// The lights that burn, with the things they belong to.
#[must_use]
pub fn lights(things: &[Thing]) -> (Vec<usize>, Vec<Light>) {
    let lit = |(i, thing): (usize, &Thing)| Some((i, thing.light()?));
    things.iter().enumerate().filter_map(lit).unzip()
}

/// The convex pieces that cast: the solids', then the things'.
#[must_use]
pub fn pieces(room: &Room, things: &[Thing]) -> Vec<Vec<P3>> {
    let solids = room.solids.iter().map(crate::room::Solid::corners);
    let things = things.iter().flat_map(|thing| {
        let casts = thing.prop().casts.iter();
        casts.map(|piece| piece.iter().map(|&p| thing.place(p)).collect())
    });
    solids.chain(things).collect()
}

/// The shadows on each of `walls` with the things so arranged.
#[must_use]
pub fn shadows(room: &Room, walls: &[Wall], things: &[Thing]) -> Vec<Shadows> {
    let (_, lights) = lights(things);
    let pieces = pieces(room, things);
    walls
        .iter()
        .map(|wall| Shadows::new(wall, &lights, &pieces))
        .collect()
}
