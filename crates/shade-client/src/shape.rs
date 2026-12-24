//! Generated meshes: boards, beams, bars and turned pieces, with textures at the same scale
//! everywhere.

use render_engine::glam::{Mat4, Vec2, Vec3, Vec4};
use render_engine::mesh::MeshData;

/// A small repeatable random stream, for the looks alone.
#[derive(Clone, Copy, Debug)]
pub struct Dice(u32);

impl Dice {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995)
    }

    /// The next number in 0..1.
    pub fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9);
        let mut x = self.0;
        x = (x ^ (x >> 16)).wrapping_mul(0x21f0_aaad);
        x = (x ^ (x >> 15)).wrapping_mul(0x735a_2d97);
        #[allow(clippy::cast_precision_loss)]
        let unit = ((x ^ (x >> 15)) >> 8) as f32 / 16_777_216.0;
        unit
    }
}

/// Builds a mesh facet by facet.
pub struct Shaper {
    mesh: MeshData,
    /// Metres that one texture repeat covers.
    tile: f32,
    /// Where on the texture this mesh starts.
    offset: Vec2,
    color: Vec4,
}

impl Shaper {
    pub fn new(tile: f32) -> Self {
        Self {
            mesh: MeshData::default(),
            tile,
            offset: Vec2::ZERO,
            color: Vec4::ONE,
        }
    }

    pub fn offset(mut self, offset: Vec2) -> Self {
        self.offset = offset;
        self
    }

    pub fn finish(mut self) -> MeshData {
        self.mesh
            .generate_tangents()
            .expect("facets have texture coordinates");
        self.mesh
    }

    /// The mesh as it is, to be appended to another.
    pub fn unfinished(self) -> MeshData {
        self.mesh
    }

    fn vertex(&mut self, position: Vec3, normal: Vec3, uv: Vec2) -> u32 {
        let index = u32::try_from(self.mesh.positions.len()).expect("a small mesh");
        self.mesh.positions.push(position);
        self.mesh.normals.push(normal);
        self.mesh.uvs.push(uv / self.tile + self.offset);
        self.mesh.colors.push(self.color);
        index
    }

    /// A flat convex polygon facing away from `inside`; `grain` maps a point onto the texture's
    /// plane (metres).
    fn facet(&mut self, corners: &[Vec3], inside: Vec3, grain: impl Fn(Vec3, Vec3) -> Vec2) {
        for i in 1..corners.len() - 1 {
            let (a, mut b, mut c) = (corners[0], corners[i], corners[i + 1]);
            let mut normal = (b - a).cross(c - a);
            if normal.length_squared() < 1e-12 {
                continue;
            }
            if normal.dot(a - inside) < 0.0 {
                (b, c) = (c, b);
                normal = -normal;
            }
            let normal = normal.normalize();
            let indices = [a, b, c].map(|p| self.vertex(p, normal, grain(p, normal)));
            self.mesh.indices.extend(indices);
        }
    }

