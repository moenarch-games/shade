//! The player's figure: a jointed wooden lay figure with a felt hat and a scarf. It is one set of
//! rigid parts for both worlds: in the wall the same parts are flattened onto the plaster and
//! black, so the shadow is always this figure's own. Nothing is keyframed; the pose follows from
//! what the simulation does.

use render_engine::glam::{EulerRot, Mat4, Quat, Vec3};

/// The parts, by their names in the kit after `figure.`; each hangs from its joint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Hips,
    Chest,
    Head,
    Hat,
    Scarf,
    Tail,
    Arm,
    Forearm,
    Thigh,
    Shin,
}

impl Part {
    pub const ALL: [Self; 10] = [
        Self::Hips,
        Self::Chest,
        Self::Head,
        Self::Hat,
        Self::Scarf,
        Self::Tail,
        Self::Arm,
        Self::Forearm,
        Self::Thigh,
        Self::Shin,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Hips => "figure.hips",
            Self::Chest => "figure.chest",
            Self::Head => "figure.head",
            Self::Hat => "figure.hat",
            Self::Scarf => "figure.scarf",
            Self::Tail => "figure.tail",
            Self::Arm => "figure.arm",
            Self::Forearm => "figure.forearm",
            Self::Thigh => "figure.thigh",
            Self::Shin => "figure.shin",
        }
    }
}

/// Where the joints are in a figure that stands (metres): the kit's parts are made for them.
pub const HIP: f32 = 0.70;
pub const KNEE: f32 = 0.37;
const HIP_ASIDE: f32 = 0.075;
const SHOULDER: f32 = 1.045;
const SHOULDER_ASIDE: f32 = 0.155;
const ELBOW: f32 = 0.225;
const NECK: f32 = 1.12;

/// What the figure is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Doing {
    #[default]
    Standing,
    Walking,
    Rising,
    Falling,
    Pushing,
    Carrying,
    Cranking,
}

/// The joints' angles in radians; forward is positive.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pose {
    lift: f32,
    lean: f32,
    twist: f32,
    head: f32,
    thighs: [f32; 2],
    knees: [f32; 2],
    arms: [f32; 2],
    spread: f32,
    elbows: [f32; 2],
    tail: f32,
}

impl Pose {
    fn blend(self, to: Self, share: f32) -> Self {
        let f = |a: f32, b: f32| a + (b - a) * share;
        let g = |a: [f32; 2], b: [f32; 2]| [f(a[0], b[0]), f(a[1], b[1])];
        Self {
            lift: f(self.lift, to.lift),
            lean: f(self.lean, to.lean),
            twist: f(self.twist, to.twist),
            head: f(self.head, to.head),
            thighs: g(self.thighs, to.thighs),
            knees: g(self.knees, to.knees),
            arms: g(self.arms, to.arms),
            spread: f(self.spread, to.spread),
            elbows: g(self.elbows, to.elbows),
            tail: f(self.tail, to.tail),
        }
    }
}

/// The figure's movement from frame to frame.
#[derive(Default)]
pub struct Figure {
    pose: Pose,
    /// How far through a step it is, in radians; it follows the ground covered.
    stride: f32,
    seconds: f32,
    /// Squashed after a landing.
    squash: f32,
    steps: u32,
}

impl Figure {
    /// Goes on by `seconds`, moving at `speed` (metres a second).
    pub fn step(&mut self, doing: Doing, speed: f32, seconds: f32) {
        self.seconds += seconds;
        // A stride of two steps is as long as the legs reach.
        let before = (self.stride / std::f32::consts::PI).floor();
        self.stride += speed * seconds * std::f32::consts::TAU / (0.95 + 0.13 * speed);
        let steps = (self.stride / std::f32::consts::PI).floor() - before;
        if matches!(doing, Doing::Walking | Doing::Pushing | Doing::Carrying) && steps > 0.0 {
            self.steps += 1;
        }
        self.squash *= (-9.0 * seconds).exp();
        let to = self.wanted(doing, speed);
        let quick = match doing {
            Doing::Rising | Doing::Falling => 14.0,
            _ => 18.0,
        };
        self.pose = self.pose.blend(to, 1.0 - (-quick * seconds).exp());
    }

