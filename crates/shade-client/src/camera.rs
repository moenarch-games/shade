//! The view: off the open side of the room, as one stands before a doll's house, and square to a
//! wall while the player is in it. The two are blended while the player crosses.

use crate::stage::vec3;
use render_engine::glam::{Vec2, Vec3};
use shade_sim::Room;
use shade_sim::room::Side;
use shade_sim::shadow::Wall;

/// How far the player can turn the view of the room, in radians.
const TURN: f32 = 0.62;
/// The vertical angle of view in the room, and in the wall, where depth hardly shows.
const ROOM_FOV: f32 = 0.60;
const WALL_FOV: f32 = 0.20;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub eye: Vec3,
    pub target: Vec3,
    pub fov_y: f32,
}

impl View {
    fn blend(self, to: Self, share: f32) -> Self {
        // The eye goes out as the angle narrows, so the frame's height at the target stays put.
        let height = |v: &Self| v.eye.distance(v.target) * (v.fov_y / 2.0).tan();
        let target = self.target.lerp(to.target, share);
        let fov_y = (self.fov_y.ln() + (to.fov_y.ln() - self.fov_y.ln()) * share).exp();
        let away = |v: &Self| (v.eye - v.target).normalize_or(Vec3::Z);
        let (a, b) = (away(&self), away(&to));
        let way = a.lerp(b, share).normalize_or(b);
        let half = height(&self) + (height(&to) - height(&self)) * share;
        Self {
            eye: target + way * (half / (fov_y / 2.0).tan()),
            target,
            fov_y,
        }
    }

    /// Where `at` is in a frame of `size` pixels, if it is before the camera.
    pub fn project(&self, at: Vec3, size: Vec2) -> Option<Vec2> {
        let forward = (self.target - self.eye).normalize_or(Vec3::NEG_Z);
        let right = forward.cross(Vec3::Y).normalize_or(Vec3::X);
        let off = at - self.eye;
        let depth = off.dot(forward);
        let half = (self.fov_y / 2.0).tan() * depth;
        (depth > 0.0).then(|| {
            let up = right.cross(forward);
            let seen = Vec2::new(off.dot(right) * size.y / size.x, -off.dot(up)) / half;
            (seen + Vec2::ONE) / 2.0 * size
        })
    }
}

pub struct Camera {
    /// How the player has turned the view of the room.
    turn: Vec2,
    zoom: f32,
    /// What the view follows, smoothed.
    follow: Option<Vec3>,
    /// 0 in the room, 1 in the wall.
    pub share: f32,
    wall: usize,
}

impl Camera {
    pub fn new() -> Self {
        Self {
            turn: Vec2::ZERO,
            zoom: 1.0,
            follow: None,
            share: 0.0,
            wall: 0,
        }
    }

    /// Turns the view of the room by radians.
    pub fn turn(&mut self, by: Vec2) {
        self.turn = (self.turn + by).clamp(Vec2::new(-TURN, -0.28), Vec2::new(TURN, 0.42));
    }

    pub fn zoom(&mut self, notches: f32) {
        self.zoom = (self.zoom * (-0.08 * notches).exp()).clamp(0.55, 1.2);
    }

    pub fn home(&mut self) {
        (self.turn, self.zoom) = (Vec2::ZERO, 1.0);
    }

    /// Follows `figure`; `inside` is the wall it is in or on its way into or out of, and how far.
    pub fn step(&mut self, figure: Vec3, inside: Option<(usize, f32)>, seconds: f32) {
        let follow = self.follow.get_or_insert(figure);
        *follow += (figure - *follow) * (1.0 - (-4.0 * seconds).exp());
        if let Some((wall, share)) = inside {
            (self.wall, self.share) = (wall, share);
        } else {
            self.share = 0.0;
        }
    }

    /// Begins in another room.
    pub fn cut(&mut self) {
        self.follow = None;
        self.share = 0.0;
    }

    /// The way the room is looked at: which way right is on the floor.
    pub fn yaw(&self, room: &Room) -> f32 {
        yaw(room) + self.turn.x
    }

    pub fn view(&self, room: &Room, walls: &[Wall], aspect: f32) -> View {
        let of_room = self.room(room, aspect);
        let Some(wall) = walls.get(self.wall).filter(|_| self.share > 0.0) else {
            return of_room;
        };
        let s = self.share;
        of_room.blend(self.before(wall, aspect), s * s * (3.0 - 2.0 * s))
    }

