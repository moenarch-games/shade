//! What things look like, by the names of the kit (asset-tooling's `shade-workshop`, read by
//! [`crate::release`]). Until it is there, the same things built here in code, to the same sizes,
//! take its place, so a page plays before its models have come. What glows is always built here.

use crate::figure::Part;
use crate::release::Release;
use crate::shape::Shaper;
use crate::texture::{self, Surface};
use render_engine::glam::{Mat4, Quat, Vec3};
use render_engine::material::{Sampler, StandardMaterial, TextureData};
use render_engine::mesh::MeshData;
use render_engine::world::{MaterialId, MeshId, World};
use std::collections::HashMap;

/// A mesh and its material; a thing has one for each material it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub mesh: MeshId,
    pub material: MaterialId,
    /// Whether it casts shadows in the room; what a lamp shines through does not.
    pub casts: bool,
}

/// The materials the room shares.
pub struct Palette {
    pub timber: MaterialId,
    pub boards: MaterialId,
    pub oak: MaterialId,
    pub gypsum: MaterialId,
    pub brick: MaterialId,
    pub iron: MaterialId,
    pub brass: MaterialId,
    pub felt: MaterialId,
    pub wool: MaterialId,
    pub cut: MaterialId,
    pub glow: MaterialId,
    pub moon: MaterialId,
    pub way: MaterialId,
    pub mark: MaterialId,
    /// The shadow-player.
    pub black: MaterialId,
}

pub fn plain(color: [f32; 3], roughness: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: Vec3::from(color).extend(1.0),
        perceptual_roughness: roughness,
        reflectance: 0.3,
        ..StandardMaterial::default()
    }
}

pub fn unlit(color: [f32; 3]) -> StandardMaterial {
    StandardMaterial {
        unlit: true,
        ..plain(color, 1.0)
    }
}

impl Palette {
    fn new(world: &mut World) -> Self {
        let mut textured = |surface: &Surface| {
            let mut add = |texture: &TextureData| {
                world.add_texture(&TextureData {
                    sampler: Sampler {
                        anisotropy_clamp: Some(8),
                        ..Sampler::default()
                    },
                    ..texture.clone()
                })
            };
            StandardMaterial {
                base_color_texture: Some(add(&surface.color)),
                normal_map_texture: Some(add(&surface.normal)),
                ..plain([1.0; 3], 0.85)
            }
        };
        let wood = textured(&texture::timber());
        let gypsum = textured(&texture::gypsum());
        let brick = textured(&texture::brick());
        let mut add = |of: &StandardMaterial, color: [f32; 3], roughness| {
            world.add_material(&StandardMaterial {
                base_color: Vec3::from(color).extend(1.0),
                perceptual_roughness: roughness,
                ..*of
            })
        };
        Self {
            timber: add(&wood, [0.62, 0.42, 0.24], 0.8),
            boards: add(&wood, [0.36, 0.23, 0.14], 0.75),
            oak: add(&wood, [0.80, 0.56, 0.32], 0.6),
            gypsum: add(&gypsum, [0.82, 0.79, 0.73], 0.8),
            brick: add(&brick, [0.62, 0.52, 0.46], 0.95),
            iron: add(&plain([0.09, 0.09, 0.10], 0.5), [0.09, 0.09, 0.10], 0.5),
            brass: world.add_material(&StandardMaterial {
                metallic: 0.9,
                ..plain([0.72, 0.50, 0.20], 0.35)
            }),
            felt: world.add_material(&plain([0.32, 0.035, 0.03], 0.95)),
            wool: world.add_material(&plain([0.78, 0.44, 0.06], 0.95)),
            cut: world.add_material(&unlit([0.030, 0.028, 0.034])),
            glow: world.add_material(&unlit([4.2, 3.0, 1.6])),
            moon: world.add_material(&unlit([1.1, 1.5, 2.1])),
            way: world.add_material(&unlit([1.15, 0.66, 0.24])),
            mark: world.add_material(&unlit([1.5, 0.95, 0.30])),
            black: world.add_material(&unlit([0.006, 0.006, 0.012])),
        }
    }
}

/// See the module.
pub struct Kit {
    pub palette: Palette,
    made: HashMap<String, Vec<Layer>>,
    /// The kit's meshes and the material they share.
    models: HashMap<String, MeshData>,
    pub surface: Option<MaterialId>,
}

/// A piece of the kit in a mesh made for one room: its name, its size and where it goes. It is not
/// turned: the kit's normal maps hold for the piece as it was modelled.
pub type Placed<'a> = (&'a str, Vec3, Vec3);

