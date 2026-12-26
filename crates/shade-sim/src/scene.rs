//! What the things of a room cast and shine: the one place that turns an arrangement into
//! shadows, for the game, the solver and the painter.

use crate::body::{Placed, Pose};
use crate::math::P3;
use crate::motion::Path;
use crate::props::{Block, Deck, Prop, prop};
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

    /// What bears things of it, and that one's pose `late` ticks from now.
    #[must_use]
    pub fn deck(&self, late: f64) -> Option<(&'static Deck, Pose)> {
        let (deck, motion) = (self.prop().deck.as_ref()?, self.motion.as_ref()?);
        let at = motion.place(late);
        let pose = match motion.path {
            Path::Wheel { .. } => Pose::turned(at, motion.angle(late)),
            _ => Pose::new(at, 0),
        };
        Some((deck, pose))
    }

    /// Its light `late` ticks from now, if only what moves by itself goes on; it stands at `pose` then.
    fn light_at(&self, pose: &Pose, late: f64) -> Option<Light> {
        let bulb = self.prop().light?;
        let point = |at| Light {
            source: Source::Point(at),
            aperture: None,
        };
        if let Some(motion) = &self.motion {
            return Some(Light {
                source: Source::Point(motion.place(late)),
                aperture: motion.opening(late).map(Into::into),
            });
        }
        match &self.fitting {
            None => Some(point(pose.place(bulb))),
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
}

/// The pose of thing `i`, `late` ticks from now: what it stands on carries it.
#[must_use]
pub fn pose(things: &[Thing], i: usize, late: f64) -> Pose {
    let thing = &things[i];
    match thing.on {
        None => Pose::new(thing.foot(late), thing.turn),
        Some(under) => footing(things, under, late).bear(thing.foot(late), thing.turn),
    }
}

/// The pose of what bears things of thing `i`: its deck, or itself.
#[must_use]
pub fn footing(things: &[Thing], i: usize, late: f64) -> Pose {
    let deck = things[i].deck(late).map(|(_, pose)| pose);
    deck.unwrap_or_else(|| pose(things, i, late))
}

/// The thing that carries thing `i` in the end: itself, if it stands on none.
#[must_use]
pub fn root(things: &[Thing], i: usize) -> usize {
    things[i].on.map_or(i, |under| root(things, under))
}

/// Where one takes hold of thing `i` to move or start it.
#[must_use]
pub fn grip(things: &[Thing], i: usize) -> P3 {
    let thing = &things[i];
    match &thing.fitting {
        Some(Fitting::Rail { crank, .. }) => *crank,
        Some(Fitting::Window { handle, .. }) => *handle,
        // What has no clockwork is pushed off itself.
        None if thing.prop().boxes.is_empty() => footing(things, i, 0.0).at,
        None => pose(things, i, 0.0).at,
    }
}

fn boxes<'a>(blocks: &'a [Block], pose: Pose) -> impl Iterator<Item = Placed> + 'a {
    blocks.iter().map(move |block| Placed {
        at: pose.place(block.at),
        half: block.half,
        spin: pose.spin(),
    })
}

/// The boxes of thing `i` that stay where the thing is, and those of its deck.
#[must_use]
pub fn placed(things: &[Thing], i: usize, late: f64) -> (Vec<Placed>, Vec<Placed>) {
    let own = boxes(&things[i].prop().boxes, pose(things, i, late)).collect();
    let deck = things[i].deck(late);
    let deck = deck.map(|(deck, pose)| boxes(&deck.boxes, pose).collect());
    (own, deck.unwrap_or_default())
}

/// What goes with the carrier `i`: its deck and the boxes of all that stands on it.
#[must_use]
pub fn carried(things: &[Thing], i: usize, late: f64) -> Vec<Placed> {
    let mut all = placed(things, i, late).1;
    for j in (0..things.len()).filter(|&j| j != i && root(things, j) == i) {
        all.extend(placed(things, j, late).0);
    }
    all
}

