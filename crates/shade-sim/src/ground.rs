//! Standing on a shadow that moves: which shadow bears the figure, where that carries it, and
//! what becomes of a figure that a shadow moves into.

use crate::convex::Convex;
use crate::game::{SHADOW, fits};
use crate::math::{P2, P3, p2};
use crate::shadow::{Light, Shadows, Spot, Wall};

/// How far below the figure's sole the ground is at most, when it stands.
pub const SOLE: f64 = 0.06;
/// The farthest a shadow may shove the figure in a tick beyond what it stands on carries it; what
/// would have to go farther is squeezed.
const SHOVE: f64 = 0.35;
/// How far off a squeezed figure is put, at most.
const NEAR: f64 = 0.5;

/// The middles of the figure's lower and upper end with its feet at `feet`.
fn spine(feet: P2) -> (P2, P2) {
    let (radius, height) = SHADOW;
    (
        p2(feet.u, feet.v + radius),
        p2(feet.u, feet.v + height - radius),
    )
}

/// The spot that bears a figure with its feet at `feet`; none where it stands on the wall's own
/// edge or on what no light reaches, neither of which goes anywhere. The ground may be `sink` below
/// its sole.
#[must_use]
pub fn under(
    wall: &Wall,
    shadows: &Shadows,
    lights: &[Light],
    pieces: &[Vec<P3>],
    feet: P2,
    sink: f64,
) -> Option<Spot> {
    let (low, _) = spine(feet);
    let mut best = (SHADOW.0 + sink, None);
    if low.v - wall.from.v <= SHADOW.0 + 0.2 * sink {
        return None;
    }
    for cast in &shadows.casts {
        for (piece, shadow) in &cast.shadows {
            let (on, off) = shadow.nearest(low);
            // Beneath it, not beside it; and of two alike the first, on every platform.
            if on.v < low.v - 0.5 * SHADOW.0 && off < best.0 - 1e-6 {
                best = (off, Some((cast.light, *piece, on)));
            }
        }
    }
    for dark in &shadows.dark {
        let (on, off) = dark.nearest(low);
        if on.v < low.v - 0.5 * SHADOW.0 && off < best.0 - 1e-6 {
            best = (off, None);
        }
    }
    let (light, piece, on) = best.1?;
    let lamp = lights.get(light)?;
    Spot::on(wall, (light, lamp), (piece, pieces.get(piece)?), on)
}

/// Where a figure is that shadows have moved into: shoved ahead of them as far as it takes, or none
/// if that would be too far or nowhere: it is squeezed.
#[must_use]
pub fn make_room(wall: &Wall, shadows: &Shadows, feet: P2) -> Option<P2> {
    /// Overlaps smaller than this are left to the figure's own step.
    const SLACK: f64 = 0.002;
    let (radius, height) = SHADOW;
    let near: Vec<&Convex> = shadows
        .solids()
        .filter(|solid| {
            let (low, high) = solid.bounds();
            low.u < feet.u + radius + SHOVE
                && high.u > feet.u - radius - SHOVE
                && low.v < feet.v + height + SHOVE
                && high.v > feet.v - SHOVE
        })
        .collect();
    let mut at = feet;
    for _ in 0..12 {
        at.u =
            at.u.clamp(wall.from.u + radius + SLACK, wall.to.u - radius - SLACK);
        at.v = at.v.clamp(wall.from.v, wall.to.v - height - SLACK);
        let (low, high) = spine(at);
        // The deepest first: getting out of it often clears the others.
        let deepest = near
            .iter()
            .filter_map(|solid| solid.eject(low, high, radius))
            .map(|by| (by.u * by.u + by.v * by.v, by))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match deepest {
            Some((depth, by)) if depth > SLACK * SLACK => {
                let length = depth.sqrt();
                at = at + p2(by.u, by.v) + p2(by.u / length * SLACK, by.v / length * SLACK);
            }
            _ => {
                let off = at - feet;
                return (off.u * off.u + off.v * off.v <= SHOVE * SHOVE).then_some(at);
            }
        }
    }
    None
}

/// The free place nearest to a squeezed figure, if there is one close by.
#[must_use]
pub fn nearest_free(wall: &Wall, shadows: &Shadows, feet: P2) -> Option<P2> {
    const STEP: f64 = 0.05;
    /// Eight ways out, up and to the sides first.
    const D: f64 = std::f64::consts::FRAC_1_SQRT_2;
    const WAYS: [(f64, f64); 8] = [
        (0.0, 1.0),
        (1.0, 0.0),
        (-1.0, 0.0),
        (D, D),
        (-D, D),
        (0.0, -1.0),
        (D, -D),
        (-D, -D),
    ];
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let rings = (NEAR / STEP).round() as u32;
    (0..=rings).find_map(|ring| {
        let far = f64::from(ring) * STEP;
        let spots = WAYS.map(|(u, v)| p2(feet.u + u * far, feet.v + v * far));
        let free = |at: &P2| fits(wall, shadows, *at, 0.005);
        spots.into_iter().find(free)
    })
}
