//! What moves by itself: lamps and what carries casts, what they hang from or run on, and what
//! drives them. The simulation says where each is at a moment; everything else about it follows from
//! that, so what is seen moving is what moves the shadow. Lamps hang from above, where the ceiling
//! would be: under a lamp there may be a pit.

use render_engine::glam::{Mat4, Quat, Vec3};
use shade_sim::body::Pose;
use shade_sim::motion::{Motion, Path};
use shade_sim::room::Thing;

use crate::stage::vec3;

/// A piece of something that moves by its name in the kit, and how its place comes about.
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
    /// What bears a cast, as the simulation has it.
    Deck,
    /// One of the ropes a platform hangs on, from this point above to so far beside its middle.
    Rope { from: Vec3, to: Vec3 },
}

/// Where a pose puts a piece.
#[allow(clippy::cast_possible_truncation)]
pub fn matrix(pose: &Pose) -> Mat4 {
    let (cos, sin) = pose.spin();
    let (cos, sin) = (cos as f32, sin as f32);
    Mat4::from_cols(
        Vec3::new(cos, 0.0, -sin).extend(0.0),
        Vec3::Y.extend(0.0),
        Vec3::new(sin, 0.0, cos).extend(0.0),
        vec3(pose.at).extend(1.0),
    )
}

/// The timber over a point at the ceiling, from the back wall to a little before it: what hangs
/// there, hangs from it.
pub fn beam(at: Vec3) -> Mat4 {
    let long = Vec3::ONE.with_x(at.z + 0.45);
    Mat4::from_translation(at.with_z(at.z + 0.45))
        * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2)
        * Mat4::from_scale(long)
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

/// How high a platform's frame is, over its rollers.
const FRAME: f32 = 0.15;
/// Where a platform's ropes hold it, beside its middle.
const CORNER: Vec3 = Vec3::new(0.70, 0.10, 0.50);

/// What carries a cast: the track it runs on, the ring it turns in, or what it hangs from.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
fn carrier(thing: &Thing, motion: &Motion, top: f32) -> Vec<(&'static str, Part)> {
    let moved = |at: Vec3| Part::Still(Mat4::from_translation(at));
    match motion.path {
        Path::Line { from, to } if thing.kind == "carrier.cart" => {
            // The track goes as far as the cart's own ends do.
            let (from, to) = (vec3(from), vec3(to));
            let along = (to - from).normalize_or(Vec3::X);
            let turn = lengthwise(from, to);
            let half = 0.75 * along.x.abs() + 0.55 * along.z.abs();
            let (a, b) = (from - along * half, to + along * half);
            let long = a.distance(b);
            let bar = Mat4::from_translation(a) * turn * Mat4::from_scale(Vec3::ONE.with_x(long));
            let back = Mat4::from_rotation_y(std::f32::consts::PI);
            let mut all = vec![
                ("track.bar", Part::Still(bar)),
                ("track.stop", Part::Still(Mat4::from_translation(a) * turn)),
                (
                    "track.stop",
                    Part::Still(Mat4::from_translation(b) * turn * back),
                ),
                ("cart", Part::Deck),
            ];
            let count = (long / 0.6).floor() as u32;
            let first = (long - count as f32 * 0.6) / 2.0;
            all.extend((0..=count).map(|i| {
                let at = a + along * (first + i as f32 * 0.6);
                (
                    "track.sleeper",
                    Part::Still(Mat4::from_translation(at) * turn),
                )
            }));
            all
        }
        Path::Wheel { at, .. } => vec![("table.base", moved(vec3(at))), ("table", Part::Deck)],
        _ => {
            // A swing's pivot is where its ropes are held; a hoist's is under the ceiling.
            let over = match motion.path {
                Path::Swing { pivot, .. } => vec3(pivot) + CORNER.with_x(0.0).with_z(0.0),
                _ => vec3(motion.place(0.0)).with_y(top - FRAME),
            };
            let mut all = vec![("cradle", Part::Deck), ("cradle.frame", moved(over))];
            for x in [-1.0, 1.0] {
                let beside = over.with_y(top) + Vec3::X * (0.55 * x);
                all.push(("beam", Part::Still(beam(beside))));
                for z in [-1.0, 1.0] {
                    let to = CORNER * Vec3::new(x, 1.0, z);
                    let from = over + to.with_y(0.0);
                    all.push(("cradle.rope", Part::Rope { from, to }));
                }
            }
            all
        }
    }
}