impl Kit {
    pub fn new(world: &mut World) -> Self {
        Self {
            palette: Palette::new(world),
            made: HashMap::new(),
            models: HashMap::new(),
            surface: None,
        }
    }

    /// Takes the kit's models from now on. Nothing may still show what was there before.
    pub fn stock(&mut self, world: &mut World, release: Release) {
        for layer in self.made.drain().flat_map(|(_, layers)| layers) {
            world.remove_mesh(layer.mesh);
        }
        self.surface = Some(release.material(world));
        self.models = release.meshes;
    }

    /// Pieces of the kit in one mesh, if the kit is there.
    pub fn joined(&self, pieces: &[Placed]) -> Option<MeshData> {
        let mut whole = MeshData::default();
        for &(name, size, at) in pieces {
            let piece = self.models.get(name)?;
            let first = u32::try_from(whole.positions.len()).ok()?;
            let places = piece.positions.iter().map(|&p| p * size + at);
            whole.positions.extend(places);
            let normals = piece.normals.iter();
            let normals = normals.map(|&n| (n / size).normalize_or(Vec3::Y));
            whole.normals.extend(normals);
            whole.uvs.extend_from_slice(&piece.uvs);
            whole.colors.extend_from_slice(&piece.colors);
            let indices = piece.indices.iter().map(|i| first + i);
            whole.indices.extend(indices);
        }
        Some(whole)
    }

    /// The layers of a thing by its name in the kit.
    pub fn look(&mut self, world: &mut World, name: &str) -> Vec<Layer> {
        if let Some(layers) = self.made.get(name) {
            return layers.clone();
        }
        let mut built = standin(&self.palette, name);
        if let (Some(surface), Some(model)) = (self.surface, self.models.get(name)) {
            let casts = casts(name);
            built.retain(|&(_, material, _)| material == self.palette.glow);
            built.push((model.clone(), surface, casts));
        }
        let layers: Vec<Layer> = built
            .into_iter()
            .map(|(mesh, material, casts)| Layer {
                mesh: world.add_mesh(&mesh),
                material,
                casts,
            })
            .collect();
        self.made.insert(name.to_owned(), layers.clone());
        layers
    }
}

/// Whether a piece casts shadows in the room. A lamp's own foot would stand in its light, and so would
/// the box that moves it: cranked low, the lamp threw that box's shadow about its own post.
fn casts(name: &str) -> bool {
    const NOT: [&str; 13] = [
        "lamp.",
        "crank",
        "clockwork",
        "rail.",
        "trolley.",
        "hoist.",
        "pendulum.",
        "lantern.",
        "turntable",
        "beam",
        "track.",
        "table.",
        "cradle.",
    ];
    !NOT.iter().any(|part| name.starts_with(part))
}

type Built = Vec<(MeshData, MaterialId, bool)>;

/// A shaper for each material a stand-in uses.
struct Bench<'a> {
    palette: &'a Palette,
    parts: Vec<(Shaper, MaterialId, bool)>,
}

