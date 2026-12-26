//! What stands in the room, as render-engine instances: floors, walls, things, lamps and the
//! figure. It only reads the simulation. Plastered walls show what [`crate::painter`] painted;
//! everything else is lit by the engine from the same lamps.

use crate::figure::Figure;
use crate::kit::{Kit, Layer, Placed, unlit};
use crate::painter::{BRIGHTEST, Canvas, Shine, grain};
use crate::release::Release;
use crate::shape::Shaper;
use crate::works::{self, Part};
use render_engine::glam::{Mat3, Mat4, Quat, Vec3};
use render_engine::material::{Sampler, StandardMaterial, TextureData};
use render_engine::mesh::MeshData;
use render_engine::scene::{LightShadows, PointLight, SpotLight};
use render_engine::wgpu;
use render_engine::world::{
    Appearance, Instance, InstanceId, MaterialId, MeshId, ShadowCasting, TextureId, World,
};
use shade_sim::math::{P3, p3};
use shade_sim::room::{Fitting, Room, Side, Thing};
use shade_sim::shadow::{Source, Wall};
use shade_sim::{Game, scene};

#[allow(clippy::cast_possible_truncation)]
pub fn vec3(p: P3) -> Vec3 {
    Vec3::new(p.x as f32, p.y as f32, p.z as f32)
}

fn instance(mesh: MeshId, material: MaterialId, place: Mat4) -> Instance {
    Instance {
        mesh,
        material,
        world_from_local: place,
        skin: None,
        shadow: ShadowCasting::ALL,
        appearance: Appearance::DEFAULT,
        previous_world_from_local: None,
    }
}

/// An instance and how it was last shown.
struct Drawn {
    id: InstanceId,
    instance: Instance,
}

impl Drawn {
    fn new(world: &mut World, instance: Instance) -> Self {
        Self {
            id: world.add_instance(instance),
            instance,
        }
    }

    fn of(world: &mut World, layer: Layer, place: Mat4) -> Self {
        let mut shown = instance(layer.mesh, layer.material, place);
        if !layer.casts {
            shown.shadow = ShadowCasting::NONE;
        }
        Self::new(world, shown)
    }

    /// Tells the world only of real changes.
    fn set(&mut self, world: &mut World, place: Mat4, fade: f32) {
        let mut next = self.instance;
        next.world_from_local = place;
        next.appearance.fade = fade;
        if self.instance != next {
            self.instance = next;
            world.set_instance(self.id, next);
        }
    }
}

/// A wall as it is seen: only from the side of its normal.
struct Pane {
    drawn: Vec<Drawn>,
    origin: Vec3,
    normal: Vec3,
}

/// A plastered wall's picture.
struct Fresco {
    canvas: Canvas,
    texture: TextureId,
    material: MaterialId,
}

/// A thing's layers, in the order of the game's things.
struct Shown {
    layers: Vec<Drawn>,
    /// A rail lamp's head, a window's leaves.
    moving: Vec<Drawn>,
    /// Which part of a lamp that moves by itself each layer is.
    parts: Vec<Part>,
}

/// See the module.
pub struct Stage {
    pub kit: Kit,
    grain: Vec<f32>,
    /// Meshes made for this room alone.
    meshes: Vec<MeshId>,
    solids: Vec<Drawn>,
    panes: Vec<Pane>,
    frescoes: Vec<Fresco>,
    things: Vec<Shown>,
    figure: Vec<Drawn>,
    shadow: Vec<Drawn>,
    /// Where the figure would be on the wall if it stepped in now.
    ghost: Vec<Drawn>,
    /// The game's revision that is painted, and which moment before it.
    painted: Option<(u64, u64)>,
}

/// The plaster tile's side in texels.
const TILE: usize = 512;
/// What is left of the things while the player looks at the wall from before them.
const GHOST: f32 = 0.0;

/// A lamp's colour by its kind.
fn color(thing: &Thing) -> Vec3 {
    match thing.kind.as_str() {
        "lamp.window" => Vec3::new(0.62, 0.80, 1.08),
        "lamp.lantern" => Vec3::new(1.06, 0.74, 0.42),
        "lamp.mast" | "lamp.rail" | "lamp.trolley" | "lamp.hoist" => Vec3::new(1.02, 0.88, 0.66),
        _ => Vec3::new(1.05, 0.82, 0.54),
    }
}

/// How the lights of the room shine on plaster `late` ticks from now, in the simulation's order.
pub fn shines(things: &[Thing], late: f64) -> Vec<Shine> {
    let (of, lights) = scene::lights_at(things, late);
    of.iter()
        .zip(&lights)
        .map(|(&i, light)| Shine {
            source: light.source,
            color: color(&things[i]),
        })
        .collect()
}

