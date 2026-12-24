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

/// How far `p` is from the segment from `a` to `b`.
fn to_segment(p: P2, a: P2, b: P2) -> f64 {
    let (d, off) = (b - a, p - a);
    let length = d.u * d.u + d.v * d.v;
    let t = if length > 0.0 {
        ((off.u * d.u + off.v * d.v) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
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