impl Bench<'_> {
    fn of(&mut self, material: MaterialId, casts: bool) -> &mut Shaper {
        let known = self
            .parts
            .iter()
            .position(|(_, m, c)| *m == material && *c == casts);
        let index = known.unwrap_or_else(|| {
            self.parts.push((Shaper::new(1.0), material, casts));
            self.parts.len() - 1
        });
        &mut self.parts[index].0
    }

    /// A box between two corners.
    fn block(&mut self, material: MaterialId, from: Vec3, to: Vec3, bevel: f32, seed: u32) {
        let place = Mat4::from_translation((from + to) / 2.0);
        self.of(material, true)
            .block(place, (to - from) / 2.0, bevel, 0.0, seed);
    }

    fn turned(&mut self, material: MaterialId, at: Vec3, profile: &[(f32, f32)], sides: u32) {
        self.of(material, true)
            .turned(Mat4::from_translation(at), profile, 1.0, sides);
    }

    /// What burns: a small ball that casts nothing.
    fn bulb(&mut self, at: Vec3, radius: f32) {
        let ball: Vec<(f32, f32)> = (0..=8_u8)
            .map(|i| {
                let turn = f32::from(i) / 8.0 * std::f32::consts::PI;
                (radius * turn.sin(), -radius * turn.cos())
            })
            .collect();
        self.of(self.palette.glow, false)
            .turned(Mat4::from_translation(at), &ball, 1.0, 14);
    }

    fn finish(self) -> Built {
        self.parts
            .into_iter()
            .map(|(shaper, material, casts)| (shaper.finish(), material, casts))
            .collect()
    }
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// Builds the stand-in of a name of the kit.
#[allow(clippy::too_many_lines)]
fn standin(p: &Palette, name: &str) -> Built {
    let mut b = Bench {
        palette: p,
        parts: Vec::new(),
    };
    match name {
        "crate" => {
            // Boards between a frame, exactly a cube of one metre outside.
            b.block(
                p.timber,
                v(-0.47, 0.03, -0.47),
                v(0.47, 0.97, 0.47),
                0.004,
                1,
            );
            for (i, (y0, y1)) in [(0.0, 0.11), (0.89, 1.0)].into_iter().enumerate() {
                let seed = 10 * u32::try_from(i).unwrap_or(0);
                b.block(p.oak, v(-0.5, y0, -0.5), v(0.5, y1, -0.39), 0.008, seed + 2);
                b.block(p.oak, v(-0.5, y0, 0.39), v(0.5, y1, 0.5), 0.008, seed + 3);
                b.block(
                    p.oak,
                    v(-0.5, y0, -0.39),
                    v(-0.39, y1, 0.39),
                    0.008,
                    seed + 4,
                );
                b.block(p.oak, v(0.39, y0, -0.39), v(0.5, y1, 0.39), 0.008, seed + 5);
            }
            for (x, z) in [(-0.5, -0.5), (0.39, -0.5), (-0.5, 0.39), (0.39, 0.39)] {
                b.block(p.oak, v(x, 0.11, z), v(x + 0.11, 0.89, z + 0.11), 0.008, 30);
            }
            for turn in 0..4_u8 {
                let place = Mat4::from_rotation_y(f32::from(turn) * std::f32::consts::FRAC_PI_2)
                    * Mat4::from_translation(v(0.0, 0.5, 0.485))
                    * Mat4::from_rotation_z(0.785);
                b.of(p.oak, true)
                    .block(place, v(0.53, 0.05, 0.012), 0.006, 0.0, 31);
            }
        }
        "drum" => {
            b.turned(
                p.gypsum,
                Vec3::ZERO,
                &[
                    (0.40, 0.0),
                    (0.45, 0.02),
                    (0.45, 0.08),
                    (0.41, 0.11),
                    (0.41, 0.69),
                    (0.45, 0.72),
                    (0.45, 0.78),
                    (0.42, 0.80),
                ],
                28,
            );
            for i in 0..14_u8 {
                let turn = f32::from(i) / 14.0 * std::f32::consts::TAU;
                let at = v(0.415 * turn.cos(), 0.0, 0.415 * turn.sin());
                b.turned(p.gypsum, at, &[(0.028, 0.10), (0.028, 0.70)], 8);
            }
        }
        "frieze" => {
            b.block(
                p.gypsum,
                v(-0.55, 0.0, -0.24),
                v(0.55, 0.12, 0.24),
                0.01,
                43,
            );
            b.block(
                p.gypsum,
                v(-1.08, 0.12, -0.075),
                v(1.08, 0.98, 0.075),
                0.01,
                44,
            );
            for (y0, y1) in [(0.12, 0.21), (0.885, 1.0)] {
                b.block(p.gypsum, v(-1.1, y0, -0.11), v(1.1, y1, 0.11), 0.01, 45);
            }
        }
        "wing" => {
            b.block(p.gypsum, v(-0.3, 0.0, -0.3), v(0.3, 0.5, 0.3), 0.01, 46);
            // Its outline, a plate as thick as the simulation has it.
            let edge = [
                (-0.25, 0.5),
                (0.3, 0.5),
                (1.3, 1.5),
                (1.2, 1.72),
                (-0.25, 1.0),
            ];
            for i in 1..edge.len() - 1 {
                let side = |z: f32| [edge[0], edge[i], edge[i + 1]].map(|(x, y)| v(x, y, z));
                b.of(p.gypsum, true).wedge(side(-0.09), side(0.09));
            }
        }
        "steps" => {
            for i in 0..4_u8 {
                let i = f32::from(i);
                let (x, y) = (-0.8 + 0.4 * i, 0.4 * i);
                b.block(p.gypsum, v(x, y, -0.35), v(0.8, y + 0.35, 0.35), 0.01, 40);
                b.block(
                    p.gypsum,
                    v(x, y + 0.35, -0.35),
                    v(0.8, y + 0.4, 0.35),
                    0.012,
                    41,
                );
            }
        }
        "hand" => {
            // A plaster hand on its plinth, pointing.
            b.block(p.gypsum, v(-0.4, 0.0, -0.3), v(0.4, 0.12, 0.3), 0.01, 50);
            b.block(
                p.gypsum,
                v(-0.33, 0.12, -0.23),
                v(0.33, 0.78, 0.23),
                0.02,
                51,
            );
            b.block(p.gypsum, v(-0.4, 0.78, -0.3), v(0.4, 0.9, 0.3), 0.015, 52);
            b.block(p.gypsum, v(-0.38, 0.9, -0.2), v(-0.12, 1.38, 0.2), 0.07, 53);
            b.block(
                p.gypsum,
                v(-0.18, 0.93, -0.23),
                v(0.34, 1.42, 0.23),
                0.09,
                54,
            );
            let of = b.of(p.gypsum, true);
            of.bar(v(0.25, 1.33, 0.12), v(0.8, 1.33, 0.09), (0.082, 0.075), 14);
            of.bar(v(0.8, 1.33, 0.09), v(1.29, 1.32, 0.05), (0.075, 0.055), 14);
            for (i, z) in [(0.0, 0.01), (1.0, -0.09), (2.0, -0.18)] {
                let y = 1.22 - 0.09 * i;
                of.bar(v(0.28, y, z), v(0.42, y - 0.02, z), (0.075, 0.07), 12);
            }
        }
        "arch" => {
            for side in [-1.0, 1.0] {
                let (a, c) = (side * 1.2_f32, side * 0.9_f32);
                let (from, to) = (a.min(c), a.max(c));
                b.block(p.gypsum, v(from, 0.0, -0.2), v(to, 0.16, 0.2), 0.012, 60);
                b.block(
                    p.gypsum,
                    v(from + 0.02, 0.16, -0.18),
                    v(to - 0.02, 1.02, 0.18),
                    0.012,
                    61,
                );
                b.block(p.gypsum, v(from, 1.02, -0.2), v(to, 1.1, 0.2), 0.012, 62);
                b.block(p.gypsum, v(from, 1.1, -0.19), v(to, 1.9, 0.19), 0.004, 63);
                // The haunch: a wedge under the lintel.
                let ends: Vec<Vec3> = [-0.19, 0.19]
                    .iter()
                    .flat_map(|&z| {
                        [
                            v(side * 0.9, 1.1, z),
                            v(side * 0.9, 1.6, z),
                            v(side * 0.4, 1.6, z),
                        ]
                    })
                    .collect();
                b.of(p.gypsum, true)
                    .wedge([ends[0], ends[1], ends[2]], [ends[3], ends[4], ends[5]]);
            }
            b.block(p.gypsum, v(-0.9, 1.6, -0.19), v(0.9, 1.9, 0.19), 0.004, 64);
            b.block(p.gypsum, v(-0.12, 1.56, -0.2), v(0.12, 1.9, 0.2), 0.015, 65);
        }
        "amphora" => b.turned(
            p.gypsum,
            Vec3::ZERO,
            &[
                (0.07, 0.0),
                (0.09, 0.03),
                (0.2, 0.3),
                (0.2, 0.38),
                (0.09, 0.5),
                (0.08, 0.56),
                (0.1, 0.62),
            ],
            20,
        ),
        "lamp.stand" => lamp_stand(&mut b, 1.6),
        "lamp.low" => lamp_stand(&mut b, 0.6),
        "lamp.lantern" => {
            b.block(
                p.brass,
                v(-0.12, 0.0, -0.12),
                v(0.12, 0.04, 0.12),
                0.006,
                70,
            );
            b.block(
                p.brass,
                v(-0.12, 0.30, -0.12),
                v(0.12, 0.34, 0.12),
                0.006,
                71,
            );
            for (x, z) in [
                (-0.105, -0.105),
                (0.105, -0.105),
                (-0.105, 0.105),
                (0.105, 0.105),
            ] {
                b.of(p.brass, false)
                    .bar(v(x, 0.03, z), v(x, 0.31, z), (0.009, 0.009), 6);
            }
            b.of(p.brass, false)
                .bar(v(-0.07, 0.36, 0.0), v(0.07, 0.36, 0.0), (0.01, 0.01), 6);
            b.bulb(v(0.0, 0.2, 0.0), 0.05);
        }
        "lamp.head" => {
            // Hangs on a rail or a mast, its bulb at the origin.
            b.bulb(Vec3::ZERO, 0.06);
            let of = b.of(p.brass, false);
            of.turned(
                Mat4::IDENTITY,
                &[(0.17, 0.02), (0.15, 0.08), (0.07, 0.15), (0.03, 0.17)],
                1.0,
                18,
            );
        }
        "crank" => {
            // The box with the wheel that moves a lamp on its rail.
            b.block(
                p.boards,
                v(-0.14, 0.0, -0.14),
                v(0.14, 0.95, 0.14),
                0.01,
                80,
            );
            b.block(p.iron, v(-0.16, 0.95, -0.16), v(0.16, 1.0, 0.16), 0.008, 81);
            let of = b.of(p.brass, true);
            for i in 0..16_u8 {
                let at = |i: u8| {
                    let turn = f32::from(i) / 16.0 * std::f32::consts::TAU;
                    v(0.15 * turn.cos(), 0.78 + 0.15 * turn.sin(), 0.2)
                };
                of.bar(at(i), at(i + 1), (0.014, 0.014), 6);
            }
            of.bar(v(-0.15, 0.78, 0.2), v(0.15, 0.78, 0.2), (0.01, 0.01), 6);
            of.bar(v(0.0, 0.63, 0.2), v(0.0, 0.93, 0.2), (0.01, 0.01), 6);
            of.bar(v(0.0, 0.78, 0.13), v(0.0, 0.78, 0.22), (0.02, 0.02), 8);
        }
        _ if !works(&mut b, name) => figure(&mut b, name),
        _ => {}
    }
    let mut built = b.finish();
    for (_, _, shades) in &mut built {
        *shades &= casts(name);
    }
    built
}

