//! Paints the plastered walls from the simulation's own shadows. The polygons that carry the
//! shadow-player are the ones drawn, so what looks like ground is ground: no shadow map has a say
//! on a wall that can be walked.
//!
//! Each lamp gets a coverage mask of [`SAMPLES`] bits a texel. A bit is the union of the lamp's
//! polygons moved a little, by up to [`SOFT`]; the moves are symmetric, so an edge is half dark
//! exactly where the simulation has it. Every shadow is drawn about equally dark, however weak its
//! lamp and however many others shine there.

use render_engine::glam::Vec3;
use shade_sim::convex::Convex;
use shade_sim::math::{P2, p2};
use shade_sim::shadow::{Shadows, Source, Wall};

/// Texels a metre.
pub const FINE: f64 = 80.0;
/// Half the width of a shadow's soft edge (metres).
pub const SOFT: f64 = 0.018;
const SAMPLES: usize = 16;
/// The brightest a texel can be; the material multiplies by it.
pub const BRIGHTEST: f32 = 1.35;

/// How a lamp shines on plaster.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shine {
    pub source: Source,
    pub color: Vec3,
}

/// The moves of the samples: a spiral over half the disc and its mirror image.
fn moves() -> [P2; SAMPLES] {
    let mut all = [P2::default(); SAMPLES];
    for i in 0..SAMPLES / 2 {
        #[allow(clippy::cast_precision_loss)]
        let (far, turn) = (
            ((i as f64 + 0.5) / (SAMPLES / 2) as f64).sqrt() * SOFT,
            i as f64 * 2.399_963,
        );
        let (sin, cos) = turn.sin_cos();
        all[2 * i] = p2(far * cos, far * sin);
        all[2 * i + 1] = p2(-far * cos, -far * sin);
    }
    all
}

/// The lit and the shadowed share of a lamp's light, a bit a sample.
#[derive(Clone, Default)]
struct Mask {
    lit: Vec<u16>,
    shadow: Vec<u16>,
}

/// One wall's canvas.
pub struct Canvas {
    from: P2,
    to: P2,
    pub width: usize,
    pub height: usize,
    /// The plaster itself: how much of the light each texel gives back.
    plaster: Vec<f32>,
    moves: [P2; SAMPLES],
    masks: Vec<Mask>,
    encode: Vec<u8>,
    /// sRGB RGBA8, the top row first.
    pub pixels: Vec<u8>,
}

/// Steps of the table that turns light into sRGB.
const STEPS: usize = 4096;

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
impl Canvas {
    /// A canvas for `wall`; `grain` is a tile of the plaster's structure, `side` texels square.
    pub fn new(wall: &Wall, grain: &[f32], side: usize) -> Self {
        let width = ((wall.to.u - wall.from.u) * FINE).round() as usize;
        let height = ((wall.to.v - wall.from.v) * FINE).round() as usize;
        let plaster = (0..width * height)
            .map(|i| grain[(i / width % side) * side + (i % width) % side])
            .collect();
        let encode = (0..=STEPS)
            .map(|i| {
                let c = i as f32 / STEPS as f32;
                let encoded = if c <= 0.003_130_8 {
                    12.92 * c
                } else {
                    1.055 * c.powf(1.0 / 2.4) - 0.055
                };
                (encoded * 255.0).round() as u8
            })
            .collect();
        Self {
            from: wall.from,
            to: wall.to,
            width,
            height,
            plaster,
            moves: moves(),
            masks: Vec::new(),
            encode,
            pixels: vec![255; width * height * 4],
        }
    }

    /// Where on the wall a texel's middle is.
    #[cfg(test)]
    fn at(&self, x: usize, y: usize) -> P2 {
        p2(
            self.from.u + (x as f64 + 0.5) / FINE,
            self.to.v - (y as f64 + 0.5) / FINE,
        )
    }

