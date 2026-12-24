//! Convex polygons on a wall, counter-clockwise: hulls, intersections and areas.

use crate::math::{P2, p2};

/// Pieces thinner or smaller than this are no ground and no shadow (metres, square metres).
const SLIVER: f64 = 0.004;

/// A convex polygon, counter-clockwise.
#[derive(Clone, Debug, PartialEq)]
pub struct Convex(Vec<P2>);

impl Convex {
    /// The hull of `points`; `None` if it is thinner than a sliver.
    #[must_use]
    pub fn hull(mut points: Vec<P2>) -> Option<Self> {
        points.sort_by(|a, b| a.u.total_cmp(&b.u).then(a.v.total_cmp(&b.v)));
        points.dedup_by(|a, b| (a.u - b.u).abs() < 1e-9 && (a.v - b.v).abs() < 1e-9);
        if points.len() < 3 {
            return None;
        }
        let half = |points: &mut dyn Iterator<Item = P2>| {
            let mut chain: Vec<P2> = Vec::new();
            for p in points {
                while let [.., a, b] = chain[..]
                    && a.turn(b, p) <= 1e-12
                {
                    chain.pop();
                }
                chain.push(p);
            }
            chain.pop();
            chain
        };
        let mut hull = half(&mut points.iter().copied());
        hull.extend(half(&mut points.iter().rev().copied()));
        Self::kept(hull)
    }

    #[must_use]
    pub fn rect(from: P2, to: P2) -> Self {
        Self(vec![from, p2(to.u, from.v), to, p2(from.u, to.v)])
    }

    /// Drops what is too thin to matter.
    fn kept(corners: Vec<P2>) -> Option<Self> {
        let mut clean: Vec<P2> = Vec::with_capacity(corners.len());
        for p in corners {
            let near = |q: &P2| (q.u - p.u).abs() < 1e-6 && (q.v - p.v).abs() < 1e-6;
            if !clean.last().is_some_and(near) && !clean.first().is_some_and(near) {
                clean.push(p);
            }
        }
        let this = Self(clean);
        (this.0.len() >= 3 && this.width() > SLIVER).then_some(this)
    }

    #[must_use]
    pub fn corners(&self) -> &[P2] {
        &self.0
    }