/// The pieces of the lamps that move by themselves. Those that are stretched are a metre long; the
/// lamps have their flame at the origin.
fn works(b: &mut Bench, name: &str) -> bool {
    let p = b.palette;
    match name {
        "clockwork" => {
            b.block(
                p.boards,
                v(-0.18, 0.0, -0.14),
                v(0.18, 0.08, 0.14),
                0.01,
                82,
            );
            b.block(
                p.timber,
                v(-0.15, 0.08, -0.12),
                v(0.15, 0.94, 0.12),
                0.01,
                83,
            );
            b.block(
                p.boards,
                v(-0.18, 0.94, -0.14),
                v(0.18, 1.0, 0.14),
                0.01,
                84,
            );
            // The dial about the key.
            b.of(p.brass, true)
                .bar(v(0.0, 0.72, 0.11), v(0.0, 0.72, 0.135), (0.12, 0.12), 24);
        }
        "clockwork.key" => {
            let of = b.of(p.iron, true);
            of.bar(v(0.0, 0.0, -0.04), v(0.0, 0.0, 0.05), (0.014, 0.014), 8);
            of.bar(v(-0.11, 0.0, 0.05), v(0.11, 0.0, 0.05), (0.022, 0.022), 8);
            for x in [-0.09, 0.09] {
                of.bar(v(x, -0.03, 0.05), v(x, 0.03, 0.05), (0.03, 0.03), 8);
            }
        }
        "rail.bar" => {
            b.of(p.iron, true)
                .bar(Vec3::ZERO, Vec3::X, (0.022, 0.022), 10);
        }
        "rail.hanger" | "hoist.guide" | "hoist.cord" => {
            let thick = match name {
                "hoist.cord" => 0.006,
                "rail.hanger" => 0.020,
                _ => 0.010,
            };
            b.of(p.iron, true)
                .bar(Vec3::ZERO, Vec3::Y, (thick, thick), 6);
        }
        "rail.stop" => b.block(
            p.brass,
            v(-0.03, -0.06, -0.045),
            v(0.03, 0.05, 0.045),
            0.006,
            85,
        ),
        "hoist.stop" => b.block(
            p.brass,
            v(-0.05, -0.02, -0.05),
            v(0.05, 0.02, 0.05),
            0.006,
            86,
        ),
        "trolley.lamp" => {
            shade(b);
            b.block(
                p.brass,
                v(-0.12, 0.15, -0.035),
                v(0.12, 0.19, 0.035),
                0.006,
                87,
            );
            for x in [-0.08, 0.08] {
                b.of(p.iron, true)
                    .bar(v(x, 0.21, -0.03), v(x, 0.21, 0.03), (0.045, 0.045), 14);
            }
        }
        "hoist.lamp" | "pendulum.lamp" => shade(b),
        "hoist.pulley" => {
            b.block(p.iron, v(-0.08, -0.06, -0.05), v(0.5, 0.0, 0.05), 0.006, 88);
            for x in [0.0, 0.42] {
                b.of(p.brass, true)
                    .bar(v(x, -0.1, -0.02), v(x, -0.1, 0.02), (0.08, 0.08), 18);
            }
        }
        "hoist.weight" => b.turned(
            p.iron,
            Vec3::ZERO,
            &[(0.05, -0.26), (0.075, -0.24), (0.075, -0.06), (0.02, 0.0)],
            14,
        ),
        "pendulum.pivot" => {
            b.block(p.iron, v(-0.07, 0.02, -0.07), v(0.07, 0.2, 0.07), 0.008, 89);
            b.of(p.brass, true)
                .bar(v(0.0, 0.0, -0.09), v(0.0, 0.0, 0.09), (0.03, 0.03), 12);
        }
        "beam" => b.block(p.boards, v(0.0, 0.0, -0.07), v(1.0, 0.18, 0.07), 0.006, 97),
        "cart" => {
            b.block(
                p.timber,
                v(-0.75, 0.19, -0.55),
                v(0.75, 0.24, 0.55),
                0.006,
                98,
            );
            for z in [-0.55, 0.48] {
                b.block(
                    p.boards,
                    v(-0.75, 0.075, z),
                    v(0.75, 0.19, z + 0.07),
                    0.006,
                    99,
                );
            }
            for (x, z) in [(-0.48, -0.36), (0.48, -0.36), (-0.48, 0.36), (0.48, 0.36)] {
                b.of(p.iron, true).bar(
                    v(x, 0.095, z - 0.03),
                    v(x, 0.095, z + 0.03),
                    (0.094, 0.094),
                    18,
                );
            }
        }
        "track.bar" => {
            for z in [-0.36, 0.36] {
                b.block(
                    p.iron,
                    v(0.0, 0.012, z - 0.02),
                    v(1.0, 0.04, z + 0.02),
                    0.002,
                    100,
                );
            }
        }
        "track.sleeper" => {
            b.block(
                p.boards,
                v(-0.065, 0.0, -0.5),
                v(0.065, 0.016, 0.5),
                0.003,
                101,
            );
        }
        "track.stop" => {
            b.block(
                p.boards,
                v(-0.16, 0.0, -0.44),
                v(-0.08, 0.13, 0.44),
                0.006,
                102,
            );
            b.of(p.brass, true)
                .bar(v(-0.09, 0.105, 0.0), v(0.0, 0.105, 0.0), (0.05, 0.05), 14);
        }
        "cradle" => {
            b.block(
                p.timber,
                v(-0.75, 0.05, -0.55),
                v(0.75, 0.10, 0.55),
                0.006,
                103,
            );
            for x in [-0.67, 0.57] {
                b.block(
                    p.boards,
                    v(x, 0.0, -0.55),
                    v(x + 0.1, 0.05, 0.55),
                    0.006,
                    104,
                );
            }
        }
        "cradle.frame" => {
            for z in [-0.605, 0.555] {
                b.block(
                    p.boards,
                    v(-0.8, 0.0, z),
                    v(0.8, 0.15, z + 0.05),
                    0.006,
                    105,
                );
            }
            for x in [-0.655, 0.655] {
                b.of(p.timber, true)
                    .bar(v(x, 0.03, -0.6), v(x, 0.03, 0.6), (0.042, 0.042), 12);
            }
        }
        "cradle.rope" => b
            .of(p.oak, true)
            .bar(Vec3::ZERO, Vec3::Y, (0.014, 0.014), 8),
        "table" => {
            b.turned(
                p.iron,
                Vec3::ZERO,
                &[(0.0, 0.0), (0.62, 0.0), (0.62, 0.14), (0.0, 0.14)],
                40,
            );
            b.turned(
                p.timber,
                Vec3::ZERO,
                &[
                    (0.6, 0.14),
                    (0.72, 0.15),
                    (0.72, 0.235),
                    (0.71, 0.24),
                    (0.0, 0.24),
                ],
                48,
            );
            b.block(
                p.brass,
                v(-0.03, 0.236, 0.5),
                v(0.03, 0.244, 0.71),
                0.002,
                106,
            );
        }
        "table.base" => {
            b.turned(
                p.iron,
                Vec3::ZERO,
                &[(0.76, 0.0), (0.76, 0.012), (0.98, 0.012), (0.99, 0.0)],
                48,
            );
            for i in 0..8_u8 {
                let place = Mat4::from_rotation_y(f32::from(i) * std::f32::consts::FRAC_PI_4)
                    * Mat4::from_translation(v(0.0, 0.015, 0.89));
                let half = v(if i == 0 { 0.03 } else { 0.016 }, 0.005, 0.07);
                b.of(p.brass, false).block(place, half, 0.002, 0.0, 107);
            }
        }
        "pendulum.rod" => {
            b.of(p.iron, true)
                .bar(Vec3::ZERO, Vec3::NEG_Y, (0.013, 0.013), 8);
        }
        "lantern.housing" => {
            // Open towards +Z.
            for x in [-0.15, 0.13] {
                b.block(
                    p.iron,
                    v(x, -0.18, -0.15),
                    v(x + 0.02, 0.18, 0.15),
                    0.004,
                    93,
                );
            }
            b.block(
                p.iron,
                v(-0.15, -0.18, -0.15),
                v(0.15, 0.18, -0.13),
                0.004,
                94,
            );
            b.block(
                p.brass,
                v(-0.17, -0.21, -0.17),
                v(0.17, -0.18, 0.17),
                0.006,
                95,
            );
            b.block(
                p.brass,
                v(-0.17, 0.18, -0.17),
                v(0.17, 0.21, 0.17),
                0.006,
                96,
            );
            b.turned(
                p.brass,
                Vec3::ZERO,
                &[(0.13, 0.21), (0.05, 0.26), (0.02, 0.29)],
                16,
            );
            b.bulb(Vec3::ZERO, 0.05);
        }
        _ => return false,
    }
    true
}

