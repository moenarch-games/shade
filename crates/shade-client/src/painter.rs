//! Paints the plastered walls from the simulation's own shadows. The polygons that carry the
//! shadow-player are the ones drawn, so what looks like ground is ground: no shadow map has a say
//! on a wall that can be walked.
//!
//! Each lamp gets a coverage mask of [`SAMPLES`] bits a texel. A bit is the union of the lamp's
//! polygons moved a little, by up to [`SOFT`]; the moves are symmetric, so an edge is half dark
//! exactly where the simulation has it. While a lamp moves the whole wall is painted anew for every
//! frame, so what is even is painted in runs: only texels at an edge are looked at one by one, and
//! the light is worked out every [`BLOCK`] texels. Every shadow is drawn about equally dark, however weak its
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

/// Texels between two places the light is worked out at.
const BLOCK: usize = 8;

/// The samples a lamp lights in a row of texels, and those a thing keeps its light from.
#[derive(Clone, Default)]
struct Mask {
    lit: Vec<u16>,
    shadow: Vec<u16>,
}

/// A shape's sides as lines along the rows: `u` at `v = 0` and its change with `v`. Between the
/// lowest and the highest corner a row lies in the shape right of all the left and left of all the
/// right ones.
struct Sides {
    left: Vec<(f64, f64)>,
    right: Vec<(f64, f64)>,
    low: f64,
    high: f64,
}

impl Sides {
    fn new(shape: &Convex) -> Self {
        let corners = shape.corners();
        #[allow(clippy::cast_precision_loss)]
        let part = 1.0 / corners.len() as f64;
        let middle = corners.iter().fold(P2::default(), |sum, c| {
            p2(sum.u + c.u * part, sum.v + c.v * part)
        });
        let (low, high) = shape.bounds();
        let mut sides = Self {
            left: Vec::new(),
            right: Vec::new(),
            low: low.v,
            high: high.v,
        };
        for (a, b) in shape.edges() {
            if (a.v - b.v).abs() < 1e-9 {
                continue;
            }
            let slope = (b.u - a.u) / (b.v - a.v);
            let line = (a.u - slope * a.v, slope);
            if middle.u > line.0 + line.1 * middle.v {
                sides.left.push(line);
            } else {
                sides.right.push(line);
            }
        }
        sides
    }

    fn span(&self, v: f64) -> (f64, f64) {
        let at = |&(u, slope): &(f64, f64)| u + slope * v;
        (
            self.left.iter().map(at).fold(f64::NEG_INFINITY, f64::max),
            self.right.iter().map(at).fold(f64::INFINITY, f64::min),
        )
    }
}

/// A lamp's place before the wall, and its light.
struct Lamp {
    at: Option<(f32, f32, f32)>,
    color: Vec3,
}

/// One wall's canvas.
pub struct Canvas {
    from: P2,
    to: P2,
    pub width: usize,
    pub height: usize,
    /// The plaster itself: how much of the light each texel gives back, as a factor of its sRGB
    /// value, in [`GRAIN`]ths.
    plaster: Vec<u16>,
    moves: [P2; SAMPLES],
    masks: Vec<Mask>,
    encode: Vec<u16>,
    /// sRGB RGBA8, the top row first.
    pub pixels: Vec<u8>,
}