    /// Sets the samples of `mask` that lie in `shape`.
    fn cover(&self, shape: &Convex, mask: &mut [u16]) {
        let corners = shape.corners();
        for (bit, by) in self.moves.iter().enumerate() {
            let (low, high) = shape.bounds();
            // Texel rows whose middles the moved shape covers.
            let first = ((self.to.v - (high.v + by.v)) * FINE - 0.5).ceil().max(0.0) as usize;
            let last = ((self.to.v - (low.v + by.v)) * FINE - 0.5).floor();
            if last < 0.0 {
                continue;
            }
            for y in first..=(last as usize).min(self.height - 1) {
                let v = self.to.v - (y as f64 + 0.5) / FINE - by.v;
                let (mut left, mut right) = (f64::INFINITY, f64::NEG_INFINITY);
                for (i, a) in corners.iter().enumerate() {
                    let b = corners[(i + 1) % corners.len()];
                    if (a.v <= v) != (b.v <= v) {
                        let u = a.u + (b.u - a.u) * (v - a.v) / (b.v - a.v);
                        left = left.min(u);
                        right = right.max(u);
                    }
                }
                let start = ((left + by.u - self.from.u) * FINE - 0.5).ceil().max(0.0);
                let end = ((right + by.u - self.from.u) * FINE - 0.5).floor();
                if end < start {
                    continue;
                }
                let end = (end as usize).min(self.width - 1);
                let row = y * self.width;
                if start as usize <= end {
                    for texel in &mut mask[row + start as usize..=row + end] {
                        *texel |= 1 << bit;
                    }
                }
            }
        }
    }

    /// Paints the wall as `shadows` has it, lit by `shines`, by the lights' numbers there.
    pub fn paint(&mut self, wall: &Wall, shadows: &Shadows, shines: &[Shine]) {
        const AMBIENT: Vec3 = Vec3::new(0.052, 0.060, 0.082);
        /// What a shadow leaves of the light: it is never black, and a little blue.
        const LEFT: Vec3 = Vec3::new(0.17, 0.19, 0.25);
        let texels = self.width * self.height;
        let mut masks = std::mem::take(&mut self.masks);
        masks.resize_with(shadows.casts.len(), Mask::default);
        for (mask, cast) in masks.iter_mut().zip(&shadows.casts) {
            mask.lit.clear();
            let whole = cast.reach.as_ref() == Some(&wall.whole());
            mask.lit.resize(texels, if whole { u16::MAX } else { 0 });
            if let (false, Some(reach)) = (whole, &cast.reach) {
                self.cover(reach, &mut mask.lit);
            }
            mask.shadow.clear();
            mask.shadow.resize(texels, 0);
            for (_, shadow) in &cast.shadows {
                self.cover(shadow, &mut mask.shadow);
            }
        }
        /// A lamp's place before the wall, and its light.
        struct Lamp {
            at: Option<(f32, f32, f32)>,
            color: Vec3,
        }
        let lamps: Vec<Lamp> = shadows
            .casts
            .iter()
            .map(|cast| {
                let shine = &shines[cast.light];
                let at = match shine.source {
                    Source::Point(at) => {
                        let (foot, far) = wall.foot(at);
                        // A window's far lamp shines evenly.
                        (far < 12.0).then_some((foot.u as f32, foot.v as f32, far as f32))
                    }
                    Source::Far(_) => None,
                };
                Lamp {
                    at,
                    color: shine.color,
                }
            })
            .collect();
        let step = 1.0 / FINE as f32;
        let share = |bits: u16| f32::from(bits.count_ones() as u8) / SAMPLES as f32;
        for y in 0..self.height {
            let v = self.to.v as f32 - (y as f32 + 0.5) * step;
            for x in 0..self.width {
                let i = y * self.width + x;
                let u = self.from.u as f32 + (x as f32 + 0.5) * step;
                let mut light = AMBIENT;
                let mut left = Vec3::ONE;
                for (lamp, mask) in lamps.iter().zip(&masks) {
                    let lit = mask.lit[i];
                    if lit != 0 {
                        // Brighter near the lamp, but never so dim that light looks like shadow.
                        let strength = lamp.at.map_or(0.8, |(lu, lv, far)| {
                            let (du, dv) = (u - lu, v - lv);
                            let off = (du * du + dv * dv) / (far * far + 2.0);
                            0.50 + 0.55 / (1.0 + off)
                        });
                        light += lamp.color * (strength * share(lit));
                    }
                    let shadow = mask.shadow[i];
                    if shadow != 0 {
                        left *= Vec3::ONE + (LEFT - Vec3::ONE) * share(shadow);
                    }
                }
                let color = light * left * (self.plaster[i] / BRIGHTEST);
                let encode = |c: f32| self.encode[(c.min(1.0) * STEPS as f32) as usize];
                let texel = &mut self.pixels[i * 4..i * 4 + 3];
                texel[0] = encode(color.x);
                texel[1] = encode(color.y);
                texel[2] = encode(color.z);
            }
        }
        self.masks = masks;
    }
}

