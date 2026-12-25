//! Lamps that move: what they hang from and what drives them. The simulation says where a lamp is at
//! a moment; everything else about it follows from that, so what is seen moving is what moves the
//! shadow. It all hangs from above, where the ceiling would be: under a lamp there may be a pit.

use render_engine::glam::{Mat4, Quat, Vec3};
use shade_sim::motion::{Motion, Path};
use shade_sim::room::Thing;

use crate::stage::vec3;

/// A piece of a moving lamp by its name in the kit, and how its place comes about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    /// It stays where it was put.
    Still(Mat4),
    /// The lamp itself, or what goes with it; a pendulum's is turned with its rod.
    Lamp,
    /// The hoist's counterweight, going the other way beside the lamp's.
    Weight,
    /// A cord of one metre's length, stretched from this height down to the lamp or the weight.
    Cord { top: f32, weight: bool },
    /// The pendulum's rod, stretched from its pivot to the lamp.
    Rod,
    /// The key of the clockwork, turning as long as it runs.
    Key,
}

/// How far beside the lamp its counterweight hangs.
const BESIDE: Vec3 = Vec3::new(0.42, 0.0, 0.0);
/// Where the key is on the clockwork's box.
const KEY: Vec3 = Vec3::new(0.0, 0.72, 0.17);
/// How far above its flame a lamp hangs from what carries it.
pub const HANGS: f32 = 0.17;

/// The lengthwise turn of a rail from one point to another.
fn lengthwise(from: Vec3, to: Vec3) -> Mat4 {
    let along = (to - from).normalize_or(Vec3::X);
    Mat4::from_rotation_y((-along.z).atan2(along.x))
}

/// Everything a moving lamp consists of, in a room as high as `top`.
#[allow(clippy::cast_possible_truncation)]
pub fn parts(thing: &Thing, top: f32) -> Vec<(&'static str, Part)> {
    let Some(motion) = &thing.motion else {
        return Vec::new();
    };
    let stand = Mat4::from_translation(vec3(thing.at));
    let mut all = vec![
        ("clockwork", Part::Still(stand)),
        ("clockwork.key", Part::Key),
    ];
    let hanger = |at: Vec3| {
        let long = Vec3::ONE.with_y((top - at.y).max(0.1));
        Part::Still(Mat4::from_translation(at) * Mat4::from_scale(long))
    };
    match motion.path {
        Path::Line { from, to } if thing.kind == "lamp.hoist" => {
            let (from, to) = (vec3(from), vec3(to));
            let ceiling = from.with_y(top);
            let low = from.y.min(to.y);
            let guide = from.with_y(low - 0.12) - Vec3::Z * 0.12;
            all.extend([
                ("hoist.pulley", Part::Still(Mat4::from_translation(ceiling))),
                ("hoist.guide", hanger(guide)),
                ("hoist.stop", Part::Still(Mat4::from_translation(guide))),
                ("hoist.lamp", Part::Lamp),
                ("hoist.weight", Part::Weight),
                ("hoist.cord", Part::Cord { top, weight: false }),
                ("hoist.cord", Part::Cord { top, weight: true }),
            ]);
        }
        Path::Line { from, to } => {
            let up = Vec3::Y * HANGS;
            let (from, to) = (vec3(from) + up, vec3(to) + up);
            let turn = lengthwise(from, to);
            let along = (to - from).normalize_or(Vec3::X);
            let bar = Mat4::from_translation(from - along * 0.25)
                * turn
                * Mat4::from_scale(Vec3::ONE.with_x(from.distance(to) + 0.5));
            let stop =
                |at: Vec3, off: f32| Part::Still(Mat4::from_translation(at + along * off) * turn);
            all.extend([
                ("rail.bar", Part::Still(bar)),
                ("rail.hanger", hanger(from - along * 0.2)),
                ("rail.hanger", hanger(to + along * 0.2)),
                ("rail.stop", stop(from, -0.16)),
                ("rail.stop", stop(to, 0.16)),
                ("trolley.lamp", Part::Lamp),
            ]);
        }
        Path::Swing { pivot, along, .. } => {
            let along = vec3(along);
            let place = Mat4::from_translation(vec3(pivot)) * lengthwise(Vec3::ZERO, along);
            all.extend([
                ("pendulum.pivot", Part::Still(place)),
                ("pendulum.rod", Part::Rod),
                ("pendulum.lamp", Part::Lamp),
            ]);
        }
        Path::Turn { at, .. } => {
            all.extend([
                ("rail.hanger", hanger(vec3(at) + Vec3::Y * 0.27)),
                ("lantern.housing", Part::Lamp),
            ]);
        }
    }
    all
}

