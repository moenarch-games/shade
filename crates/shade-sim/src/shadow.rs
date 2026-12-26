//! The shadows on a wall, as exact geometry. This is the 2D world: what collides with the
//! shadow-player, and what the client paints on the wall.
//!
//! A light casts a convex piece of a thing as a convex polygon: the piece's corners, each carried
//! along its ray onto the wall, and their hull. Everything between the light and the wall casts,
//! things standing behind others too, so occlusion is the union of these polygons. A light with an
//! aperture (a window) reaches only the aperture's own projection.
//!
//! A point of the wall is **solid** where a light that would reach it is blocked, or where no light
//! would reach it at all; it is **open** where every light that would reach it does.

use crate::convex::{Convex, share_of};
use crate::math::{P2, P3, p2};

/// What lies closer to the light's own distance than this casts nothing: its projection would run
/// to infinity (metres).
const AT_THE_LIGHT: f64 = 0.03;

/// A plain wall that takes shadows. `u` runs right as one faces it and `v` up; the room is on the
/// side of `normal`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wall {
    pub origin: P3,
    pub right: P3,
    pub normal: P3,
    /// The painted and walkable part, in wall coordinates.
    pub from: P2,
    pub to: P2,
}

impl Wall {
    /// Where on the wall `p` stands (its foot), and how far in front.
    #[must_use]
    pub fn foot(&self, p: P3) -> (P2, f64) {
        let off = p - self.origin;
        (p2(off.dot(self.right), off.y), off.dot(self.normal))
    }

    /// The point `distance` in front of `at`.
    #[must_use]
    pub fn point(&self, at: P2, distance: f64) -> P3 {
        let mut p = self.origin + self.right * at.u + self.normal * distance;
        p.y += at.v;
        p
    }

    #[must_use]
    pub fn whole(&self) -> Convex {
        Convex::rect(self.from, self.to)
    }
}

/// Where light comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    /// A flame or a bulb.
    Point(P3),
    /// The sun or the moon: the direction its light travels.
    Far(P3),
}

/// A light as the walls see it.
#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    pub source: Source,
    /// A flat convex opening the light has to pass; none for a bare lamp.
    pub aperture: Option<Vec<P3>>,
}

impl Light {
    /// The part of the corners' hull that casts onto `wall`: in front of the wall, and nearer to
    /// it than the light. Cut edges add their crossing points, for every pair of corners on
    /// either side; the superfluous ones lie inside the hull.
    fn casting(&self, wall: &Wall, corners: &[P3]) -> Vec<P3> {
        let cut = |corners: &[P3], keep: &dyn Fn(P3) -> f64| {
            let mut kept: Vec<P3> = Vec::with_capacity(corners.len());
            for (i, &a) in corners.iter().enumerate() {
                let sa = keep(a);
                if sa >= 0.0 {
                    kept.push(a);
                }
                for &b in &corners[i + 1..] {
                    let sb = keep(b);
                    if (sa > 0.0 && sb < 0.0) || (sa < 0.0 && sb > 0.0) {
                        kept.push(a.lerp(b, sa / (sa - sb)));
                    }
                }
            }
            kept
        };
        let distance = |p: P3| wall.foot(p).1;
        let front = cut(corners, &distance);
        match self.source {
            Source::Point(at) => {
                let far = distance(at) - AT_THE_LIGHT;
                cut(&front, &|p| far - distance(p))
            }
            Source::Far(_) => front,
        }
    }

    /// Where the light through `p` meets the wall's plane; `p` lies between the two.
    #[must_use]
    pub fn carry(&self, wall: &Wall, p: P3) -> Option<P2> {
        let (foot, d) = wall.foot(p);
        match self.source {
            Source::Point(at) => {
                let (from, height) = wall.foot(at);
                let k = height / (height - d);
                (height > d).then(|| {
                    p2(
                        from.u + (foot.u - from.u) * k,
                        from.v + (foot.v - from.v) * k,
                    )
                })
            }
            Source::Far(way) => {
                let toward = -way.dot(wall.normal);
                (toward > 1e-9).then(|| {
                    let t = d / toward;
                    p2(foot.u + way.dot(wall.right) * t, foot.v + way.y * t)
                })
            }
        }
    }