/// Everything that something which moves consists of, in a room as high as `top`.
#[allow(clippy::cast_possible_truncation)]
pub fn parts(thing: &Thing, top: f32) -> Vec<(&'static str, Part)> {
    let Some(motion) = &thing.motion else {
        return Vec::new();
    };
    let stand = Mat4::from_translation(vec3(thing.at));
    let mut all = Vec::new();
    // What is pushed off by hand has none.
    if !thing.prop().boxes.is_empty() {
        all.push(("clockwork", Part::Still(stand)));
        all.push(("clockwork.key", Part::Key));
    }
    if thing.prop().deck.is_some() {
        all.extend(carrier(thing, motion, top));
        return all;
    }
    let above = |at: Vec3| ("beam", Part::Still(beam(at.with_y(top))));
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
                above(from + BESIDE / 2.0),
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
                above(from - along * 0.2),
                above(to + along * 0.2),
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
                above(vec3(pivot)),
                ("pendulum.pivot", Part::Still(place)),
                ("pendulum.rod", Part::Rod),
                ("pendulum.lamp", Part::Lamp),
            ]);
        }
        Path::Turn { at, .. } | Path::Wheel { at, .. } => {
            all.extend([
                above(vec3(at)),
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
            Self::Deck => {
                let pose = thing.deck(late).map(|(_, pose)| pose);
                pose.map_or(Mat4::IDENTITY, |pose| matrix(&pose))
            }
            Self::Rope { from, to } => {
                let end = at + to;
                let up = Quat::from_rotation_arc(Vec3::Y, (from - end).normalize_or(Vec3::Y));
                let long = Vec3::ONE.with_y(from.distance(end));
                Mat4::from_translation(end) * Mat4::from_quat(up) * Mat4::from_scale(long)
            }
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
                let goes = motion.running && !motion.waits;
                let clock = f64::from(motion.clock) + if goes { late } else { 0.0 };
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
        Path::Turn { .. } | Path::Wheel { .. } => Mat4::from_rotation_y(motion.angle(late) as f32),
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

    /// Its ropes hold a platform at its corners wherever it is, and are as long all the way of a swing.
    #[test]
    fn what_carries_a_cast_goes_with_it() {
        let swing = lamp(
            "carrier.swing",
            r#""path":{"swing":{"pivot":[4,4.67,3],"length":4.42,"reach":0.3,"along":[1,0,0],"pushed":true}},
               "gait":{"round":{"period":360}}"#,
        );
        let table = lamp(
            "carrier.table",
            r#""path":{"wheel":{"at":[4,0,3],"from":0.3,"by":1.5}},"gait":{"shuttle":{"travel":240,"rest":60}}"#,
        );
        for clock in [0, 47, 133] {
            let mut thing = swing.clone();
            thing.motion.as_mut().unwrap().clock = clock;
            let all = parts(&thing, 5.0);
            assert!(all.iter().all(|(name, _)| !name.starts_with("clockwork")));
            for (_, rope) in all.iter().filter(|(name, _)| *name == "cradle.rope") {
                let place = rope.place(&thing, 0.4);
                let (end, start) = (place.w_axis, place * Vec3::Y.extend(1.0));
                let from = vec3(thing.motion.unwrap().place(0.4)) + CORNER;
                assert!((end.y - from.y).abs() < 1e-4 && (start.y - 4.77).abs() < 1e-4);
                assert!((end.distance(start) - 4.42).abs() < 1e-4);
            }
            let mut thing = table.clone();
            thing.motion.as_mut().unwrap().clock = clock;
            let (_, pose) = thing.deck(0.4).unwrap();
            let mark = Part::Deck.place(&thing, 0.4).transform_point3(Vec3::Z);
            let there = vec3(pose.place(shade_sim::math::p3(0.0, 0.0, 1.0)));
            assert!(mark.distance(there) < 1e-5);
        }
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