/// Steps of the table that turns light into sRGB.
const STEPS: usize = 4096;
const GRAIN: f32 = 32768.0;
/// The sRGB curve is a power of the light less this; with it added, factors of the light are
/// factors of the value.
const TOE: f32 = 0.055;
/// The table's values are of 256 parts of a step of the texel's.
const PARTS: f32 = 256.0 * 255.0 / 1.06;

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
        let tile: Vec<u16> = grain
            .iter()
            .map(|g| (g.powf(1.0 / 2.4) * GRAIN).round().min(GRAIN) as u16)
            .collect();
        let plaster = (0..width * height)
            .map(|i| tile[(i / width % side) * side + (i % width) % side])
            .collect();
        let encode = (0..=STEPS)
            .map(|i| {
                let c = i as f32 / STEPS as f32;
                (1.055 * c.powf(1.0 / 2.4) * PARTS).round() as u16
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

    /// Sets the samples that lie in a shape, in the row of texels at `v`.
    fn cover(&self, shape: &Sides, v: f64, row: &mut [u16]) {
        if v + SOFT < shape.low || v - SOFT > shape.high {
            return;
        }
        // The texels each sample covers, as a half-open range.
        let mut spans = [(0, 0); SAMPLES];
        let (mut first, mut last) = (0, self.width);
        for (span, by) in spans.iter_mut().zip(&self.moves) {
            let at = v - by.v;
            if at >= shape.low && at < shape.high {
                let (left, right) = shape.span(at);
                let start = ((left + by.u - self.from.u) * FINE - 0.5).ceil().max(0.0) as usize;
                let end = ((right + by.u - self.from.u) * FINE + 0.5).floor().max(0.0) as usize;
                *span = (start, end.min(self.width).max(start));
            }
            first = first.max(span.0);
            last = last.min(span.1);
        }
        if first < last {
            row[first..last].fill(u16::MAX);
        }
        for (bit, &(start, end)) in spans.iter().enumerate() {
            let ends = if first < last {
                [(start, first), (last, end)]
            } else {
                [(start, end.min(self.width)), (0, 0)]
            };
            for (start, end) in ends {
                if start < end {
                    row[start..end].iter_mut().for_each(|t| *t |= 1 << bit);
                }
            }
        }
    }

    /// The light on a spot whose samples lie so, as values of the table.
    fn color(&self, lamps: &[Lamp], bits: &[(u16, u16)], (u, v): (f32, f32)) -> [u32; 3] {
        const AMBIENT: Vec3 = Vec3::new(0.052, 0.060, 0.082);
        /// What a shadow leaves of the light: it is never black, and a little blue.
        const LEFT: Vec3 = Vec3::new(0.17, 0.19, 0.25);
        let share = |bits: u16| f32::from(bits.count_ones() as u8) / SAMPLES as f32;
        let mut light = AMBIENT;
        let mut left = Vec3::ONE;
        for (lamp, &(lit, shadow)) in lamps.iter().zip(bits) {
            if lit != 0 {
                // Brighter near the lamp, but never so dim that light looks like shadow.
                let strength = lamp.at.map_or(0.8, |(lu, lv, far)| {
                    let (du, dv) = (u - lu, v - lv);
                    let off = (du * du + dv * dv) / (far * far + 2.0);
                    0.50 + 0.55 / (1.0 + off)
                });
                light += lamp.color * (strength * share(lit));
            }
            if shadow != 0 {
                left *= Vec3::ONE + (LEFT - Vec3::ONE) * share(shadow);
            }
        }
        let color = light * left;
        [color.x, color.y, color.z]
            .map(|c| u32::from(self.encode[((c / BRIGHTEST).min(1.0) * STEPS as f32) as usize]))
    }

    /// Paints the wall as `shadows` has it, lit by `shines`, by the lights' numbers there.
    pub fn paint(&mut self, wall: &Wall, shadows: &Shadows, shines: &[Shine]) {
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
        // What reaches the wall of each lamp, if not all of it, and what things keep from it.
        let shapes: Vec<(Option<Sides>, bool, Vec<Sides>)> = shadows
            .casts
            .iter()
            .map(|cast| {
                let whole = cast.reach.as_ref() == Some(&wall.whole());
                let reach = cast.reach.as_ref().filter(|_| !whole).map(Sides::new);
                let shadows = cast.shadows.iter().map(|(_, shape)| Sides::new(shape));
                (reach, whole, shadows.collect())
            })
            .collect();
        let mut masks = std::mem::take(&mut self.masks);
        masks.resize_with(shapes.len(), Mask::default);
        let mut pixels = std::mem::take(&mut self.pixels);
        let step = 1.0 / FINE as f32;
        let mut bits = vec![(0_u16, 0_u16); masks.len()];
        for (y, line) in pixels.chunks_exact_mut(self.width * 4).enumerate() {
            let v = self.to.v - (y as f64 + 0.5) / FINE;
            for (mask, (reach, whole, shadows)) in masks.iter_mut().zip(&shapes) {
                mask.lit.clear();
                mask.lit
                    .resize(self.width, if *whole { u16::MAX } else { 0 });
                if let Some(reach) = reach {
                    self.cover(reach, v, &mut mask.lit);
                }
                mask.shadow.clear();
                mask.shadow.resize(self.width, 0);
                for shadow in shadows {
                    self.cover(shadow, v, &mut mask.shadow);
                }
            }
            self.paint_row(y, line, &lamps, &masks, &mut bits, (v as f32, step));
        }
        self.pixels = pixels;
        self.masks = masks;
    }

    fn paint_row(
        &self,
        y: usize,
        line: &mut [u8],
        lamps: &[Lamp],
        masks: &[Mask],
        bits: &mut [(u16, u16)],
        (v, step): (f32, f32),
    ) {
        /// What the curve is below the table, in its parts, less half a step to round.
        const OFF: u32 = (TOE * PARTS) as u32;
        let plaster = &self.plaster[y * self.width..(y + 1) * self.width];
        let u = |x: f32| self.from.u as f32 + x * step;
        // sRGB = (table * grain - toe), scaled back to 0..255.
        let show = |value: u32, grain: u16| -> u8 {
            let value = (value * u32::from(grain)) >> 15;
            // 1.06 / 256 of them are a step of the texel's.
            let value = value.saturating_sub(OFF) * 4342 + (1 << 19);
            (value >> 20).min(255) as u8
        };
        // The colour at the end of the last block, if the next has the same samples.
        let mut known: Option<[u32; 3]> = None;
        let blocks = line.chunks_mut(BLOCK * 4).zip(plaster.chunks(BLOCK));
        for (number, (texels, plaster)) in blocks.enumerate() {
            let from = number * BLOCK;
            let to = from + plaster.len();
            let mut even = true;
            for (bits, mask) in bits.iter_mut().zip(masks) {
                let (lit, shadow) = (&mask.lit[from..to], &mask.shadow[from..to]);
                let now = (lit[0], shadow[0]);
                even &= lit.iter().fold(0, |all, &t| all | t ^ now.0) == 0
                    && shadow.iter().fold(0, |all, &t| all | t ^ now.1) == 0;
                if now != *bits {
                    known = None;
                    *bits = now;
                }
            }
            if even {
                let start = known.unwrap_or_else(|| self.color(lamps, bits, (u(from as f32), v)));
                let end = self.color(lamps, bits, (u((from + BLOCK) as f32), v));
                let eighth =
                    |c: usize, i: u32| (start[c] * (15 - 2 * i) + end[c] * (2 * i + 1)) >> 4;
                for (i, (texel, &grain)) in
                    (0_u32..).zip(texels.as_chunks_mut::<4>().0.iter_mut().zip(plaster))
                {
                    texel[0] = show(eighth(0, i), grain);
                    texel[1] = show(eighth(1, i), grain);
                    texel[2] = show(eighth(2, i), grain);
                }
                known = Some(end);
            } else {
                for (i, (texel, &grain)) in texels
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(plaster)
                    .enumerate()
                {
                    for (bits, mask) in bits.iter_mut().zip(masks) {
                        *bits = (mask.lit[from + i], mask.shadow[from + i]);
                    }
                    let color = self.color(lamps, bits, (u((from + i) as f32 + 0.5), v));
                    for (shown, value) in texel.iter_mut().zip(color) {
                        *shown = show(value, grain);
                    }
                }
                known = None;
            }
        }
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
    use shade_sim::room::Side;
    use shade_sim::{Forge, Game, Level};

    /// How long a wall takes, for `cargo test --release -- --ignored --nocapture`.
    #[test]
    #[ignore = "measures"]
    fn how_long_painting_takes() {
        let forged = Forge::new(3, Level(7)).finish();
        let game = Game::new(forged.room);
        let (_, lights) = shade_sim::scene::lights(game.things());
        let shine = |light: &shade_sim::shadow::Light| Shine {
            source: light.source,
            color: Vec3::ONE,
        };
        let shines: Vec<Shine> = lights.iter().map(shine).collect();
        let (wall, shadows) = (&game.walls()[0], &game.shadows()[0]);
        let mut canvas = Canvas::new(wall, &grain(64), 64);
        let start = std::time::Instant::now();
        for _ in 0..100 {
            canvas.paint(wall, shadows, &shines);
        }
        println!(
            "{} x {}, {} lights: {:?} a wall",
            canvas.width,
            canvas.height,
            shadows.casts.len(),
            start.elapsed() / 100
        );
    }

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
                let seen = agrees(&mut canvas, wall, shadows, &shines, 3);
                assert!(seen[0] > 1000, "{seen:?}");
            }
        }
    }

    /// Paints and compares; how many texels were lit and how many dark.
    fn agrees(
        canvas: &mut Canvas,
        wall: &Wall,
        shadows: &Shadows,
        shines: &[Shine],
        step: usize,
    ) -> [u32; 2] {
        canvas.paint(wall, shadows, shines);
        let mut seen = [0, 0];
        for y in (0..canvas.height).step_by(step) {
            for x in (0..canvas.width).step_by(step) {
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
                assert_eq!(green < 140, solid, "{green} at {at:?}");
            }
        }
        seen
    }

    /// The same while a lamp moves, at the ticks and between them, on one canvas painted over and
    /// over: what is seen is where the shadow is at that moment, not a frame before.
    #[test]
    fn what_is_drawn_dark_stays_what_is_solid_while_a_lamp_moves() {
        for path in [
            r#"{"line":{"from":[7,1.6,5],"to":[1,1.6,5]}}"#,
            r#"{"line":{"from":[2,3.4,5],"to":[2,0.9,5]}}"#,
        ] {
            stays_what_is_solid(&format!(
                r#"{{"kind":"crate","at":[4.2,0,2]}},
                  {{"kind":"lamp.trolley","at":[2,0,6],"motion":{{"path":{path},
                  "gait":{{"shuttle":{{"travel":120,"rest":20}}}},"running":true}}}}"#
            ));
        }
    }

    /// The same for a cast on something that travels, that turns, or that swings, and while the lamp
    /// moves as well: its outline is another one at every moment.
    #[test]
    fn what_is_drawn_dark_stays_what_is_solid_while_a_cast_moves() {
        let still = r#"{"kind":"lamp.stand","at":[5,0,5]}"#;
        let trolley = r#"{"kind":"lamp.trolley","at":[1,0,6],"motion":{
            "path":{"line":{"from":[7,1.6,5],"to":[3,1.6,5]}},
            "gait":{"shuttle":{"travel":120,"rest":20}},"running":true}}"#;
        let shuttle = r#"{"shuttle":{"travel":120,"rest":20}}"#;
        let round = r#"{"round":{"period":240}}"#;
        for (kind, path, gait, cast, top, lamp) in [
            (
                "cart",
                r#"{"line":{"from":[3,0,2],"to":[6.5,0,2]}}"#,
                shuttle,
                "steps",
                0.24,
                still,
            ),
            (
                "table",
                r#"{"wheel":{"at":[4.5,0,2],"from":0,"by":6.283185307179586}}"#,
                round,
                "wing",
                0.24,
                still,
            ),
            (
                "swing",
                r#"{"swing":{"pivot":[4.5,4.67,2],"length":4.42,"reach":0.35,"along":[1,0,0],"pushed":true}}"#,
                round,
                "hand",
                0.1,
                still,
            ),
            (
                "table",
                r#"{"wheel":{"at":[4.5,0,2],"from":0,"by":1.5707963267948966}}"#,
                shuttle,
                "frieze",
                0.24,
                trolley,
            ),
        ] {
            stays_what_is_solid(&format!(
                r#"{{"kind":"{cast}","at":[0,{top},0],"on":1}},
                  {{"kind":"carrier.{kind}","at":[9,0,6],"motion":{{"path":{path},
                  "gait":{gait},"running":true}}}},{lamp}"#
            ));
        }
    }

    fn stays_what_is_solid(things: &str) {
        let room = shade_sim::Room::from_json(&format!(
            r#"{{"size":[10,5,7],"plaster":["back"],"bottom":0,
                "solids":[{{"look":"floor","from":[0,-1,0],"to":[10,0,7]}}],
                "things":[{things}],
                "start":[2,0,3],"goal":[[9,0,0],[10,1,1]],"door":"right","ideas":[]}}"#
        ))
        .unwrap();
        let mut game = Game::new(std::sync::Arc::new(room));
        let wall = game.walls()[0];
        let mut canvas = Canvas::new(&wall, &[1.0], 1);
        let (mut before, mut moved, mut dark) = (game.shadows()[0].clone(), 0, 0);
        for tick in 1..=200 {
            game.tick(shade_sim::game::Input::default());
            let now = game.shadows()[0].clone();
            assert!(
                close(&game.shadows_before(1.0)[0], &before),
                "tick {tick}: a tick back is not the tick before"
            );
            moved += i32::from(now != before);
            if tick % 20 == 0 {
                for early in [0.7, 0.3, 0.0] {
                    let shown = &game.shadows_before(early)[0];
                    assert!(early > 0.0 || close(shown, &now));
                    let shines = crate::stage::shines(game.things(), -early);
                    let seen = agrees(&mut canvas, &wall, shown, &shines, 7);
                    assert!(seen[0] > 200, "{seen:?}");
                    dark += seen[1];
                }
            }
            before = now;
        }
        assert!(moved > 100 && dark > 300, "{moved} {dark}");
    }

    fn close(a: &Shadows, b: &Shadows) -> bool {
        (0..40).all(|i| {
            (0..20).all(|j| {
                let at = p2(f64::from(i) * 0.25 + 0.013, f64::from(j) * 0.25 + 0.017);
                a.is_solid(at) == b.is_solid(at)
            })
        })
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
        let mut row = vec![0_u16; canvas.width];
        // An upright edge through the middle of a column of texels.
        let edge = 2.0 + 0.5 / FINE;
        let shape = Convex::rect(p2(1.0, 0.5), p2(edge, 2.5));
        canvas.cover(&Sides::new(&shape), 1.5, &mut row);
        let column = (edge * FINE) as usize;
        let share = |x: usize| row[x].count_ones();
        assert!((7..=9).contains(&share(column)), "{}", share(column));
        assert_eq!(share(column - 3), 16);
        assert_eq!(share(column + 3), 0);
    }
}