/// The engine's lights `late` ticks from now: what they do to everything but plaster.
pub fn lamps(things: &[Thing], late: f64) -> (Vec<PointLight>, Vec<SpotLight>) {
    let (of, lights) = scene::lights_at(things, late);
    let (mut points, mut spots) = (Vec::new(), Vec::new());
    for (&i, light) in of.iter().zip(&lights) {
        let Source::Point(at) = light.source else {
            continue;
        };
        let (position, tint) = (vec3(at), color(&things[i]));
        if let Some(opening) = &light.aperture {
            let middle = opening.iter().map(|&p| vec3(p)).sum::<Vec3>() / 4.0;
            let direction = (middle - position).normalize_or(Vec3::NEG_Z);
            let widest = opening
                .iter()
                .map(|&p| (vec3(p) - position).angle_between(direction))
                .fold(0.0, f32::max);
            spots.push(SpotLight {
                position,
                direction,
                color: tint,
                intensity: 160_000.0,
                range: 40.0,
                radius: 0.04,
                inner_angle: widest + 0.04,
                outer_angle: widest + 0.08,
                shadows: Some(LightShadows::SPOT),
            });
        } else {
            points.push(PointLight {
                position,
                color: tint,
                intensity: 34_000.0,
                range: 26.0,
                radius: 0.05,
                shadows: Some(LightShadows::POINT),
            });
        }
    }
    (points, spots)
}

impl Stage {
    pub fn new(world: &mut World) -> Self {
        Self {
            kit: Kit::new(world),
            grain: grain(TILE),
            meshes: Vec::new(),
            solids: Vec::new(),
            panes: Vec::new(),
            frescoes: Vec::new(),
            things: Vec::new(),
            figure: Vec::new(),
            shadow: Vec::new(),
            ghost: Vec::new(),
            painted: None,
        }
    }

    fn clear(&mut self, world: &mut World) {
        let things = self
            .things
            .drain(..)
            .flat_map(|t| t.layers.into_iter().chain(t.moving));
        let panes = self.panes.drain(..).flat_map(|pane| pane.drawn);
        for drawn in self
            .solids
            .drain(..)
            .chain(panes)
            .chain(things)
            .chain(self.figure.drain(..))
            .chain(self.shadow.drain(..))
            .chain(self.ghost.drain(..))
        {
            world.remove_instance(drawn.id);
        }
        for fresco in self.frescoes.drain(..) {
            world.remove_material(fresco.material);
            world.remove_texture(fresco.texture);
        }
        for mesh in self.meshes.drain(..) {
            world.remove_mesh(mesh);
        }
        self.painted = None;
    }

    fn mesh(&mut self, world: &mut World, shaper: Shaper) -> MeshId {
        self.keep(world, &shaper.finish())
    }

    fn keep(&mut self, world: &mut World, mesh: &MeshData) -> MeshId {
        let id = world.add_mesh(mesh);
        self.meshes.push(id);
        id
    }

    /// Pieces of the kit in one mesh with the kit's material, or what is built in code instead.
    fn fitted(
        &mut self,
        world: &mut World,
        pieces: &[Placed],
        own: (Shaper, MaterialId),
    ) -> (MeshId, MaterialId) {
        match (self.kit.joined(pieces), self.kit.surface) {
            (Some(mesh), Some(surface)) => (self.keep(world, &mesh), surface),
            _ => (self.mesh(world, own.0), own.1),
        }
    }

    /// Takes the kit's models and builds the room again with them.
    pub fn stock(&mut self, world: &mut World, release: Release, game: &Game) {
        self.clear(world);
        self.kit.stock(world, release);
        self.begin(world, game);
    }

    /// Builds `game`'s room.
    pub fn begin(&mut self, world: &mut World, game: &Game) {
        self.clear(world);
        let room = game.room();
        self.floors(world, room);
        for (side, wall) in [Side::Back, Side::Left, Side::Right].map(|s| (s, room.wall(s))) {
            let window = game.things().iter().find_map(|thing| match &thing.fitting {
                Some(Fitting::Window { opening, .. }) => {
                    let on = opening.iter().all(|&p| wall.foot(p).1.abs() < 1e-6);
                    on.then_some(*opening)
                }
                _ => None,
            });
            if room.plaster.contains(&side) {
                self.plaster(world, &wall);
            } else {
                self.plain_wall(world, &wall, window);
            }
        }
        self.door(world, room);
        self.dress(world, room);
        for i in 0..game.things().len() {
            let shown = self.thing(world, room, game.things(), i);
            self.things.push(shown);
        }
        let parts = Figure::default().parts();
        for (part, _) in parts {
            for layer in self.kit.look(world, part.name()) {
                self.figure.push(Drawn::of(world, layer, Mat4::IDENTITY));
                let flat = Layer {
                    material: self.kit.palette.black,
                    casts: false,
                    ..layer
                };
                self.shadow.push(Drawn::of(world, flat, Mat4::IDENTITY));
                self.ghost.push(Drawn::of(world, flat, Mat4::IDENTITY));
            }
        }
    }

