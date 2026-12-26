//! Where things are and what room they take: a thing's pose, and upright boxes that may stand at
//! any angle. What moves by itself is tested against these, not against the physics world, so the
//! game, the forge and the planner agree on what is in its way.

use crate::math::{P3, eighth, p3, turned};

/// Where a thing is and how it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub at: P3,
    /// Its own eighths of a turn, and on top of them how far what bears it has turned.
    pub turn: u8,
    yaw: Option<(f64, f64)>,
}

/// `p` turned about the vertical by the angle of this cosine and sine.
fn spun(p: P3, (cos, sin): (f64, f64)) -> P3 {
    p3(p.x * cos + p.z * sin, p.y, p.z * cos - p.x * sin)
}

impl Pose {
    #[must_use]
    pub fn new(at: P3, turn: u8) -> Self {
        Self {
            at,
            turn,
            yaw: None,
        }
    }

    /// Something that has turned by `angle` radians.
    #[must_use]
    pub fn turned(at: P3, angle: f64) -> Self {
        Self {
            at,
            turn: 0,
            yaw: Some((libm::cos(angle), libm::sin(angle))),
        }
    }

    /// A point of the thing in the room.
    #[must_use]
    pub fn place(&self, local: P3) -> P3 {
        let own = turned(local, self.turn);
        self.at + self.yaw.map_or(own, |yaw| spun(own, yaw))
    }

    /// A point of the room as the thing has it.
    #[must_use]
    pub fn local(&self, p: P3) -> P3 {
        let off = p - self.at;
        let off = self.yaw.map_or(off, |(cos, sin)| spun(off, (cos, -sin)));
        turned(off, (8 - self.turn % 8) % 8)
    }

    /// The pose of what stands on it at `at`, turned by `turn` eighths, both as it has them.
    #[must_use]
    pub fn bear(&self, at: P3, turn: u8) -> Self {
        Self {
            at: self.place(at),
            turn: (self.turn + turn) % 8,
            yaw: self.yaw,
        }
    }

    /// The cosine and sine of all it has turned.
    #[must_use]
    pub fn spin(&self) -> (f64, f64) {
        let (cos, sin) = eighth(self.turn);
        self.yaw
            .map_or((cos, sin), |(c, s)| (cos * c - sin * s, sin * c + cos * s))
    }

    /// The nearest eighth of a turn to how it stands.
    #[must_use]
    pub fn nearest_eighth(&self) -> u8 {
        let (cos, sin) = self.spin();
        let like = |step: &u8| {
            let (c, s) = eighth(*step);
            c * cos + s * sin
        };
        (0..8)
            .max_by(|a, b| like(a).total_cmp(&like(b)))
            .unwrap_or(0)
    }
}

/// An upright box somewhere in the room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub at: P3,
    pub half: P3,
    /// The cosine and sine of its turn.
    pub spin: (f64, f64),
}

impl Placed {
    /// A box that lies along the room.
    #[must_use]
    pub fn between(from: P3, to: P3) -> Self {
        Self {
            at: (from + to) * 0.5,
            half: (to - from) * 0.5,
            spin: (1.0, 0.0),
        }
    }

    /// Half its width and depth along the room's own directions.
    #[must_use]
    pub fn extent(&self) -> (f64, f64) {
        let (cos, sin) = (self.spin.0.abs(), self.spin.1.abs());
        (
            self.half.x * cos + self.half.z * sin,
            self.half.z * cos + self.half.x * sin,
        )
    }

    fn overlaps(&self, low: f64, high: f64, gap: f64) -> bool {
        self.at.y - self.half.y < high + gap && self.at.y + self.half.y > low - gap
    }

    /// Whether two boxes come closer to each other than `gap`; less than 0 lets them overlap a little.
    #[must_use]
    pub fn meets(&self, other: &Self, gap: f64) -> bool {
        let (low, high) = (other.at.y - other.half.y, other.at.y + other.half.y);
        if !self.overlaps(low, high, gap) {
            return false;
        }
        let off = other.at - self.at;
        // Two flat boxes are apart if one of their sides' directions parts them.
        [self, other].into_iter().all(|one| {
            let (cos, sin) = one.spin;
            [(cos, -sin), (sin, cos)].into_iter().all(|(x, z)| {
                let reach = |b: &Self| {
                    let (c, s) = b.spin;
                    b.half.x * (x * c - z * s).abs() + b.half.z * (x * s + z * c).abs()
                };
                (off.x * x + off.z * z).abs() < reach(self) + reach(other) + gap
            })
        })
    }

    /// Whether an upright round body with its foot at `feet` touches it.
    #[must_use]
    pub fn touches(&self, feet: P3, radius: f64, height: f64) -> bool {
        self.gap(feet, height).is_some_and(|gap| gap < radius)
    }

    /// How far, level, the axis of such a body is from it; none if it is above or below.
    #[must_use]
    pub fn gap(&self, feet: P3, height: f64) -> Option<f64> {
        const FOOT: f64 = 0.03;
        if !self.overlaps(feet.y + FOOT, feet.y + height, 0.0) {
            return None;
        }
        let (cos, sin) = self.spin;
        let off = spun(feet - self.at, (cos, -sin));
        let x = (off.x.abs() - self.half.x).max(0.0);
        let z = (off.z.abs() - self.half.z).max(0.0);
        Some(libm::hypot(x, z))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pose_leads_there_and_back() {
        let table = Pose::turned(p3(2.0, 0.0, 3.0), 0.7);
        let cast = table.bear(p3(0.1, 0.24, -0.2), 3);
        let p = p3(0.4, 0.5, 0.3);
        assert!((cast.local(cast.place(p)) - p).length() < 1e-12);
        assert!((cast.at - table.place(p3(0.1, 0.24, -0.2))).length() < 1e-12);
        // An eighth is an angle like any other.
        let (a, b) = (
            Pose::new(P3::default(), 3).place(p),
            Pose::turned(P3::default(), 3.0 * std::f64::consts::FRAC_PI_4).place(p),
        );
        assert!((a - b).length() < 1e-12);
        assert_eq!(Pose::turned(P3::default(), 2.3).nearest_eighth(), 3);
    }

    #[test]
    fn turned_boxes_meet_where_their_corners_do() {
        let flat = Placed::between(p3(0.0, 0.0, 0.0), p3(1.0, 1.0, 1.0));
        let spin = std::f64::consts::FRAC_1_SQRT_2;
        // Its corner points at the flat one: 0.707 from its middle.
        let turned = |x: f64| Placed {
            at: p3(x, 0.5, 0.5),
            half: p3(0.5, 0.5, 0.5),
            spin: (spin, spin),
        };
        assert!(flat.meets(&turned(1.70), 0.0));
        assert!(!flat.meets(&turned(1.72), 0.0));
        assert!(flat.meets(&turned(1.72), 0.05));
        assert!(!flat.touches(p3(1.3, 0.0, 0.5), 0.26, 1.5));
        assert!(flat.touches(p3(1.2, 0.0, 0.5), 0.26, 1.5));
        assert!(!flat.touches(p3(0.5, 1.0, 0.5), 0.26, 1.5));
    }
}