    /// A box with chamfered edges in `place`, each corner pulled in by up to `rough` of its half
    /// extents. The texture's V runs along the box's longest side.
    pub fn block(&mut self, place: Mat4, half: Vec3, bevel: f32, rough: f32, seed: u32) {
        let mut dice = Dice::new(seed);
        let sign = |bit: usize, axis: usize| if bit >> axis & 1 == 1 { 1.0 } else { -1.0 };
        let mut faces = [[Vec3::ZERO; 3]; 8];
        for (corner, points) in faces.iter_mut().enumerate() {
            let signs = Vec3::new(sign(corner, 0), sign(corner, 1), sign(corner, 2));
            let pull = Vec3::new(dice.next(), dice.next(), dice.next()) * rough;
            let at = signs * half * (Vec3::ONE - pull);
            // The corner's point on each of its three faces.
            for (axis, point) in points.iter_mut().enumerate() {
                let mut inset = signs * bevel;
                inset[axis] = 0.0;
                *point = at - inset;
            }
        }
        let longest = (0..3)
            .max_by(|&a, &b| half[a].total_cmp(&half[b]))
            .unwrap_or(0);
        let start = Vec2::new(dice.next(), dice.next()) * self.tile;
        let grain = move |p: Vec3, normal: Vec3| {
            let n = normal.abs();
            let facing = if n.x >= n.y && n.x >= n.z {
                0
            } else if n.y >= n.z {
                1
            } else {
                2
            };
            let v = if facing == longest {
                (longest + 1) % 3
            } else {
                longest
            };
            let u = 3 - facing - v;
            Vec2::new(p[u], p[v]) + start
        };
        let mut local = Self::new(self.tile).offset(self.offset);
        local.color = self.color;
        for axis in 0..3 {
            let (b, c) = ((axis + 1) % 3, (axis + 2) % 3);
            for side in [0, 1 << axis] {
                let ring = [0, 1 << b, 1 << b | 1 << c, 1 << c];
                local.facet(&ring.map(|r| faces[side | r][axis]), Vec3::ZERO, grain);
            }
            // The chamfers of the edges along `axis`.
            for r in [0, 1 << b, 1 << b | 1 << c, 1 << c] {
                let (from, to) = (faces[r], faces[r | 1 << axis]);
                local.facet(&[from[b], from[c], to[c], to[b]], Vec3::ZERO, grain);
            }
        }
        for points in &faces {
            local.facet(points, Vec3::ZERO, grain);
        }
        self.append(local.mesh, place);
    }

    /// A round bar from `a` to `b`, `from` and `to` thick (radii), its ends closed.
    pub fn bar(&mut self, a: Vec3, b: Vec3, (from, to): (f32, f32), sides: u32) {
        let along = (b - a).normalize_or(Vec3::Y);
        let across = along.any_orthonormal_vector();
        let other = along.cross(across);
        let length = (b - a).length();
        #[allow(clippy::cast_precision_loss)]
        let around = |i: u32| {
            let turn = i as f32 / sides as f32;
            let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
            (turn, across * cos + other * sin)
        };
        let slope = along * ((from - to) / length.max(1e-3));
        for i in 0..sides {
            let ((t0, n0), (t1, n1)) = (around(i), around(i + 1));
            let girth = std::f32::consts::TAU * from.max(to);
            let corners = [
                (a + n0 * from, n0, t0, 0.0),
                (a + n1 * from, n1, t1, 0.0),
                (b + n1 * to, n1, t1, length),
                (b + n0 * to, n0, t0, length),
            ]
            .map(|(p, n, u, v)| self.vertex(p, (n + slope).normalize(), Vec2::new(u * girth, v)));
            let [p, q, r, s] = corners;
            self.mesh.indices.extend([p, q, r, p, r, s]);
            let flat = |p: Vec3, _: Vec3| Vec2::new(p.dot(across), p.dot(other));
            self.facet(&[a, a + n0 * from, a + n1 * from], b, flat);
            self.facet(&[b, b + n0 * to, b + n1 * to], a, flat);
        }
    }