    fn floors(&mut self, world: &mut World, room: &Room) {
        for solid in &room.solids {
            let (from, to) = (vec3(solid.from), vec3(solid.to));
            let size = to - from;
            let mut top = Shaper::new(1.0);
            let mut body = Shaper::new(1.0);
            let ledge = solid.look != "floor";
            // Boards run along the longer side; each is a little lower or higher than the next.
            let along_x = size.x >= size.z;
            let (long, wide) = if along_x {
                (size.x, size.z)
            } else {
                (size.z, size.x)
            };
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let boards = (wide / 0.24).round().max(1.0) as u32;
            #[allow(clippy::cast_precision_loss)]
            let breadth = wide / boards as f32;
            let thick = 0.05;
            for i in 0..boards {
                #[allow(clippy::cast_precision_loss)]
                let off = (i as f32 + 0.5) * breadth;
                let sink = f32::from(u8::from(i % 3 == 1)) * 0.003;
                let half = if along_x {
                    Vec3::new(long / 2.0, thick / 2.0, breadth / 2.0 - 0.002)
                } else {
                    Vec3::new(breadth / 2.0 - 0.002, thick / 2.0, long / 2.0)
                };
                let middle = if along_x {
                    Vec3::new(from.x + long / 2.0, to.y - thick / 2.0 - sink, from.z + off)
                } else {
                    Vec3::new(from.x + off, to.y - thick / 2.0 - sink, from.z + long / 2.0)
                };
                top.block(Mat4::from_translation(middle), half, 0.004, 0.0, i + 7);
            }
            let under = Vec3::new(to.x, to.y - thick - 0.002, to.z);
            let half = (under - from) / 2.0;
            body.block(
                Mat4::from_translation((under + from) / 2.0),
                half,
                0.004,
                0.0,
                3,
            );
            let palette = &self.kit.palette;
            let (over, below) = if ledge {
                (palette.timber, palette.boards)
            } else {
                (palette.boards, palette.brick)
            };
            let mesh = self.mesh(world, body);
            self.solids
                .push(Drawn::new(world, instance(mesh, below, Mat4::IDENTITY)));
            // The kit's boards lie along X; where they run the other way, they are turned.
            let pieces = floorboards(long, wide, boards);
            let laid = self.kit.surface.is_some();
            let (mesh, material) = self.fitted(world, &pieces, (top, over));
            let place = if !laid {
                Mat4::IDENTITY
            } else if along_x {
                Mat4::from_translation(Vec3::new(from.x, to.y, from.z))
            } else {
                Mat4::from_translation(Vec3::new(from.x, to.y, to.z))
                    * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2)
            };
            self.solids
                .push(Drawn::new(world, instance(mesh, material, place)));
        }
    }

    /// Brackets under the ledges, and what hangs on the bricks: only looks, and nothing that could
    /// be taken for ground, so it keeps off the plaster and out of the way.
    #[allow(clippy::cast_possible_truncation)]
    fn dress(&mut self, world: &mut World, room: &Room) {
        let Some(surface) = self.kit.surface else {
            return;
        };
        let sides = [Side::Back, Side::Left, Side::Right].map(|side| (side, room.wall(side)));
        let bracket = self.kit.joined(&[("ledge.bracket", Vec3::ONE, Vec3::ZERO)]);
        let bracket = bracket.map(|mesh| self.keep(world, &mesh));
        for (side, wall) in &sides {
            let mut hung: Vec<(MeshId, Mat4)> = Vec::new();
            let place = |u: f32, v: f32| {
                let at = wall.point(shade_sim::math::p2(f64::from(u), f64::from(v)), 0.0);
                Mat4::from_cols(
                    vec3(wall.right).extend(0.0),
                    Vec3::Y.extend(0.0),
                    vec3(wall.normal).extend(0.0),
                    vec3(at).extend(1.0),
                )
            };
            // What a ledge covers of this wall: from, to, its underside and its top.
            let covers = room.solids.iter().filter_map(|solid| {
                let corners = [solid.from, solid.to].map(|p| wall.foot(p));
                let near = corners[0].1.min(corners[1].1);
                let (a, b) = (corners[0].0.u as f32, corners[1].0.u as f32);
                (solid.look != "floor" && near < 0.05).then_some((
                    a.min(b),
                    a.max(b),
                    solid.from.y as f32,
                    solid.to.y as f32,
                ))
            });
            let covers: Vec<_> = covers.collect();
            if room.plaster.contains(side) {
                continue;
            }
            for &(from, to, under, _) in &covers {
                // High enough to walk beneath.
                if let (Some(bracket), true) = (bracket, under > 1.95 && to - from > 0.6) {
                    hung.extend([from + 0.2, to - 0.2].map(|u| (bracket, place(u, under))));
                }
            }
            let door = (*side == room.door).then(|| {
                let (a, b) = (wall.foot(room.goal.0).0.u, wall.foot(room.goal.1).0.u);
                (a.min(b) as f32 - 0.5, a.max(b) as f32 + 0.5)
            });
            let window = room.things.iter().find_map(|thing| match &thing.fitting {
                Some(Fitting::Window { opening, .. }) if wall.foot(opening[0]).1.abs() < 1e-6 => {
                    let (a, b) = (wall.foot(opening[0]).0.u, wall.foot(opening[2]).0.u);
                    Some((a.min(b) as f32 - 0.8, a.max(b) as f32 + 0.8))
                }
                _ => None,
            });
            let long = wall.to.u as f32;
            let mut next = 1.3;
            for (i, name) in ["dress.tools", "dress.shelf", "dress.mask"]
                .iter()
                .enumerate()
            {
                let height = [1.65, 1.55, 1.85][i];
                let mut spots = (0..20_u8).map(|step| next + 0.25 * f32::from(step));
                let free = spots.find(|&u| {
                    let clear = |span: &(f32, f32)| u + 0.6 < span.0 || u - 0.6 > span.1;
                    u < long - 0.8
                        && door.iter().chain(&window).all(clear)
                        && covers.iter().all(|&(a, b, under, top)| {
                            clear(&(a, b)) || height + 0.7 < under || height - 0.4 > top
                        })
                });
                let Some(u) = free else { continue };
                next = u + 1.5;
                if let Some(mesh) = self.kit.joined(&[(*name, Vec3::ONE, Vec3::ZERO)]) {
                    hung.push((self.keep(world, &mesh), place(u, height)));
                }
            }
            // It is seen when its wall is.
            let drawn = hung.into_iter().map(|(mesh, place)| {
                let mut shown = instance(mesh, surface, place);
                shown.shadow = ShadowCasting::NONE;
                Drawn::new(world, shown)
            });
            self.panes.push(Pane {
                drawn: drawn.collect(),
                origin: vec3(wall.origin),
                normal: vec3(wall.normal),
            });
        }
    }

    /// The cut through a wall, as in a model of a house: behind it, above it and at its open end.
    fn cut(&mut self, world: &mut World, wall: &Wall) -> Drawn {
        const THICK: f32 = 0.22;
        let mut shaper = Shaper::new(1.0);
        #[allow(clippy::cast_possible_truncation)]
        let (long, low, high) = (wall.to.u as f32, wall.from.v as f32, wall.to.v as f32);
        let (origin, right, normal) = (vec3(wall.origin), vec3(wall.right), vec3(wall.normal));
        let place = Mat4::from_cols(
            right.extend(0.0),
            Vec3::Y.extend(0.0),
            normal.extend(0.0),
            origin.extend(1.0),
        );
        let middle = Vec3::new(
            long / 2.0,
            f32::midpoint(low, high) + THICK / 2.0,
            -THICK / 2.0 - 0.004,
        );
        let half = Vec3::new(long / 2.0, (high - low + THICK) / 2.0, THICK / 2.0);
        shaper.block(place * Mat4::from_translation(middle), half, 0.001, 0.0, 1);
        let mesh = self.mesh(world, shaper);
        let mut shown = instance(mesh, self.kit.palette.cut, Mat4::IDENTITY);
        shown.shadow = ShadowCasting::NONE;
        Drawn::new(world, shown)
    }

    fn plaster(&mut self, world: &mut World, wall: &Wall) {
        let canvas = Canvas::new(wall, &self.grain, TILE);
        #[allow(clippy::cast_possible_truncation)]
        let texture = world.add_texture(&TextureData {
            width: canvas.width as u32,
            height: canvas.height as u32,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            levels: vec![canvas.pixels.clone()],
            sampler: Sampler {
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                ..Sampler::default()
            },
        });
        let material = world.add_material(&StandardMaterial {
            base_color_texture: Some(texture),
            ..unlit([BRIGHTEST; 3])
        });
        let mut shaper = Shaper::new(1.0);
        #[allow(clippy::cast_possible_truncation)]
        let (wide, tall) = (
            (wall.to.u - wall.from.u) as f32,
            (wall.to.v - wall.from.v) as f32,
        );
        let at = vec3(wall.point(wall.from, 0.0));
        shaper.sheet(at, vec3(wall.right) * wide, Vec3::Y * tall, true);
        let mesh = self.mesh(world, shaper);
        let mut shown = instance(mesh, material, Mat4::IDENTITY);
        shown.shadow = ShadowCasting::NONE;
        let drawn = vec![Drawn::new(world, shown), self.cut(world, wall)];
        self.panes.push(Pane {
            drawn,
            origin: vec3(wall.origin),
            normal: vec3(wall.normal),
        });
        self.frescoes.push(Fresco {
            canvas,
            texture,
            material,
        });
    }

    /// A brick wall, with a hole where a window is.
    #[allow(clippy::cast_possible_truncation)]
    fn plain_wall(&mut self, world: &mut World, wall: &Wall, window: Option<[P3; 4]>) {
        let (long, low, high) = (wall.to.u as f32, wall.from.v as f32, wall.to.v as f32);
        let place = Mat4::from_cols(
            vec3(wall.right).extend(0.0),
            Vec3::Y.extend(0.0),
            vec3(wall.normal).extend(0.0),
            vec3(wall.origin).extend(1.0),
        );
        let hole = window.map(|corners| {
            let (a, b) = (wall.foot(corners[0]).0, wall.foot(corners[2]).0);
            (a.u as f32, a.v as f32, b.u as f32, b.v as f32)
        });
        let pieces = match hole {
            None => vec![(0.0, low, long, high)],
            Some((u0, v0, u1, v1)) => vec![
                (0.0, low, u0, high),
                (u1, low, long, high),
                (u0, low, u1, v0),
                (u0, v1, u1, high),
            ],
        };
        let mut shaper = Shaper::new(1.0);
        for &(u0, v0, u1, v1) in &pieces {
            let at = |u: f32, v: f32| place.transform_point3(Vec3::new(u, v, 0.0));
            // The bricks go on across the pieces: their place on the wall is their texture's.
            let mut piece = Shaper::new(1.0).offset(render_engine::glam::Vec2::new(u0, -v1));
            piece.sheet(
                at(u0, v0),
                vec3(wall.right) * (u1 - u0),
                Vec3::Y * (v1 - v0),
                false,
            );
            shaper.append(piece.unfinished(), Mat4::IDENTITY);
        }
        let mesh = self.mesh(world, shaper);
        let mut shown = instance(mesh, self.kit.palette.brick, Mat4::IDENTITY);
        shown.shadow = ShadowCasting::NONE;
        let mut drawn = vec![Drawn::new(world, shown)];
        if hole.is_none() {
            drawn.push(self.cut(world, wall));
        } else {
            // What keeps the moon out but for the opening: solid pieces that only cast.
            let mut slabs = Shaper::new(1.0);
            for &(u0, v0, u1, v1) in &pieces {
                let middle = Vec3::new(f32::midpoint(u0, u1), f32::midpoint(v0, v1), -0.06);
                let half = Vec3::new((u1 - u0) / 2.0, (v1 - v0) / 2.0, 0.05);
                slabs.block(place * Mat4::from_translation(middle), half, 0.0, 0.0, 1);
            }
            let slabs = self.mesh(world, slabs);
            let mut speck = Shaper::new(1.0);
            speck.block(Mat4::IDENTITY, Vec3::splat(1e-4), 0.0, 0.0, 1);
            let speck = self.mesh(world, speck);
            let mut caster = instance(speck, self.kit.palette.cut, Mat4::IDENTITY);
            caster.shadow = ShadowCasting::proxy(slabs);
            self.solids.push(Drawn::new(world, caster));
        }
        self.panes.push(Pane {
            drawn,
            origin: vec3(wall.origin),
            normal: vec3(wall.normal),
        });
    }

    /// The way out: a lit passage in a timber frame.
    fn door(&mut self, world: &mut World, room: &Room) {
        let wall = room.wall(room.door);
        let (a, b) = (wall.foot(room.goal.0).0, wall.foot(room.goal.1).0);
        #[allow(clippy::cast_possible_truncation)]
        let (middle, width, foot) = (
            ((a.u + b.u) / 2.0) as f32,
            ((b.u - a.u).abs() as f32 - 0.1).min(0.95),
            (a.v.min(b.v) + 0.2) as f32,
        );
        let place = Mat4::from_cols(
            vec3(wall.right).extend(0.0),
            Vec3::Y.extend(0.0),
            vec3(wall.normal).extend(0.0),
            vec3(wall.point(shade_sim::math::p2(f64::from(middle), f64::from(foot)), 0.0))
                .extend(1.0),
        );
        let (half, tall) = (width / 2.0, 1.85);
        let mut light = Shaper::new(1.0);
        light.sheet(
            Vec3::new(-half, 0.0, 0.012),
            Vec3::X * width,
            Vec3::Y * tall,
            false,
        );
        let mut frame = Shaper::new(1.0);
        for (from, to) in [
            (
                Vec3::new(-half - 0.09, 0.0, 0.0),
                Vec3::new(-half, tall, 0.07),
            ),
            (
                Vec3::new(half, 0.0, 0.0),
                Vec3::new(half + 0.09, tall, 0.07),
            ),
            (
                Vec3::new(-half - 0.12, tall, 0.0),
                Vec3::new(half + 0.12, tall + 0.11, 0.09),
            ),
        ] {
            let middle = Mat4::from_translation((from + to) / 2.0);
            frame.block(middle, (to - from) / 2.0, 0.008, 0.0, 5);
        }
        let (way, timber) = (self.kit.palette.way, self.kit.palette.timber);
        let light = self.mesh(world, light);
        let size = Vec3::new(width / 0.95, 1.0, 1.0);
        let (frame, wood) =
            self.fitted(world, &[("door.frame", size, Vec3::ZERO)], (frame, timber));
        let drawn = [(light, way), (frame, wood)]
            .map(|(mesh, material)| Drawn::new(world, instance(mesh, material, place)))
            .into();
        self.panes.push(Pane {
            drawn,
            origin: vec3(wall.origin),
            normal: vec3(wall.normal),
        });
    }

    fn thing(&mut self, world: &mut World, room: &Room, things: &[Thing], i: usize) -> Shown {
        let thing = &things[i];
        let place = works::matrix(&scene::pose(things, i, 0.0));
        let mut hang = |stage: &mut Self, name: &str, place: Mat4| -> Vec<Drawn> {
            let layers = stage.kit.look(world, name);
            layers
                .into_iter()
                .map(|layer| Drawn::of(world, layer, place))
                .collect()
        };
        if thing.motion.is_some() {
            #[allow(clippy::cast_possible_truncation)]
            let top = room.size.y as f32;
            let (mut layers, mut parts) = (Vec::new(), Vec::new());
            for (name, part) in works::parts(thing, top) {
                let shown = hang(self, name, part.place(thing, 0.0));
                parts.extend(shown.iter().map(|_| part));
                layers.extend(shown);
            }
            return Shown {
                layers,
                moving: Vec::new(),
                parts,
            };
        }
        match &thing.fitting {
            None => {
                let mut layers = hang(self, &thing.kind, place);
                if thing.swivel {
                    // The plate it is turned on, and the pin in its middle.
                    let mut plate = Shaper::new(1.0);
                    plate.bar(Vec3::ZERO, Vec3::Y * 0.035, (1.12, 1.08), 40);
                    plate.bar(Vec3::ZERO, Vec3::Y * 0.05, (0.09, 0.07), 12);
                    let iron = self.kit.palette.iron;
                    let table = [("turntable", Vec3::ONE, Vec3::ZERO)];
                    let (mesh, iron) = self.fitted(world, &table, (plate, iron));
                    let mut shown = instance(mesh, iron, place);
                    shown.shadow = ShadowCasting::NONE;
                    layers.push(Drawn::new(world, shown));
                }
                Shown {
                    layers,
                    moving: Vec::new(),
                    parts: Vec::new(),
                }
            }
            Some(Fitting::Rail {
                from,
                to,
                crank,
                at,
            }) => {
                let (from, to, crank) = (vec3(*from), vec3(*to), vec3(*crank));
                // The crank's box stands to the front, its wheel towards the room.
                let mut layers = hang(self, "crank", Mat4::from_translation(crank));
                let moving = hang(
                    self,
                    "lamp.head",
                    Mat4::from_translation(from.lerp(to, *at as f32)),
                );
                let mut bar = Shaper::new(1.0);
                let mut pieces: Vec<Placed> = Vec::new();
                // Where the kit's pieces are laid out: a rail's run along X from here.
                let mut layout = Mat4::IDENTITY;
                let along = (to - from).normalize_or(Vec3::Y);
                if along.y > 0.5 {
                    bar.bar(
                        Vec3::new(from.x, 0.0, from.z) - Vec3::Z * 0.1,
                        to + Vec3::Y * 0.3 - Vec3::Z * 0.1,
                        (0.025, 0.025),
                        10,
                    );
                    let foot = Vec3::new(from.x, 0.0, from.z - 0.1);
                    pieces.push(("lamp.pole", Vec3::ONE.with_y(to.y + 0.3), foot));
                } else {
                    let up = Vec3::Y * 0.17;
                    let long = from.distance(to);
                    layout = Mat4::from_translation(from + up)
                        * Mat4::from_rotation_y((-along.z).atan2(along.x));
                    let size = Vec3::ONE.with_x(long + 0.5);
                    pieces.push(("rail.bar", size, Vec3::X * -0.25));
                    bar.bar(
                        from + up - along * 0.25,
                        to + up + along * 0.25,
                        (0.022, 0.022),
                        10,
                    );
                    // Hung from above, where the ceiling would be.
                    #[allow(clippy::cast_possible_truncation)]
                    let top = room.size.y as f32;
                    for (end, at) in [(from, 0.0), (to, long)] {
                        let end = end + up;
                        bar.bar(end, Vec3::new(end.x, top, end.z), (0.020, 0.020), 8);
                        layers.extend(hang(self, "beam", works::beam(end.with_y(top))));
                        let high = Vec3::ONE.with_y((top - end.y).max(0.1));
                        pieces.push(("rail.hanger", high, Vec3::X * at));
                    }
                }
                let iron = self.kit.palette.iron;
                if self.kit.surface.is_none() {
                    layout = Mat4::IDENTITY;
                }
                let (mesh, iron) = self.fitted(world, &pieces, (bar, iron));
                let mut shown = instance(mesh, iron, layout);
                shown.shadow = ShadowCasting::NONE;
                layers.push(Drawn::new(world, shown));
                Shown {
                    layers,
                    moving,
                    parts: Vec::new(),
                }
            }
            Some(Fitting::Window {
                opening, handle, ..
            }) => self.window(world, room, opening, vec3(*handle)),
        }
    }

    /// A window: its frame, the sky in it, two leaves, and the handle that works them.
    fn window(&mut self, world: &mut World, room: &Room, opening: &[P3; 4], handle: Vec3) -> Shown {
        let sides = [Side::Back, Side::Left, Side::Right];
        let wall = sides
            .map(|side| room.wall(side))
            .into_iter()
            .find(|wall| wall.foot(opening[0]).1.abs() < 1e-6)
            .unwrap_or_else(|| room.wall(Side::Back));
        let [a, _, c, _] = opening.map(vec3);
        let (right, normal) = (vec3(wall.right), vec3(wall.normal));
        let (wide, tall) = ((c - a).dot(right), c.y - a.y);
        let place = Mat4::from_cols(
            right.extend(0.0),
            Vec3::Y.extend(0.0),
            normal.extend(0.0),
            a.extend(1.0),
        );
        let mut sky = Shaper::new(1.0);
        sky.sheet(
            Vec3::new(0.0, 0.0, -0.12),
            Vec3::X * wide,
            Vec3::Y * tall,
            false,
        );
        let mut own_frame = Shaper::new(1.0);
        for (from, to) in [
            (
                Vec3::new(-0.08, -0.08, -0.1),
                Vec3::new(0.0, tall + 0.08, 0.05),
            ),
            (
                Vec3::new(wide, -0.08, -0.1),
                Vec3::new(wide + 0.08, tall + 0.08, 0.05),
            ),
            (Vec3::new(0.0, -0.08, -0.1), Vec3::new(wide, 0.0, 0.08)),
            (
                Vec3::new(0.0, tall, -0.1),
                Vec3::new(wide, tall + 0.08, 0.05),
            ),
        ] {
            own_frame.block(
                Mat4::from_translation((from + to) / 2.0),
                (to - from) / 2.0,
                0.008,
                0.0,
                6,
            );
        }
        let mut leaf = Shaper::new(1.0);
        for i in 0..4_u8 {
            let slat = Vec3::new(wide / 4.0, (f32::from(i) + 0.5) * tall / 4.0, 0.0);
            leaf.block(
                Mat4::from_translation(slat),
                Vec3::new(wide / 4.0 - 0.004, tall / 8.0 - 0.006, 0.018),
                0.006,
                0.0,
                7 + u32::from(i),
            );
        }
        let mut own_pull = Shaper::new(1.0);
        own_pull.bar(handle, handle + Vec3::Y * 0.9, (0.03, 0.025), 10);
        own_pull.bar(
            handle + Vec3::Y * 0.9 - right * 0.14,
            handle + Vec3::Y * 0.9 + right * 0.14,
            (0.022, 0.022),
            8,
        );
        let (moon, timber, brass) = {
            let palette = &self.kit.palette;
            (palette.moon, palette.timber, palette.brass)
        };
        let size = Vec3::new(wide, tall, 1.0);
        let sky = (self.mesh(world, sky), moon);
        let frame = [("window.frame", size, Vec3::ZERO)];
        let frame = self.fitted(world, &frame, (own_frame, timber));
        let pull = [("window.pull", Vec3::ONE, handle)];
        let pull = self.fitted(world, &pull, (own_pull, brass));
        let leaf = self.fitted(world, &[("window.leaf", size, Vec3::ZERO)], (leaf, timber));
        let layers = [
            (sky, place, false),
            (frame, place, false),
            (pull, Mat4::IDENTITY, true),
        ]
        .map(|((mesh, material), place, casts)| {
            let layer = Layer {
                mesh,
                material,
                casts,
            };
            Drawn::of(world, layer, place)
        })
        .into();
        let leaf = Layer {
            mesh: leaf.0,
            material: leaf.1,
            casts: false,
        };
        let moving = [Drawn::of(world, leaf, place), Drawn::of(world, leaf, place)].into();
        Shown {
            layers,
            moving,
            parts: Vec::new(),
        }
    }

    /// Brings everything to where the game was `early` ticks ago, less than one: the lamps that move
    /// by themselves and the shadows they throw, both from that very moment. `share` is how far the
    /// view is in the wall, `eye` where it is seen from.
    #[allow(clippy::cast_possible_truncation)]
    pub fn show(&mut self, world: &mut World, game: &Game, early: f64, (share, eye): (f32, Vec3)) {
        // Walls seen from behind are not shown.
        for pane in &mut self.panes {
            let seen = (eye - pane.origin).dot(pane.normal) > 0.05;
            for drawn in &mut pane.drawn {
                let place = drawn.instance.world_from_local;
                drawn.set(world, place, f32::from(u8::from(seen)));
            }
        }
        let fade = 1.0 + (GHOST - 1.0) * (share * 1.6).clamp(0.0, 1.0);
        for (i, shown) in self.things.iter_mut().enumerate() {
            let thing = &game.things()[i];
            let place = works::matrix(&scene::pose(game.things(), i, -early));
            if thing.motion.is_some() {
                for (layer, part) in shown.layers.iter_mut().zip(&shown.parts) {
                    layer.set(world, part.place(thing, -early), fade);
                }
                continue;
            }
            match &thing.fitting {
                None => {
                    for layer in &mut shown.layers {
                        layer.set(world, place, fade);
                    }
                }
                Some(Fitting::Rail { from, to, at, .. }) => {
                    let head = Mat4::from_translation(vec3(from.lerp(*to, *at)));
                    for layer in &mut shown.moving {
                        layer.set(world, head, fade);
                    }
                    for layer in &mut shown.layers {
                        let place = layer.instance.world_from_local;
                        layer.set(world, place, fade);
                    }
                }
                Some(Fitting::Window { opening, open, .. }) => {
                    let frame = shown.layers[1].instance.world_from_local;
                    let wide = vec3(opening[2] - opening[0]).with_y(0.0).length();
                    let swing = if *open { 2.4 } else { 0.0 };
                    let left = frame
                        * Mat4::from_translation(Vec3::new(0.0, 0.0, 0.02))
                        * Mat4::from_rotation_y(-swing);
                    let right = frame
                        * Mat4::from_translation(Vec3::new(wide, 0.0, 0.02))
                        * Mat4::from_rotation_y(swing)
                        * Mat4::from_translation(Vec3::new(-wide / 2.0, 0.0, 0.0));
                    for (layer, place) in shown.moving.iter_mut().zip([left, right]) {
                        layer.set(world, place, fade);
                    }
                    for layer in &mut shown.layers {
                        let place = layer.instance.world_from_local;
                        layer.set(world, place, fade);
                    }
                }
            }
        }
        let runs = |thing: &Thing| {
            thing.slide.is_some() || thing.motion.is_some_and(|motion| motion.running)
        };
        let moving = game.things().iter().any(runs);
        let moment = (game.revision(), if moving { early.to_bits() } else { 0 });
        if self.painted != Some(moment) {
            self.painted = Some(moment);
            let before = moving.then(|| game.shadows_before(early));
            let shadows = before.as_deref().unwrap_or(game.shadows());
            let shines = shines(game.things(), if moving { -early } else { 0.0 });
            for (i, fresco) in self.frescoes.iter_mut().enumerate() {
                let canvas = &mut fresco.canvas;
                canvas.paint(&game.walls()[i], &shadows[i], &shines);
                let size = (canvas.width as u32, canvas.height as u32);
                world.write_texture(fresco.texture, (0, 0), size, &canvas.pixels);
            }
        }
    }

    /// Shows the figure at `at`, turned to `facing`; `flat` is how far it has gone into `wall`,
    /// where it is black and as thin as paint, and has its feet at `foot`.
    pub fn show_figure(
        &mut self,
        world: &mut World,
        figure: &Figure,
        (at, facing): (Vec3, Vec3),
        into: Option<(&Wall, Vec3, f32)>,
    ) {
        let yaw = facing.x.atan2(facing.z);
        let upright = Mat4::from_rotation_translation(Quat::from_rotation_y(yaw), at);
        let (place, black) = match into {
            None => (upright, 0.0),
            Some((wall, foot, share)) => {
                let normal = vec3(wall.normal);
                let s = share * share * (3.0 - 2.0 * share);
                let at = at.lerp(foot + normal * 0.012, s);
                (
                    pressed(at, normal, s, yaw),
                    ((s - 0.25) / 0.6).clamp(0.0, 1.0),
                )
            }
        };
        let mut shown = self.figure.iter_mut().zip(&mut self.shadow);
        for (part, joint) in figure.parts() {
            for _ in self.kit.look(world, part.name()) {
                let Some((wood, shadow)) = shown.next() else {
                    return;
                };
                let place = place * joint;
                // The one dissolves into the other: together they cover each pixel once.
                let whole = black <= 0.0;
                wood.set(world, place, 1.0 - black);
                shadow.set(
                    world,
                    place,
                    if whole {
                        0.0
                    } else if black >= 1.0 {
                        1.0
                    } else {
                        black - 1.0
                    },
                );
            }
        }
    }

    /// Shows faintly where on a wall the figure would come in: the wall and its feet there.
    pub fn show_ghost(&mut self, world: &mut World, figure: &Figure, at: Option<(&Wall, Vec3)>) {
        let place = at.map(|(wall, foot)| {
            let (normal, right) = (vec3(wall.normal), vec3(wall.right));
            pressed(foot + normal * 0.012, normal, 1.0, right.x.atan2(right.z))
        });
        let mut shown = self.ghost.iter_mut();
        for (part, joint) in figure.parts() {
            for _ in self.kit.look(world, part.name()) {
                let Some(drawn) = shown.next() else {
                    return;
                };
                match place {
                    Some(place) => drawn.set(world, place * joint, 0.3),
                    None => {
                        let place = drawn.instance.world_from_local;
                        drawn.set(world, place, 0.0);
                    }
                }
            }
        }
    }
}