impl Part {
    /// Where it is `late` ticks after the simulation's last one.
    #[allow(clippy::cast_possible_truncation)]
    pub fn place(self, thing: &Thing, late: f64) -> Mat4 {
        let Some(motion) = &thing.motion else {
            return Mat4::IDENTITY;
        };
        let at = vec3(motion.place(late));
        match self {
            Self::Still(place) => place,
            Self::Lamp => Mat4::from_translation(at) * leaning(motion, late),
            Self::Weight => Mat4::from_translation(weight(motion, late)),
            Self::Cord { top, weight: other } => {
                let end = if other {
                    weight(motion, late)
                } else {
                    at + Vec3::Y * HANGS
                };
                let long = (top - end.y).max(0.05);
                Mat4::from_translation(end) * Mat4::from_scale(Vec3::ONE.with_y(long))
            }
            Self::Rod => {
                let Path::Swing { pivot, length, .. } = motion.path else {
                    return Mat4::IDENTITY;
                };
                let long = Vec3::ONE.with_y(length as f32 - HANGS);
                Mat4::from_translation(vec3(pivot)) * leaning(motion, late) * Mat4::from_scale(long)
            }
            Self::Key => {
                let clock = f64::from(motion.clock) + if motion.running { late } else { 0.0 };
                // A quarter of a turn a second, by which one sees that it goes.
                let turn = clock / 240.0 * std::f64::consts::TAU;
                Mat4::from_translation(vec3(thing.at) + KEY) * Mat4::from_rotation_z(-turn as f32)
            }
        }
    }
}

/// How a pendulum leans and which way a lantern looks.
#[allow(clippy::cast_possible_truncation)]
fn leaning(motion: &Motion, late: f64) -> Mat4 {
    match motion.path {
        Path::Line { .. } => Mat4::IDENTITY,
        Path::Swing { pivot, .. } => {
            let down = vec3(motion.place(late) - pivot).normalize_or(Vec3::NEG_Y);
            Mat4::from_quat(Quat::from_rotation_arc(Vec3::NEG_Y, down))
        }
        Path::Turn { .. } => Mat4::from_rotation_y(motion.angle(late) as f32),
    }
}

/// Where the counterweight hangs: as high above the middle of the way as the lamp is below it.
fn weight(motion: &Motion, late: f64) -> Vec3 {
    let Path::Line { from, to } = motion.path else {
        return Vec3::ZERO;
    };
    vec3(from + to - motion.place(late)) + BESIDE
}

#[cfg(test)]
mod tests {
    use super::*;
    use shade_sim::Room;

    fn lamp(kind: &str, motion: &str) -> Thing {
        let room = Room::from_json(&format!(
            r#"{{"size":[8,5,7],"plaster":["back"],"bottom":0,"solids":[],"things":[
                {{"kind":"{kind}","at":[2,0,6],"motion":{{{motion},"running":true}}}}],
                "start":[1,0,1],"goal":[[0,0,0],[1,1,1]],"door":"left","ideas":[]}}"#
        ));
        room.unwrap().things[0].clone()
    }

    /// The rod ends where the light is, the cord too, and the lamp is there.
    #[test]
    fn what_carries_a_lamp_reaches_it() {
        let swing = lamp(
            "lamp.pendulum",
            r#""path":{"swing":{"pivot":[4,4.8,4],"length":3,"reach":0.6,"along":[1,0,0]}},
               "gait":{"round":{"period":360}}"#,
        );
        let hoist = lamp(
            "lamp.hoist",
            r#""path":{"line":{"from":[4,3,4],"to":[4,1,4]}},"gait":{"shuttle":{"travel":240,"rest":60}}"#,
        );
        for late in [0.0, 0.4, 0.9] {
            for clock in [0, 47, 133] {
                for thing in [&swing, &hoist] {
                    let mut thing = thing.clone();
                    thing.motion.as_mut().unwrap().clock = clock;
                    let at = vec3(thing.motion.unwrap().place(late));
                    let lamp = Part::Lamp.place(&thing, late);
                    assert!(lamp.w_axis.truncate().distance(at) < 1e-5);
                    let holds = lamp.transform_point3(Vec3::Y * HANGS);
                    let reaches = if thing.kind == "lamp.hoist" {
                        let cord = Part::Cord {
                            top: 5.0,
                            weight: false,
                        };
                        cord.place(&thing, late).transform_point3(Vec3::ZERO)
                    } else {
                        Part::Rod.place(&thing, late).transform_point3(Vec3::NEG_Y)
                    };
                    assert!(holds.distance(reaches) < 1e-4, "{holds} {reaches}");
                }
            }
        }
    }
}