    /// Where it throws `p`, which has to lie before the wall and clearly nearer to it than the light.
    fn thrown(&self, wall: &Wall, p: P3) -> Option<P2> {
        let ahead = wall.foot(p).1 >= -1e-9 && self.gap(wall, p) >= AT_THE_LIGHT;
        ahead.then(|| self.carry(wall, p)).flatten()
    }

    /// How much farther from the wall than `p` the light is; 1 for one infinitely far.
    fn gap(&self, wall: &Wall, p: P3) -> f64 {
        match self.source {
            Source::Point(at) => wall.foot(at).1 - wall.foot(p).1,
            Source::Far(_) => 1.0,
        }
    }

    /// Whether any of its light can fall on the wall.
    #[must_use]
    pub fn faces(&self, wall: &Wall) -> bool {
        match self.source {
            Source::Point(at) => wall.foot(at).1 > 2.0 * AT_THE_LIGHT,
            Source::Far(way) => way.dot(wall.normal) < -1e-6,
        }
    }

    /// The shadow of the convex piece with these corners, on the wall's plane.
    #[must_use]
    pub fn cast(&self, wall: &Wall, corners: &[P3]) -> Option<Convex> {
        let points = self.casting(wall, corners);
        Convex::hull(
            points
                .into_iter()
                .filter_map(|p| self.carry(wall, p))
                .collect(),
        )
    }

    /// The part of the wall it would light if nothing stood in the room.
    #[must_use]
    pub fn reach(&self, wall: &Wall) -> Option<Convex> {
        if !self.faces(wall) {
            return None;
        }
        match &self.aperture {
            None => Some(wall.whole()),
            Some(opening) => self.cast(wall, opening)?.and(&wall.whole()),
        }
    }
}

/// A light's shadows on one wall.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cast {
    /// Which of the lights given.
    pub light: usize,
    pub reach: Option<Convex>,
    /// Convex and overlapping, each within the reach, with the piece that cast it.
    pub shadows: Vec<(usize, Convex)>,
}

/// Everything solid on a wall.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shadows {
    pub casts: Vec<Cast>,
    /// What no light reaches, in convex pieces.
    pub dark: Vec<Convex>,
}

impl Shadows {
    /// Casts `pieces` (convex, by their corners) by `lights` onto `wall`.
    #[must_use]
    pub fn new(wall: &Wall, lights: &[Light], pieces: &[Vec<P3>]) -> Self {
        let mut this = Self::default();
        this.recast(wall, lights, pieces, |_| true, |_| true);
        this
    }

    /// Casts anew what the lights that `moved` throw, and what all throw of the pieces that
    /// `shifted`; the other shadows stay as they are.
    pub fn recast(
        &mut self,
        wall: &Wall,
        lights: &[Light],
        pieces: &[Vec<P3>],
        moved: impl Fn(usize) -> bool,
        shifted: impl Fn(usize) -> bool,
    ) {
        let throw = |light: &Light, reach: &Convex, i: usize| {
            Some((i, light.cast(wall, &pieces[i])?.and(reach)?))
        };
        let mut before = std::mem::take(&mut self.casts).into_iter().peekable();
        let mut dawns = false;
        for (index, light) in lights.iter().enumerate() {
            let cast = before.next_if(|cast| cast.light == index);
            if !moved(index) {
                let Some(mut cast) = cast else { continue };
                if let Some(reach) = &cast.reach {
                    let mut kept = std::mem::take(&mut cast.shadows).into_iter().peekable();
                    for i in 0..pieces.len() {
                        let was = kept.next_if(|(piece, _)| *piece == i);
                        let now = if shifted(i) {
                            throw(light, reach, i)
                        } else {
                            was
                        };
                        cast.shadows.extend(now);
                    }
                }
                self.casts.push(cast);
                continue;
            }
            dawns = true;
            let Some(reach) = light.reach(wall) else {
                continue;
            };
            let shadows = (0..pieces.len())
                .filter_map(|i| throw(light, &reach, i))
                .collect();
            self.casts.push(Cast {
                light: index,
                reach: Some(reach),
                shadows,
            });
        }
        if !dawns && !lights.is_empty() {
            return;
        }
        self.dark = vec![wall.whole()];
        for reach in self.casts.iter().filter_map(|cast| cast.reach.as_ref()) {
            let dark = self.dark.iter();
            self.dark = dark.flat_map(|piece| piece.without(reach)).collect();
        }
    }