/// The place of something at `at` that is turned by `yaw` and pressed against a wall with that
/// `normal`: not at all at 0, as thin as paint at 1.
fn pressed(at: Vec3, normal: Vec3, share: f32, yaw: f32) -> Mat4 {
    let less = -0.985 * share;
    let squeeze = Mat3::from_cols(
        Vec3::X + normal * (normal.x * less),
        Vec3::Y,
        Vec3::Z + normal * (normal.z * less),
    );
    Mat4::from_translation(at) * Mat4::from_mat3(squeeze) * Mat4::from_rotation_y(yaw)
}

/// The kit's boards for a floor `long` and `wide`, from its corner: rows of lengths no longer than
/// a board, the joints of one row beside the boards of the next.
fn floorboards(long: f32, wide: f32, rows: u32) -> Vec<Placed<'static>> {
    const NAMES: [&str; 4] = [
        "floor.board.0",
        "floor.board.1",
        "floor.board.2",
        "floor.board.3",
    ];
    let mut pieces = Vec::new();
    #[allow(clippy::cast_precision_loss)]
    let breadth = wide / rows as f32;
    for row in 0..rows {
        #[allow(clippy::cast_precision_loss)]
        let across = (row as f32 + 0.5) * breadth;
        // Every other row begins with a shorter board.
        let mut at = 0.0;
        let mut next = if row % 2 == 0 { 2.0 } else { 1.1 };
        let mut i = row as usize * 3;
        while at < long - 0.01 {
            // Not a stub at the end.
            let left = long - at;
            let length = if left < next + 0.4 { left } else { next };
            let size = Vec3::new(length / 2.0, 1.0, breadth / 0.24);
            let middle = Vec3::new(at + length / 2.0, 0.0, across);
            pieces.push((NAMES[i % 4], size, middle));
            at += length;
            next = 2.0;
            i += 1;
        }
    }
    pieces
}

