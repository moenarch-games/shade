//! Points of the room and of its walls, in metres. Shadows are computed in `f64` with nothing but
//! the four operations and square roots, which every platform rounds alike.

use serde::{Deserialize, Serialize};
use std::ops::{Add, Mul, Sub};

/// A point or direction of the room: x to the right, y up, z towards the camera.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "[f64; 3]", into = "[f64; 3]")]
pub struct P3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// A point of a wall: u to the right as one faces it, v up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct P2 {
    pub u: f64,
    pub v: f64,
}

#[must_use]
pub const fn p3(x: f64, y: f64, z: f64) -> P3 {
    P3 { x, y, z }
}

#[must_use]
pub const fn p2(u: f64, v: f64) -> P2 {
    P2 { u, v }
}

impl From<[f64; 3]> for P3 {
    fn from([x, y, z]: [f64; 3]) -> Self {
        p3(x, y, z)
    }
}

impl P3 {
    #[must_use]
    pub fn dot(self, b: Self) -> f64 {
        self.x * b.x + self.y * b.y + self.z * b.z
    }

    #[must_use]
    pub fn cross(self, b: Self) -> Self {
        p3(
            self.y * b.z - self.z * b.y,
            self.z * b.x - self.x * b.z,
            self.x * b.y - self.y * b.x,
        )
    }

    #[must_use]
    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }

    #[must_use]
    pub fn lerp(self, b: Self, t: f64) -> Self {
        self + (b - self) * t
    }
}

impl Add for P3 {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        p3(self.x + b.x, self.y + b.y, self.z + b.z)
    }
}

impl Sub for P3 {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        p3(self.x - b.x, self.y - b.y, self.z - b.z)
    }
}

impl Mul<f64> for P3 {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        p3(self.x * k, self.y * k, self.z * k)
    }
}

impl Add for P2 {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        p2(self.u + b.u, self.v + b.v)
    }
}

impl Sub for P2 {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        p2(self.u - b.u, self.v - b.v)
    }
}

impl P2 {
    /// Twice the signed area of the triangle `self`, `b`, `c`: positive when it turns left.
    #[must_use]
    pub fn turn(self, b: Self, c: Self) -> f64 {
        (b.u - self.u) * (c.v - self.v) - (b.v - self.v) * (c.u - self.u)
    }
}

/// Eighths of a turn about the vertical, the only ways a thing can stand: `(cos, sin)`.
#[must_use]
pub fn eighth(step: u8) -> (f64, f64) {
    const D: f64 = std::f64::consts::FRAC_1_SQRT_2;
    [
        (1.0, 0.0),
        (D, D),
        (0.0, 1.0),
        (-D, D),
        (-1.0, 0.0),
        (-D, -D),
        (0.0, -1.0),
        (D, -D),
    ][usize::from(step % 8)]
}

/// `p` turned by `step` eighths about the vertical (counter-clockwise seen from above).
#[must_use]
pub fn turned(p: P3, step: u8) -> P3 {
    let (cos, sin) = eighth(step);
    p3(p.x * cos + p.z * sin, p.y, p.z * cos - p.x * sin)
}

impl From<P3> for [f64; 3] {
    fn from(p: P3) -> Self {
        [p.x, p.y, p.z]
    }
}