/// The plaster's structure: trowel strokes, blotches and a fine grain, a tile of `side` texels.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub fn grain(side: usize) -> Vec<f32> {
    let noise = crate::texture::Tiling::new(5);
    (0..side * side)
        .map(|i| {
            let (u, v) = (
                (i % side) as f64 / side as f64,
                (i / side) as f64 / side as f64,
            );
            let blotch = noise.layered(u, v, 4.0, 3);
            let stroke = noise.at(u + 0.03 * blotch, v, 7.0, 34.0);
            let fine = noise.at(u, v, 150.0, 150.0);
            (0.90 + 0.05 * blotch + 0.022 * stroke + 0.018 * fine) as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use shade_sim::math::p3;
    use shade_sim::room::Side;
    use shade_sim::{Forge, Game, Level};

    /// The heart of the game: beyond a shadow's soft edge, dark is solid and light is not.
    #[test]
    fn what_is_drawn_dark_is_what_is_solid() {
        for (seed, level) in [(1, 2), (2, 5), (3, 7)] {
            let forged = Forge::new(seed, Level(level)).finish();
            let mut game = Game::new(forged.room);
            for &input in &forged.tape {
                game.tick(input);
            }
            let (_, lights) = shade_sim::scene::lights(game.things());
            let shines: Vec<Shine> = lights
                .iter()
                .map(|light| Shine {
                    source: light.source,
                    color: Vec3::ONE,
                })
                .collect();
            for (wall, shadows) in game.walls().iter().zip(game.shadows()) {
                let mut canvas = Canvas::new(wall, &[1.0], 1);
                canvas.paint(wall, shadows, &shines);
                let mut seen = [0, 0];
                for y in (0..canvas.height).step_by(3) {
                    for x in (0..canvas.width).step_by(3) {
                        let at = canvas.at(x, y);
                        let near = |d: f64| {
                            [(d, 0.0), (-d, 0.0), (0.0, d), (0.0, -d)]
                                .map(|(u, v)| shadows.is_solid(p2(at.u + u, at.v + v)))
                        };
                        let solid = shadows.is_solid(at);
                        let edge = SOFT * 1.5 + 1.0 / FINE;
                        if near(edge)
                            .iter()
                            .chain(&near(edge / 2.0))
                            .any(|&s| s != solid)
                        {
                            continue;
                        }
                        let green = canvas.pixels[(y * canvas.width + x) * 4 + 1];
                        seen[usize::from(solid)] += 1;
                        assert_eq!(green < 140, solid, "{green} at {at:?}, seed {seed}");
                    }
                }
                assert!(seen[0] > 1000, "{seen:?}");
            }
        }
    }

    #[test]
    fn an_edge_is_half_dark_where_it_is() {
        let room = shade_sim::Room::from_json(
            r#"{"size":[4,3,4],"plaster":["back"],"bottom":0,"solids":[],"things":[],
                "start":[1,0,1],"goal":[[0,0,0],[1,1,1]],"door":"left","ideas":[]}"#,
        )
        .unwrap();
        let wall = room.wall(Side::Back);
        let canvas = Canvas::new(&wall, &[1.0], 1);
        let mut mask = vec![0_u16; canvas.width * canvas.height];
        // An upright edge through the middle of a column of texels.
        let edge = 2.0 + 0.5 / FINE;
        canvas.cover(&Convex::rect(p2(1.0, 0.5), p2(edge, 2.5)), &mut mask);
        let row = canvas.height / 2 * canvas.width;
        let column = (edge * FINE) as usize;
        let share = |x: usize| mask[row + x].count_ones();
        assert!((7..=9).contains(&share(column)), "{}", share(column));
        assert_eq!(share(column - 3), 16);
        assert_eq!(share(column + 3), 0);
        let _ = p3(0.0, 0.0, 0.0);
    }
}