    /// A piece turned on a lathe about the vertical in `place`: `profile` gives radii at heights,
    /// from the bottom up. `squash` makes it narrower along z.
    pub fn turned(&mut self, place: Mat4, profile: &[(f32, f32)], squash: f32, sides: u32) {
        let mut local = Self::new(self.tile).offset(self.offset);
        local.color = self.color;
        #[allow(clippy::cast_precision_loss)]
        let point = |i: u32, (radius, y): (f32, f32)| {
            let (sin, cos) = (i as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            Vec3::new(radius * cos, y, radius * sin * squash)
        };
        #[allow(clippy::cast_precision_loss)]
        let rings: Vec<u32> = profile
            .iter()
            .enumerate()
            .map(|(k, &ring)| {
                let (before, after) = (
                    profile[k.saturating_sub(1)],
                    profile[(k + 1).min(profile.len() - 1)],
                );
                let slope = Vec2::new(after.1 - before.1, before.0 - after.0).normalize_or(Vec2::X);
                let mut first = 0;
                for i in 0..=sides {
                    let at = point(i, ring);
                    let (sin, cos) = (i as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
                    let normal = Vec3::new(cos * slope.x, slope.y, sin * slope.x / squash);
                    let around = i as f32 / sides as f32 * std::f32::consts::TAU * 0.1;
                    let index = local.vertex(at, normal.normalize(), Vec2::new(around, ring.1));
                    if i == 0 {
                        first = index;
                    }
                }
                first
            })
            .collect();
        for pair in rings.windows(2) {
            for i in 0..sides {
                let (a, b) = (pair[0] + i, pair[1] + i);
                local.mesh.indices.extend([a, b, b + 1, a, b + 1, a + 1]);
            }
        }
        let flat = |p: Vec3, _: Vec3| Vec2::new(p.x, p.z);
        for (ring, inside) in [(profile[0], 1.0), (profile[profile.len() - 1], -1.0)] {
            if ring.0 > 1e-3 {
                let rim: Vec<Vec3> = (0..sides).map(|i| point(i, ring)).collect();
                local.facet(&rim, Vec3::Y * (ring.1 + inside), flat);
            }
        }
        self.append(local.mesh, place);
    }

    /// A three-sided prism between two triangles.
    pub fn wedge(&mut self, a: [Vec3; 3], b: [Vec3; 3]) {
        let inside = a.iter().chain(&b).sum::<Vec3>() / 6.0;
        let grain = |p: Vec3, n: Vec3| {
            if n.z.abs() > 0.7 {
                p.truncate()
            } else {
                Vec2::new(p.x + p.y, p.z)
            }
        };
        self.facet(&a, inside, grain);
        self.facet(&b, inside, grain);
        for i in 0..3 {
            let j = (i + 1) % 3;
            self.facet(&[a[i], a[j], b[j], b[i]], inside, grain);
        }
    }

    /// A flat rectangle from `at` along `right` and `up`, facing `right` × `up`; its texture lies
    /// on it by the metre, or once over all of it.
    pub fn sheet(&mut self, at: Vec3, right: Vec3, up: Vec3, once: bool) {
        let normal = right.cross(up).normalize_or(Vec3::Y);
        let (wide, tall) = (right.length(), up.length());
        let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(x, y)| {
            let uv = if once {
                Vec2::new(x, 1.0 - y) * self.tile
            } else {
                Vec2::new(x * wide, (1.0 - y) * tall)
            };
            self.vertex(at + right * x + up * y, normal, uv)
        });
        let [a, b, c, d] = corners;
        self.mesh.indices.extend([a, b, c, a, c, d]);
    }

    /// Adds `mesh` moved by `place` (a rotation and a translation).
    pub fn append(&mut self, mesh: MeshData, place: Mat4) {
        let start = u32::try_from(self.mesh.positions.len()).expect("a small mesh");
        let to = &mut self.mesh;
        to.positions
            .extend(mesh.positions.iter().map(|&p| place.transform_point3(p)));
        to.normals
            .extend(mesh.normals.iter().map(|&n| place.transform_vector3(n)));
        to.uvs.extend(mesh.uvs);
        to.colors.extend(mesh.colors);
        to.indices.extend(mesh.indices.iter().map(|i| start + i));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_is_closed_and_keeps_to_its_size() {
        let half = Vec3::new(0.6, 0.3, 0.3);
        let mut shaper = Shaper::new(1.0);
        shaper.block(Mat4::IDENTITY, half, 0.03, 0.2, 7);
        let mesh = shaper.finish();
        assert!(mesh.positions.iter().all(|p| p.abs().cmple(half).all()));
        // The volume of a closed mesh seen from any point is the same.
        let volume = |from: Vec3| -> f32 {
            mesh.indices
                .chunks(3)
                .map(|t| {
                    let [a, b, c] = [t[0], t[1], t[2]].map(|i| mesh.positions[i as usize] - from);
                    a.dot(b.cross(c)) / 6.0
                })
                .sum()
        };
        let (here, there) = (volume(Vec3::ZERO), volume(Vec3::new(3.0, 5.0, -2.0)));
        assert!(here > 0.5 * 8.0 * half.element_product(), "{here}");
        assert!((here - there).abs() < 1e-3, "{here} {there}");
    }
}