    /// The footfalls since the last call.
    pub fn take_steps(&mut self) -> u32 {
        std::mem::take(&mut self.steps)
    }

    pub fn land(&mut self) {
        self.squash = 1.0;
    }

    fn wanted(&self, doing: Doing, speed: f32) -> Pose {
        let (sin, cos) = self.stride.sin_cos();
        let breath = (self.seconds * 1.9).sin();
        let go = (speed / 3.2).clamp(0.0, 1.25);
        let gait = |swing: f32| {
            // The knee bends while its leg swings forward.
            let bend = |s: f32, c: f32| 0.12 + swing * 1.25 * (c * 0.5 + 0.5) * (0.55 - 0.45 * s);
            Pose {
                lift: -0.018 * go + 0.022 * go * (2.0 * self.stride).cos(),
                lean: 0.10 * go,
                twist: 0.10 * swing * sin,
                head: -0.05 * go,
                thighs: [swing * 0.62 * sin + 0.08, -swing * 0.62 * sin + 0.08],
                knees: [bend(sin, cos), bend(-sin, -cos)],
                arms: [-swing * 0.65 * sin, swing * 0.65 * sin],
                spread: 0.12,
                elbows: [0.35 + 0.3 * go, 0.35 + 0.3 * go],
                tail: 0.95 * go + 0.12 * sin,
            }
        };
        match doing {
            Doing::Standing => Pose {
                lift: 0.004 * breath,
                lean: 0.015 * breath,
                head: 0.03 * (self.seconds * 0.7).sin(),
                thighs: [0.03, -0.03],
                knees: [0.05, 0.03],
                arms: [0.04 + 0.03 * breath, -0.02 - 0.03 * breath],
                spread: 0.13,
                elbows: [0.20, 0.24],
                tail: 0.06 + 0.05 * breath,
                ..Pose::default()
            },
            Doing::Walking => gait(go),
            Doing::Rising => Pose {
                lean: 0.12,
                head: -0.12,
                thighs: [0.95, -0.35],
                knees: [1.25, 0.45],
                arms: [1.5, -0.9],
                spread: 0.3,
                elbows: [0.5, 0.5],
                tail: -0.35,
                ..Pose::default()
            },
            Doing::Falling => Pose {
                lean: 0.06,
                head: 0.12,
                thighs: [0.55, -0.15],
                knees: [0.75, 0.55],
                arms: [1.9, 1.3],
                spread: 0.75,
                elbows: [0.4, 0.4],
                tail: 1.75,
                ..Pose::default()
            },
            Doing::Pushing => Pose {
                lean: 0.36,
                head: -0.22,
                arms: [1.32, 1.32],
                spread: 0.02,
                elbows: [0.35, 0.35],
                ..gait((speed / 1.7).clamp(0.0, 1.0) * 0.7)
            },
            Doing::Carrying => Pose {
                lean: -0.05 + 0.06 * go,
                arms: [0.75, 0.75],
                spread: -0.12,
                elbows: [0.95, 0.95],
                ..gait(go * 0.85)
            },
            Doing::Cranking => {
                let (s, c) = (self.seconds * 6.0).sin_cos();
                Pose {
                    lean: 0.16,
                    head: 0.1,
                    thighs: [0.18, -0.16],
                    knees: [0.2, 0.1],
                    arms: [1.0 + 0.28 * s, 0.9],
                    spread: 0.0,
                    elbows: [0.75 + 0.35 * c, 0.6],
                    tail: 0.1,
                    ..Pose::default()
                }
            }
        }
    }