    /// Every solid polygon; they overlap.
    pub fn solids(&self) -> impl Iterator<Item = &Convex> {
        let shadows = self.casts.iter().flat_map(|cast| &cast.shadows);
        shadows.map(|(_, shadow)| shadow).chain(&self.dark)
    }

    #[must_use]
    pub fn is_solid(&self, at: P2) -> bool {
        self.solids().any(|solid| solid.contains(at))
    }
}

/// A spot on the edge of a shadow, by what throws it: a point on an edge of a piece of a thing.
/// Whoever stands there goes where that point's shadow goes, however light and thing move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub light: usize,
    pub piece: usize,
    /// The edge's two corners, and how far from the one to the other the point is.
    edge: (usize, usize),
    share: f64,
}

impl Spot {
    /// The spot at `at`, on the outline of the shadow `light` (the `index`th) throws of `piece`
    /// (the `number`th). None where the outline is no edge of the thing: where the wall, a
    /// window or the light's own distance cuts it.
    #[must_use]
    pub fn on(
        wall: &Wall,
        (index, light): (usize, &Light),
        (number, piece): (usize, &[P3]),
        at: P2,
    ) -> Option<Self> {
        let thrown: Vec<(P2, usize)> = piece
            .iter()
            .enumerate()
            .filter_map(|(i, &p)| Some((light.thrown(wall, p)?, i)))
            .collect();
        let hull = Convex::hull(thrown.iter().map(|&(p, _)| p).collect())?;
        let far = |(a, b): (P2, P2)| {
            let t = share_of(at, a, b);
            let off = at - p2(a.u + (b.u - a.u) * t, a.v + (b.v - a.v) * t);
            (off.u * off.u + off.v * off.v, t, a, b)
        };
        let edges = hull.edges().map(far);
        let (off, t, a, b) = edges.min_by(|x, y| x.0.total_cmp(&y.0))?;
        if off > 0.01 * 0.01 {
            return None;
        }
        let corner = |p: P2| {
            let same = |q: P2| (q.u - p.u).abs() < 1e-6 && (q.v - p.v).abs() < 1e-6;
            thrown.iter().find(|(q, _)| same(*q)).map(|&(_, i)| i)
        };
        let (a, b) = (corner(a)?, corner(b)?);
        // Even steps along the shadow are uneven ones along the edge: its far end is spread more.
        let (near, far) = (light.gap(wall, piece[a]), light.gap(wall, piece[b]));
        let share = t * near / (t * near + (1.0 - t) * far);
        Some(Self {
            light: index,
            piece: number,
            edge: (a, b),
            share,
        })
    }

    /// Where on the wall it is with the lights and pieces as they are given.
    #[must_use]
    pub fn at(&self, wall: &Wall, lights: &[Light], pieces: &[Vec<P3>]) -> Option<P2> {
        let piece = pieces.get(self.piece)?;
        let (a, b) = (*piece.get(self.edge.0)?, *piece.get(self.edge.1)?);
        lights.get(self.light)?.thrown(wall, a.lerp(b, self.share))
    }
}