/// The floor that a carrier and its load pass over, as far as they come lower than somebody's head:
/// boxes along the room, one for each of some moments of its way. None for what bears nothing.
#[must_use]
pub fn sweep(things: &[Thing], i: usize) -> Vec<Placed> {
    const MOMENTS: u32 = 16;
    let mut things = things.to_vec();
    let Some(motion) = things[i].motion.filter(|_| things[i].prop().deck.is_some()) else {
        return Vec::new();
    };
    let mut all = Vec::new();
    for moment in 0..=MOMENTS {
        things[i].motion = Some(motion.held(f64::from(moment) / f64::from(MOMENTS)));
        for mut placed in carried(&things, i, 0.0) {
            if placed.at.y - placed.half.y < 1.6 {
                let (x, z) = placed.extent();
                (placed.half.x, placed.half.z, placed.spin) = (x, z, (1.0, 0.0));
                all.push(placed);
            }
        }
    }
    all
}

/// The lights that burn, with the things they belong to.
#[must_use]
pub fn lights(things: &[Thing]) -> (Vec<usize>, Vec<Light>) {
    lights_at(things, 0.0)
}

/// Whether all the feet of a cast would stand on this deck, the cast in its middle: an arch steps
/// over a cart.
#[must_use]
pub fn bears(deck: &Deck, cast: &Thing) -> bool {
    let pose = Pose::new(P3::default(), cast.turn);
    let feet = cast.prop().boxes.iter();
    let mut feet = feet.filter(|foot| foot.at.y - foot.half.y < 0.05);
    feet.all(|foot| {
        let at = pose.place(foot.at);
        let on = |block: &Block| {
            let (x, z) = (at.x - block.at.x, at.z - block.at.z);
            x.abs() < block.half.x && z.abs() < block.half.z
        };
        deck.boxes.iter().any(on)
    })
}

/// The lights as they will be `late` ticks from now.
#[must_use]
pub fn lights_at(things: &[Thing], late: f64) -> (Vec<usize>, Vec<Light>) {
    let lit = |(i, thing): (usize, &Thing)| {
        // Only a lamp's place matters.
        thing.prop().light?;
        Some((i, thing.light_at(&pose(things, i, late), late)?))
    };
    things.iter().enumerate().filter_map(lit).unzip()
}

/// Whether any thing goes, and not only light.
#[must_use]
pub fn bodies_move(things: &[Thing]) -> bool {
    things.iter().enumerate().any(|(i, thing)| {
        thing.slide.is_some()
            || thing.motion.is_some_and(|motion| motion.running)
                && (thing.prop().deck.is_some() || things.iter().any(|other| other.on == Some(i)))
    })
}

/// Lets everything that moves by itself go on for so many ticks, whatever is in its way.
pub fn advance(things: &mut [Thing], ticks: u32) {
    for thing in things.iter_mut() {
        thing.slide = thing.slide.and_then(|slide| {
            let left = u32::from(slide.left).saturating_sub(ticks);
            #[allow(clippy::cast_possible_truncation)]
            let left = left as u8;
            (left > 0).then_some(crate::room::Slide { left, ..slide })
        });
    }
    for motion in things.iter_mut().filter_map(|thing| thing.motion.as_mut()) {
        motion.advance(ticks);
    }
}

/// The convex pieces that cast: the solids', then the things', each before its deck's.
#[must_use]
pub fn pieces(room: &Room, things: &[Thing]) -> Vec<Vec<P3>> {
    pieces_at(room, things, 0.0)
}

/// The pieces as they will be `late` ticks from now.
#[must_use]
pub fn pieces_at(room: &Room, things: &[Thing], late: f64) -> Vec<Vec<P3>> {
    let solids = room.solids.iter().map(crate::room::Solid::corners);
    let cast = |casts: &[Vec<P3>], pose: Pose| -> Vec<Vec<P3>> {
        let placed = |piece: &Vec<P3>| piece.iter().map(|&p| pose.place(p)).collect();
        casts.iter().map(placed).collect()
    };
    let things = things.iter().enumerate().flat_map(|(i, thing)| {
        let own = cast(&thing.prop().casts, pose(things, i, late));
        let deck = thing.deck(late);
        let deck = deck.map(|(deck, pose)| cast(&deck.casts, pose));
        own.into_iter().chain(deck.unwrap_or_default())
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