    /// Every part's place in the figure's own frame: feet at the origin, facing +z, left is +x.
    pub fn parts(&self) -> [(Part, Mat4); 14] {
        let p = &self.pose;
        let turn =
            |x: f32, y: f32, z: f32| Mat4::from_quat(Quat::from_euler(EulerRot::YXZ, y, x, z));
        let shift = |x: f32, y: f32, z: f32| Mat4::from_translation(Vec3::new(x, y, z));
        // Legs that bend lower the hips, so that the straighter one stays on the ground.
        let reach = |i: usize| {
            let shin = KNEE * (p.thighs[i] - p.knees[i]).cos();
            (HIP - KNEE) * p.thighs[i].cos() + shin
        };
        let drop = HIP - reach(0).max(reach(1));
        let squash = 1.0 - 0.13 * self.squash;
        let hips = Mat4::from_scale(Vec3::new(2.0 - squash, squash, 2.0 - squash))
            * shift(0.0, HIP - drop + p.lift, 0.0)
            * turn(0.0, -p.twist, 0.0);
        let chest = hips * turn(p.lean, 2.0 * p.twist, 0.0);
        let at = |y: f32| y - HIP;
        let head = chest * shift(0.0, at(NECK), 0.0) * turn(p.head - 0.5 * p.lean, -p.twist, 0.0);
        let arm = |i: usize| {
            let side = [1.0, -1.0][i];
            let upper = chest
                * shift(side * SHOULDER_ASIDE, at(SHOULDER), 0.0)
                * turn(-p.arms[i], 0.0, side * p.spread);
            (
                upper,
                upper * shift(0.0, -ELBOW, 0.0) * turn(-p.elbows[i], 0.0, 0.0),
            )
        };
        let leg = |i: usize| {
            let side = [1.0, -1.0][i];
            let thigh = hips * shift(side * HIP_ASIDE, 0.0, 0.0) * turn(-p.thighs[i], 0.0, 0.0);
            (
                thigh,
                thigh * shift(0.0, KNEE - HIP, 0.0) * turn(p.knees[i], 0.0, 0.0),
            )
        };
        let ([a, b], [l, r]) = ([arm(0), arm(1)], [leg(0), leg(1)]);
        let tail = chest
            * shift(-0.05, at(NECK) - 0.03, -0.085)
            * turn(p.tail.clamp(-0.4, 2.2) + 0.1, 0.25, 0.0);
        [
            (Part::Hips, hips),
            (Part::Chest, chest),
            (Part::Head, head),
            (Part::Hat, head),
            (Part::Scarf, chest * shift(0.0, at(NECK), 0.0)),
            (Part::Tail, tail),
            (Part::Arm, a.0),
            (Part::Forearm, a.1),
            (Part::Arm, b.0),
            (Part::Forearm, b.1),
            (Part::Thigh, l.0),
            (Part::Shin, l.1),
            (Part::Thigh, r.0),
            (Part::Shin, r.1),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stands_on_its_feet_and_is_as_tall_as_the_game_says() {
        let mut figure = Figure::default();
        for _ in 0..60 {
            figure.step(Doing::Standing, 0.0, 1.0 / 60.0);
        }
        let parts = figure.parts();
        for (part, place) in parts {
            let joint = place.transform_point3(Vec3::ZERO);
            assert!((0.0..1.3).contains(&joint.y), "{part:?} at {joint}");
            if part == Part::Shin {
                let sole = place.transform_point3(Vec3::new(0.0, -KNEE, 0.0));
                assert!(sole.y.abs() < 0.03, "{sole}");
            }
        }
    }

    #[test]
    fn walking_makes_footfalls() {
        let mut figure = Figure::default();
        for _ in 0..120 {
            figure.step(Doing::Walking, 3.2, 1.0 / 60.0);
        }
        // 6.4 m in steps of about 70 cm.
        assert!((7..=12).contains(&figure.take_steps()));
        assert_eq!(figure.take_steps(), 0);
    }
}