/// A flame under a brass shade.
fn shade(b: &mut Bench) {
    let p = b.palette;
    b.bulb(Vec3::ZERO, 0.06);
    b.of(p.brass, false).turned(
        Mat4::IDENTITY,
        &[(0.17, 0.02), (0.15, 0.08), (0.07, 0.15), (0.03, 0.17)],
        1.0,
        18,
    );
}

/// A lamp on its foot, the bulb at `height`.
fn lamp_stand(b: &mut Bench, height: f32) {
    let p = b.palette;
    b.turned(
        p.iron,
        Vec3::ZERO,
        &[
            (0.21, 0.0),
            (0.21, 0.025),
            (0.06, 0.06),
            (0.022, 0.1),
            (0.018, height - 0.12),
        ],
        20,
    );
    b.of(p.brass, false).turned(
        Mat4::from_translation(Vec3::Y * (height - 0.12)),
        &[(0.02, 0.0), (0.055, 0.02), (0.05, 0.07)],
        1.0,
        14,
    );
    b.bulb(Vec3::Y * height, 0.06);
}

/// The lay figure's parts, each about its joint.
fn figure(b: &mut Bench, name: &str) {
    let p = b.palette;
    let Some(part) = Part::ALL.into_iter().find(|part| part.name() == name) else {
        // Something the kit has no name for shows as a bright block, not as nothing.
        b.block(p.mark, v(-0.2, 0.0, -0.2), v(0.2, 0.4, 0.2), 0.01, 0);
        return;
    };
    let ball = |y: f32, r: f32| {
        [
            (0.0, y - r),
            (r * 0.7, y - r * 0.7),
            (r, y),
            (r * 0.7, y + r * 0.7),
            (0.0, y + r),
        ]
    };
    let mut turned = |material, profile: &[(f32, f32)], squash: f32| {
        b.of(material, true)
            .turned(Mat4::IDENTITY, profile, squash, 16);
    };
    match part {
        Part::Hips => turned(
            p.oak,
            &[
                (0.0, -0.07),
                (0.075, -0.05),
                (0.115, 0.01),
                (0.10, 0.06),
                (0.06, 0.09),
                (0.05, 0.11),
            ],
            0.72,
        ),
        Part::Chest => turned(
            p.oak,
            &[
                (0.045, 0.09),
                (0.085, 0.12),
                (0.115, 0.22),
                (0.145, 0.32),
                (0.13, 0.375),
                (0.05, 0.40),
                (0.035, 0.43),
            ],
            0.66,
        ),
        Part::Head => {
            turned(
                p.oak,
                &[
                    (0.032, -0.02),
                    (0.032, 0.03),
                    (0.05, 0.035),
                    (0.085, 0.08),
                    (0.092, 0.13),
                    (0.075, 0.19),
                    (0.0, 0.225),
                ],
                0.95,
            );
        }
        Part::Hat => {
            // A wide brim, tipped, and a dented crown.
            let tip = Mat4::from_translation(v(0.0, 0.17, 0.0)) * Mat4::from_rotation_x(0.10);
            b.of(p.felt, true).turned(
                tip,
                &[(0.225, 0.0), (0.23, 0.008), (0.225, 0.016), (0.115, 0.022)],
                1.0,
                26,
            );
            b.of(p.felt, true).turned(
                tip,
                &[
                    (0.112, 0.01),
                    (0.108, 0.10),
                    (0.085, 0.175),
                    (0.05, 0.185),
                    (0.0, 0.17),
                ],
                0.9,
                22,
            );
            b.of(p.boards, true)
                .turned(tip, &[(0.115, 0.02), (0.113, 0.055)], 0.92, 22);
        }
        Part::Scarf => {
            turned(
                p.wool,
                &[
                    (0.05, -0.055),
                    (0.088, -0.04),
                    (0.095, -0.005),
                    (0.075, 0.03),
                    (0.045, 0.035),
                ],
                0.95,
            );
        }
        Part::Tail => {
            let of = b.of(p.wool, true);
            of.block(
                Mat4::from_translation(v(0.0, -0.13, 0.0)),
                v(0.042, 0.14, 0.012),
                0.01,
                0.0,
                90,
            );
            of.block(
                Mat4::from_translation(v(0.01, -0.36, -0.02))
                    * Mat4::from_quat(Quat::from_rotation_x(0.16)),
                v(0.05, 0.11, 0.012),
                0.01,
                0.0,
                91,
            );
        }
        Part::Arm => {
            turned(p.oak, &ball(0.0, 0.045), 1.0);
            turned(
                p.oak,
                &[(0.025, -0.20), (0.034, -0.14), (0.04, -0.07), (0.03, -0.03)],
                1.0,
            );
        }
        Part::Forearm => {
            turned(p.oak, &ball(0.0, 0.034), 1.0);
            turned(
                p.oak,
                &[
                    (0.02, -0.18),
                    (0.028, -0.10),
                    (0.032, -0.05),
                    (0.022, -0.02),
                ],
                1.0,
            );
            turned(
                p.oak,
                &[
                    (0.0, -0.265),
                    (0.026, -0.245),
                    (0.034, -0.215),
                    (0.02, -0.18),
                ],
                0.6,
            );
        }
        Part::Thigh => {
            turned(p.oak, &ball(0.0, 0.056), 1.0);
            turned(
                p.oak,
                &[
                    (0.034, -0.30),
                    (0.048, -0.20),
                    (0.06, -0.09),
                    (0.045, -0.03),
                ],
                1.0,
            );
        }
        Part::Shin => {
            turned(p.oak, &ball(0.0, 0.045), 1.0);
            turned(
                p.oak,
                &[
                    (0.026, -0.315),
                    (0.035, -0.20),
                    (0.046, -0.10),
                    (0.034, -0.03),
                ],
                1.0,
            );
            // The foot, its sole as far down as the leg is long.
            let foot = Mat4::from_translation(v(0.0, -0.34, 0.045));
            b.of(p.boards, true)
                .block(foot, v(0.045, 0.03, 0.105), 0.022, 0.0, 92);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stand-ins have to be as large as what the simulation says collides and casts.
    #[test]
    fn stand_ins_are_the_size_the_simulation_says() {
        let mut world = World::mirrored();
        let palette = Palette::new(&mut world);
        for name in shade_sim::props::names() {
            let prop = shade_sim::props::prop(name).unwrap();
            // What carries a cast is drawn by the piece that moves.
            let (name, hulls) = match &prop.deck {
                Some(deck) => {
                    let piece = match name {
                        "carrier.cart" => "cart",
                        "carrier.table" => "table",
                        _ => "cradle",
                    };
                    (piece, &deck.casts)
                }
                None => (name, &prop.casts),
            };
            if hulls.is_empty() {
                continue;
            }
            let corners = || hulls.iter().flatten().map(|&p| crate::stage::vec3(p));
            let (low, high) =
                corners().fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(p), h.max(p)));
            let built = standin(&palette, name);
            let points = || built.iter().flat_map(|(mesh, ..)| &mesh.positions).copied();
            let (a, b) = points().fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(p), h.max(p)));
            assert!(
                a.distance(low) < 0.06 && b.distance(high) < 0.06,
                "{name}: {a}..{b}, not {low}..{high}"
            );
        }
    }
}