/// The middle of what one takes hold of, for a mark above it.
#[allow(clippy::cast_possible_truncation)]
pub fn top_of(things: &[Thing], i: usize) -> Vec3 {
    let thing = &things[i];
    let grip = vec3(scene::grip(things, i));
    if thing.fitting.is_some() {
        return grip + Vec3::Y * 1.25;
    }
    let prop = thing.prop();
    let high = prop
        .boxes
        .iter()
        .map(|b| b.at.y + b.half.y)
        .fold(0.0, f64::max);
    let bulb = prop.light.map_or(0.0, |at| at.y + 0.1);
    grip + Vec3::Y * (high.max(bulb) + 0.22) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use shade_sim::{Forge, Level};

    /// Everything a room puts up goes with it, whatever its shape.
    #[test]
    fn rooms_of_every_level_can_follow_each_other() {
        let mut world = World::mirrored();
        let mut stage = Stage::new(&mut world);
        for level in [1, 5, 8, 3] {
            let game = Game::new(Forge::new(4, Level(level)).finish().room);
            stage.begin(&mut world, &game);
            stage.show(&mut world, &game, 0.0, (0.0, Vec3::new(4.0, 3.0, 20.0)));
            assert_eq!(stage.things.len(), game.things().len());
            assert_eq!(stage.frescoes.len(), game.walls().len());
            assert_eq!(stage.painted, Some((game.revision(), 0)));
        }
        stage.clear(&mut world);
        assert!(stage.solids.is_empty() && stage.panes.is_empty() && stage.meshes.is_empty());
    }
}