    /// Its edges, each from a corner to the next.
    pub fn edges(&self) -> impl Iterator<Item = (P2, P2)> + '_ {
        let next = self.0.iter().cycle().skip(1);
        self.0.iter().copied().zip(next.copied())
    }

    #[must_use]
    pub fn area(&self) -> f64 {
        let origin = self.0[0];
        self.edges().map(|(a, b)| origin.turn(a, b)).sum::<f64>() / 2.0
    }

    /// The least distance between two parallel lines that hold it.
    fn width(&self) -> f64 {
        self.edges()
            .map(|(a, b)| {
                let d = b - a;
                let length = (d.u * d.u + d.v * d.v).sqrt();
                let far = self.0.iter().map(|&p| a.turn(b, p)).fold(0.0, f64::max);
                far / length.max(1e-12)
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// The part to the left of the line from `a` to `b`.
    #[must_use]
    pub fn left_of(&self, a: P2, b: P2) -> Option<Self> {
        let mut corners = Vec::with_capacity(self.0.len() + 1);
        for (p, q) in self.edges() {
            let (sp, sq) = (a.turn(b, p), a.turn(b, q));
            if sp >= 0.0 {
                corners.push(p);
            }
            if (sp > 0.0 && sq < 0.0) || (sp < 0.0 && sq > 0.0) {
                let t = sp / (sp - sq);
                corners.push(p2(p.u + (q.u - p.u) * t, p.v + (q.v - p.v) * t));
            }
        }
        Self::kept(corners)
    }

    /// What it shares with `other`.
    #[must_use]
    pub fn and(&self, other: &Self) -> Option<Self> {
        other
            .edges()
            .try_fold(self.clone(), |rest, (a, b)| rest.left_of(a, b))
    }

    /// `self` without `other`, as convex pieces that do not overlap.
    #[must_use]
    pub fn without(&self, other: &Self) -> Vec<Self> {
        let mut pieces = Vec::new();
        let mut rest = self.clone();
        for (a, b) in other.edges() {
            pieces.extend(rest.left_of(b, a));
            match rest.left_of(a, b) {
                Some(inside) => rest = inside,
                None => break,
            }
        }
        pieces
    }

    #[must_use]
    pub fn contains(&self, p: P2) -> bool {
        self.edges().all(|(a, b)| a.turn(b, p) >= 0.0)
    }

    /// How far the segment from `a` to `b` is from it: 0 where they meet.
    #[must_use]
    pub fn distance(&self, a: P2, b: P2) -> f64 {
        if self.contains(a) || self.contains(b) {
            return 0.0;
        }
        self.edges()
            .map(|(p, q)| {
                let crosses =
                    |a: P2, b: P2, p: P2, q: P2| (a.turn(b, p) > 0.0) != (a.turn(b, q) > 0.0);
                if crosses(a, b, p, q) && crosses(p, q, a, b) {
                    return 0.0;
                }
                let ends = to_segment(a, p, q).min(to_segment(b, p, q));
                ends.min(to_segment(p, a, b)).min(to_segment(q, a, b))
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// How to move the segment from `a` to `b`, widened by `radius`, out of it the shortest way;
    /// none if they do not overlap.
    #[must_use]
    pub fn eject(&self, a: P2, b: P2, radius: f64) -> Option<P2> {
        // The least overlap among the directions that could part them: across each edge, across
        // the segment, and between the nearest points of edges and ends (the round corners).
        let mut least: Option<(f64, P2)> = None;
        let mut parts = |n: P2| {
            let along = |p: P2| p.u * n.u + p.v * n.v;
            let most = self.0.iter().map(|&p| along(p)).fold(f64::MIN, f64::max);
            let depth = most + radius - along(a).min(along(b));
            if depth <= 0.0 {
                return false;
            }
            if least.is_none_or(|(best, _)| depth < best - 1e-9) {
                least = Some((depth, n));
            }
            true
        };
        for (p, q) in self.edges() {
            let d = q - p;
            let length = (d.u * d.u + d.v * d.v).sqrt().max(1e-12);
            if !parts(p2(d.v / length, -d.u / length)) {
                return None;
            }
        }
        for n in [p2(1.0, 0.0), p2(-1.0, 0.0)] {
            if !parts(n) {
                return None;
            }
        }
        for &p in &self.0 {
            // The figure's segment is upright.
            let on = p2(a.u, p.v.clamp(a.v.min(b.v), a.v.max(b.v)));
            let d = on - p;
            let length = (d.u * d.u + d.v * d.v).sqrt();
            if length > 1e-9 && !parts(p2(d.u / length, d.v / length)) {
                return None;
            }
        }
        least.map(|(depth, n)| p2(n.u * depth, n.v * depth))
    }

    /// The point of its outline nearest to `p`, and how far that is.
    #[must_use]
    pub fn nearest(&self, p: P2) -> (P2, f64) {
        let on = self.edges().map(|(a, b)| {
            let q = on_segment(p, a, b);
            let d = p - q;
            (q, (d.u * d.u + d.v * d.v).sqrt())
        });
        on.min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((p, 0.0))
    }

    /// The least and the greatest corner coordinates.
    #[must_use]
    pub fn bounds(&self) -> (P2, P2) {
        self.0.iter().fold(
            (p2(f64::MAX, f64::MAX), p2(f64::MIN, f64::MIN)),
            |(low, high), p| {
                (
                    p2(low.u.min(p.u), low.v.min(p.v)),
                    p2(high.u.max(p.u), high.v.max(p.v)),
                )
            },
        )
    }
}

/// The point of the segment from `a` to `b` nearest to `p`.
pub(crate) fn on_segment(p: P2, a: P2, b: P2) -> P2 {
    let t = share_of(p, a, b);
    p2(a.u + (b.u - a.u) * t, a.v + (b.v - a.v) * t)
}

/// How far along the segment from `a` to `b` that point is, 0 to 1.
pub(crate) fn share_of(p: P2, a: P2, b: P2) -> f64 {
    let (d, off) = (b - a, p - a);
    let length = d.u * d.u + d.v * d.v;
    if length > 0.0 {
        ((off.u * d.u + off.v * d.v) / length).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// How far `p` is from the segment from `a` to `b`.
fn to_segment(p: P2, a: P2, b: P2) -> f64 {
    let (d, off) = (b - a, p - a);
    let t = share_of(p, a, b);
    let (u, v) = (off.u - d.u * t, off.v - d.v * t);
    (u * u + v * v).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(u: f64, v: f64, side: f64) -> Convex {
        Convex::rect(p2(u, v), p2(u + side, v + side))
    }

    #[test]
    fn a_hull_drops_what_lies_inside() {
        let points = vec![
            p2(0.0, 0.0),
            p2(1.0, 1.0),
            p2(2.0, 0.0),
            p2(2.0, 2.0),
            p2(0.0, 2.0),
            p2(1.0, 0.0),
        ];
        let hull = Convex::hull(points).unwrap();
        assert_eq!(hull.corners().len(), 4);
        assert!((hull.area() - 4.0).abs() < 1e-12);
        assert!(Convex::hull(vec![p2(0.0, 0.0), p2(1.0, 1.0), p2(2.0, 2.0)]).is_none());
    }

    #[test]
    fn a_figure_is_moved_out_the_shortest_way() {
        let block = square(0.0, 0.0, 2.0);
        // From above, from the side, and not at all.
        let up = block.eject(p2(1.0, 2.1), p2(1.0, 3.0), 0.2).unwrap();
        assert!(up.u.abs() < 1e-9 && (up.v - 0.1).abs() < 1e-9, "{up:?}");
        let left = block.eject(p2(-0.05, 0.3), p2(-0.05, 1.3), 0.2).unwrap();
        assert!((left.u + 0.15).abs() < 1e-9 && left.v.abs() < 1e-9);
        assert!(block.eject(p2(-0.3, 0.3), p2(-0.3, 1.3), 0.2).is_none());
        // Past the corner the round end is free though both edges' bands overlap it.
        assert!(block.eject(p2(-0.15, 2.15), p2(-0.15, 3.0), 0.2).is_none());
        assert_eq!(block.nearest(p2(1.0, 2.5)), (p2(1.0, 2.0), 0.5));
    }

    #[test]
    fn intersection_and_difference_make_up_the_whole() {
        let (a, b) = (square(0.0, 0.0, 2.0), square(1.0, 1.0, 2.0));
        assert!((a.and(&b).unwrap().area() - 1.0).abs() < 1e-12);
        let rest: f64 = a.without(&b).iter().map(Convex::area).sum();
        assert!((rest - 3.0).abs() < 1e-12);
        assert!(a.and(&square(5.0, 5.0, 1.0)).is_none());
        let whole: f64 = a
            .without(&square(5.0, 5.0, 1.0))
            .iter()
            .map(Convex::area)
            .sum();
        assert!((whole - 4.0).abs() < 1e-12);
        assert!((a.distance(p2(3.0, 1.0), p2(3.0, 5.0)) - 1.0).abs() < 1e-12);
        assert!(a.distance(p2(1.0, -1.0), p2(1.0, 5.0)) == 0.0);
    }
}
