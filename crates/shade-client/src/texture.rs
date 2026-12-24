//! Generated textures: timber, brick and gypsum, tiling, with normal maps and mip levels.

use noise_kernels::{Permutation, simplex4};
use render_engine::glam::Vec3;
use render_engine::material::{Sampler, TextureData};
use render_engine::wgpu;

/// A colour texture and the normal map that goes with it.
pub struct Surface {
    pub color: TextureData,
    pub normal: TextureData,
}

/// Layers of noise that repeat over the unit square.
pub struct Tiling {
    lattice: Permutation,
}

impl Tiling {
    pub fn new(seed: u64) -> Self {
        Self {
            lattice: Permutation::from_seed(seed),
        }
    }

    /// Noise about −1..1 with roughly `x` and `y` features a side.
    pub fn at(&self, u: f64, v: f64, x: f64, y: f64) -> f64 {
        let tau = std::f64::consts::TAU;
        let (a, b) = ((u * tau).sin_cos(), (v * tau).sin_cos());
        let (rx, ry) = (x / tau, y / tau);
        simplex4(
            &self.lattice,
            a.0 * rx,
            a.1 * rx,
            b.0 * ry + 17.0,
            b.1 * ry + 31.0,
        )
    }

    pub fn layered(&self, u: f64, v: f64, features: f64, octaves: u32) -> f64 {
        let mut sum = 0.0;
        let (mut weight, mut scale) = (0.5, features);
        for _ in 0..octaves {
            sum += weight * self.at(u, v, scale, scale);
            weight *= 0.55;
            scale *= 2.1;
        }
        sum
    }
}

/// Builds a `size`² surface from `texel(u, v) -> (linear colour, height in texels)`.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn surface(size: usize, texel: impl Fn(f64, f64) -> (Vec3, f32)) -> Surface {
    let texels: Vec<(Vec3, f32)> = (0..size * size)
        .map(|i| {
            let at = |n: usize| (n as f64 + 0.5) / size as f64;
            texel(at(i % size), at(i / size))
        })
        .collect();
    let height = |x: usize, y: usize| texels[(y % size) * size + x % size].1;
    let normals: Vec<Vec3> = (0..size * size)
        .map(|i| {
            let (x, y) = (i % size + size, i / size + size);
            Vec3::new(
                height(x - 1, y) - height(x + 1, y),
                height(x, y - 1) - height(x, y + 1),
                2.0,
            )
            .normalize()
        })
        .collect();
    let srgb = |c: f32| {
        let c = c.clamp(0.0, 1.0);
        let encoded = if c <= 0.003_130_8 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (encoded * 255.0).round() as u8
    };
    let data = |values: Vec<Vec3>, format, encode: &dyn Fn(Vec3) -> [u8; 4]| {
        let mut levels = Vec::new();
        let (mut level, mut side) = (values, size);
        loop {
            levels.push(level.iter().flat_map(|&v| encode(v)).collect());
            if side == 1 {
                break;
            }
            let half = side / 2;
            level = (0..half * half)
                .map(|i| {
                    let (x, y) = (i % half * 2, i / half * 2);
                    let row = y * side + x;
                    (level[row] + level[row + 1] + level[row + side] + level[row + side + 1]) / 4.0
                })
                .collect();
            side = half;
        }
        TextureData {
            width: size as u32,
            height: size as u32,
            format,
            levels,
            sampler: Sampler::default(),
        }
    };
    let signed = |c: f32| ((c * 0.5 + 0.5) * 255.0).round() as u8;
    Surface {
        color: data(
            texels.iter().map(|t| t.0).collect(),
            wgpu::TextureFormat::Rgba8UnormSrgb,
            &|c| [srgb(c.x), srgb(c.y), srgb(c.z), 255],
        ),
        normal: data(normals, wgpu::TextureFormat::Rgba8Unorm, &|n| {
            let n = n.normalize_or(Vec3::Z);
            [signed(n.x), signed(n.y), signed(n.z), 255]
        }),
    }
}

#[allow(clippy::cast_possible_truncation)]
fn narrow(value: f64) -> f32 {
    value as f32
}

/// Cast gypsum: smooth, with a few scratches. Near white; materials tint it.
pub fn gypsum() -> Surface {
    let noise = Tiling::new(11);
    surface(256, |u, v| {
        let blotch = noise.layered(u, v, 4.0, 3);
        let grain = noise.layered(u + 0.37, v, 40.0, 2);
        let pits = (noise.at(u, v + 0.21, 20.0, 20.0) - 0.6).max(0.0);
        let shade = narrow(0.90 + 0.06 * blotch + 0.04 * grain - 0.4 * pits);
        (
            Vec3::new(shade, shade * 0.985, shade * 0.95),
            narrow(0.9 * blotch + 0.4 * grain - 3.0 * pits),
        )
    })
}

/// Sawn timber, its grain along V.
pub fn timber() -> Surface {
    let noise = Tiling::new(23);
    surface(256, |u, v| {
        let bend = 0.04 * noise.at(u, v, 3.0, 2.0);
        let grain = noise.at(u + bend, v, 60.0, 3.0);
        let fine = noise.at(u + bend, v, 150.0, 8.0);
        let broad = noise.at(u + bend, v, 9.0, 1.5);
        let shade = narrow(0.72 + 0.16 * broad + 0.16 * grain + 0.1 * fine);
        (
            Vec3::new(shade, shade * 0.93, shade * 0.84),
            narrow(0.9 * grain + 0.7 * fine),
        )
    })
}

/// Painted-over brick, four courses by two bricks a tile.
pub fn brick() -> Surface {
    let noise = Tiling::new(37);
    surface(512, |u, v| {
        let row = (v * 8.0).floor();
        let shift = if row % 2.0 == 0.0 { 0.0 } else { 0.5 };
        let along = u * 4.0 + shift;
        let (x, y) = (along.fract(), (v * 8.0).fract());
        let bend = 0.02 * noise.at(u, v, 18.0, 18.0);
        // Metres to the joint: a brick is 25 cm by 8.
        let edge = (x.min(1.0 - x) * 0.26).min(y.min(1.0 - y) * 0.09) + bend * 0.2;
        let face = narrow(((edge - 0.004) / 0.006).clamp(0.0, 1.0));
        let own = noise.at((along.floor() - shift) / 4.0 + 0.01, row / 8.0, 9.0, 11.0);
        let rough = noise.layered(u, v, 30.0, 3);
        let shade = narrow(0.62 + 0.16 * own + 0.14 * rough);
        let clay = Vec3::new(shade, shade * 0.66, shade * 0.54);
        let mortar = Vec3::new(0.40, 0.37, 0.33);
        (mortar.lerp(clay, face), face * 3.0 + narrow(1.2 * rough))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textures_have_all_their_levels_and_tile() {
        let stone = gypsum();
        let levels = &stone.color.levels;
        assert_eq!(levels.len(), 9);
        assert_eq!(levels[8].len(), 4);
        // Across the seam the red channel changes no more than within the texture.
        let red = |x: usize, y: usize| i32::from(levels[0][(y * 256 + x) * 4]);
        let step = |x: usize| {
            (0..256)
                .map(|y| (red(x, y) - red((x + 1) % 256, y)).abs())
                .sum()
        };
        let inside: i32 = (0..255).map(step).max().unwrap_or(0);
        let seam: i32 = step(255);
        assert!(seam <= inside, "{seam} {inside}");
    }
}