    fn room(&self, room: &Room, aspect: f32) -> View {
        let size = vec3(room.size);
        let follow = self.follow.unwrap_or(size / 2.0);
        let middle = Vec3::new(size.x / 2.0, size.y * 0.40, size.z * 0.38);
        let target = middle
            + Vec3::new(
                (follow.x - middle.x) * 0.22,
                (follow.y - 1.0).max(0.0) * 0.12,
                (follow.z - middle.z) * 0.10,
            );
        let (yaw, pitch) = (self.yaw(room), 0.30 + self.turn.y);
        let way = Vec3::new(
            yaw.sin() * pitch.cos(),
            pitch.sin(),
            yaw.cos() * pitch.cos(),
        );
        // The room's width and height as seen from there have to fit.
        let across = size.x * yaw.cos().abs() + size.z * yaw.sin().abs() * 0.8;
        let tall = size.y + if room.bottom < 0.0 { 1.2 } else { 0.2 };
        let half = (ROOM_FOV / 2.0).tan();
        let far = (tall / 2.0 / half).max(across / 2.0 / (half * aspect));
        View {
            eye: target + way * (far * 1.04 + size.z * 0.42) * self.zoom,
            target,
            fov_y: ROOM_FOV,
        }
    }

    /// Square before a wall.
    fn before(&self, wall: &Wall, aspect: f32) -> View {
        let normal = vec3(wall.normal);
        let (from, to) = (wall.from, wall.to);
        let half = (WALL_FOV / 2.0).tan();
        #[allow(clippy::cast_possible_truncation)]
        let (wide, tall) = ((to.u - from.u) as f32, (to.v - from.v) as f32);
        // Close enough to see one's feet, never wider than the wall needs.
        let height = (tall * 1.04).min(5.6).max((wide / aspect).min(4.6)) * self.zoom.max(0.7);
        let shown = Vec2::new((height * aspect).min(wide * 1.04), height.min(tall * 1.04));
        let foot = wall.foot(shade_sim::math::p3(
            f64::from(self.follow.unwrap_or(Vec3::ZERO).x),
            f64::from(self.follow.unwrap_or(Vec3::ZERO).y),
            f64::from(self.follow.unwrap_or(Vec3::ZERO).z),
        ));
        #[allow(clippy::cast_possible_truncation)]
        let at = Vec2::new(foot.0.u as f32, foot.0.v as f32 + 0.9);
        #[allow(clippy::cast_possible_truncation)]
        // Past the wall's ends, so that nobody runs along under the buttons.
        let (low, high) = (
            Vec2::new(from.u as f32 - 1.5, from.v as f32 - 0.1) + shown / 2.0,
            Vec2::new(to.u as f32 + 1.5, to.v as f32 + 0.5) - shown / 2.0,
        );
        let middle = (low + high) / 2.0;
        let at = at.clamp(low.min(middle), high.max(middle));
        let target = vec3(wall.point(shade_sim::math::p2(f64::from(at.x), f64::from(at.y)), 0.0));
        View {
            eye: target + normal * (height / 2.0 / half),
            target,
            fov_y: WALL_FOV,
        }
    }
}

/// The room is turned so that its main wall shows well.
fn yaw(room: &Room) -> f32 {
    match room.plaster.first() {
        Some(Side::Left) => 0.52,
        Some(Side::Right) => -0.52,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halfway_views_look_at_what_lies_between() {
        let view = |eye: Vec3, fov_y| View {
            eye,
            target: Vec3::ZERO,
            fov_y,
        };
        let (a, b) = (view(Vec3::Z * 10.0, 0.6), view(Vec3::X * 40.0, 0.2));
        assert!(a.blend(b, 0.0).eye.distance(a.eye) < 1e-3);
        assert!(a.blend(b, 1.0).eye.distance(b.eye) < 1e-2);
        let half = a.blend(b, 0.5);
        assert!((half.eye.x - half.eye.z).abs() < 1e-3);
        let size = Vec2::new(200.0, 100.0);
        let middle = half.project(Vec3::ZERO, size).unwrap();
        assert!(middle.distance(size / 2.0) < 1e-2, "{middle}");
        assert!(half.project(half.eye * 2.0, size).is_none());
    }
}
