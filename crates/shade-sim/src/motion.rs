//! What moves by itself: a lamp on its rail, a hoist, a pendulum, a lantern that turns; a cart, a
//! turning table, a platform that rises or swings with what stands on it. Where it is is a function of its clock alone, a whole number of ticks, so a moment of a room can be kept,
//! taken back and looked ahead at exactly.

use crate::math::{P3, p3};
use serde::{Deserialize, Serialize};

/// The way something goes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Path {
    /// From one point to another: a trolley's rail, a hoist's chain.
    Line { from: P3, to: P3 },
    /// About a pivot, `length` below it, as far as `reach` (radians) to either side along the
    /// level direction `along`.
    Swing {
        pivot: P3,
        length: f64,
        reach: f64,
        along: P3,
        /// Whether it hangs straight down at first and is pushed off from there, towards `along`;
        /// else it starts from its far side.
        #[serde(default)]
        pushed: bool,
    },
    /// Round and round about the vertical at one point: a lantern with one open side, `open` wide
    /// to either side and up and down, as tangents.
    Turn { at: P3, open: (f64, f64) },
    /// About the vertical at one point, from the angle `from` on by the angle `by` (radians).
    Wheel { at: P3, from: f64, by: f64 },
}

/// How it goes along its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Gait {
    /// There and back for ever: so many ticks each way, and a rest at either end.
    Shuttle { travel: u32, rest: u32 },
    /// To the other end and no farther, each time it is started: the clockwork ticks for `lead`,
    /// then it goes.
    Once { lead: u32, travel: u32 },
    /// Swinging or turning, so many ticks a round.
    Round { period: u32 },
}

/// Something's motion, and how far it is in it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Motion {
    pub path: Path,
    pub gait: Gait,
    /// Ticks into its round or run.
    #[serde(default)]
    pub clock: u32,
    #[serde(default)]
    pub running: bool,
    /// Whether the next run, or this one, leads back from the far end.
    #[serde(default)]
    pub back: bool,
    /// Something stood in its way in the last tick, and it waited.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waits: bool,
}

/// Slow at both ends: 0 to 1 as `x` goes from 0 to 1.
fn eased(x: f64) -> f64 {
    x * x * (3.0 - 2.0 * x)
}

impl Motion {
    /// The ticks of a round, or of a whole run.
    #[must_use]
    pub fn length(&self) -> u32 {
        match self.gait {
            Gait::Shuttle { travel, rest } => 2 * (travel + rest),
            Gait::Once { lead, travel } => lead + travel,
            Gait::Round { period } => period,
        }
    }

    /// Whether it goes on for ever once it goes.
    #[must_use]
    pub fn repeats(&self) -> bool {
        !matches!(self.gait, Gait::Once { .. })
    }

    /// Goes on by so many ticks, if it runs.
    pub fn advance(&mut self, ticks: u32) {
        self.waits = false;
        if !self.running {
            return;
        }
        self.clock += ticks;
        if self.repeats() {
            self.clock %= self.length();
        } else if self.clock >= self.length() {
            self.clock = 0;
            self.running = false;
            self.back = !self.back;
        }
    }

    /// The same held still at a share of its way, there or back or round.
    #[must_use]
    pub fn held(mut self, share: f64) -> Self {
        let ticks = |ticks: u32| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let at = (f64::from(ticks) * share).round() as u32;
            at
        };
        self.running = false;
        self.clock = match self.gait {
            Gait::Shuttle { travel, .. } => ticks(travel),
            Gait::Once { lead, travel } => lead + ticks(travel),
            Gait::Round { period } => ticks(period),
        };
        self
    }

    /// Starts it, unless it runs.
    pub fn start(&mut self) -> bool {
        !std::mem::replace(&mut self.running, true)
    }

    /// Whether it is on its way at this moment, not waiting at an end or before its run.
    #[must_use]
    pub fn goes(&self) -> bool {
        self.running
            && match self.gait {
                Gait::Shuttle { travel, rest } => self.clock % (travel + rest) < travel,
                Gait::Once { lead, .. } => self.clock >= lead,
                Gait::Round { .. } => true,
            }
    }

    /// How far along its line it is, or through its round, `late` ticks after its clock (the
    /// moments between two ticks are only for showing).
    #[must_use]
    pub fn share(&self, late: f64) -> f64 {
        let clock = f64::from(self.clock)
            + if self.running && !self.waits {
                late
            } else {
                0.0
            };
        match self.gait {
            Gait::Shuttle { travel, rest } => {
                let (travel, rest) = (f64::from(travel), f64::from(rest));
                let leg = travel + rest;
                if clock < leg {
                    eased((clock / travel).clamp(0.0, 1.0))
                } else {
                    1.0 - eased(((clock - leg) / travel).clamp(0.0, 1.0))
                }
            }
            Gait::Once { lead, travel } => {
                let gone = (clock - f64::from(lead)) / f64::from(travel);
                let gone = eased(gone.clamp(0.0, 1.0));
                if self.back { 1.0 - gone } else { gone }
            }
            Gait::Round { period } => clock / f64::from(period),
        }
    }

    /// Where it is, `late` ticks after its clock.
    #[must_use]
    pub fn place(&self, late: f64) -> P3 {
        self.path.at(self.share(late))
    }

    /// The angle a swinging or turning one stands at, `late` ticks after its clock.
    #[must_use]
    pub fn angle(&self, late: f64) -> f64 {
        self.path.angle(self.share(late))
    }

    /// The open side of a turning lantern, as the corners of a window its light has to pass.
    #[must_use]
    pub fn opening(&self, late: f64) -> Option<[P3; 4]> {
        /// How far from the flame the open side is.
        const OFF: f64 = 0.16;
        let Path::Turn { at, open } = self.path else {
            return None;
        };
        let angle = self.angle(late);
        let (sin, cos) = (libm::sin(angle), libm::cos(angle));
        let corner = |x: f64, y: f64| {
            let (x, y) = (x * open.0 * OFF, y * open.1 * OFF);
            at + p3(OFF * sin + x * cos, y, OFF * cos - x * sin)
        };
        Some([
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, 1.0),
        ])
    }
}

impl Path {
    /// The point at a share of the way or of the round.
    #[must_use]
    pub fn at(&self, share: f64) -> P3 {
        match *self {
            Self::Line { from, to } => from.lerp(to, share),
            Self::Swing {
                pivot,
                length,
                along,
                ..
            } => {
                let angle = self.angle(share);
                pivot + along * (length * libm::sin(angle))
                    - p3(0.0, length * libm::cos(angle), 0.0)
            }
            Self::Turn { at, .. } | Self::Wheel { at, .. } => at,
        }
    }

    /// The angle at a share of the round: a pendulum starts at its far side.
    #[must_use]
    pub fn angle(&self, share: f64) -> f64 {
        let round = share * std::f64::consts::TAU;
        match *self {
            Self::Line { .. } => 0.0,
            Self::Swing {
                reach,
                pushed: true,
                ..
            } => reach * libm::sin(round),
            Self::Swing { reach, .. } => reach * libm::cos(round),
            Self::Wheel { from, by, .. } => from + by * share,
            Self::Turn { .. } => round,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: Path = Path::Line {
        from: P3 {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        },
        to: P3 {
            x: 5.0,
            y: 2.0,
            z: 3.0,
        },
    };

    fn motion(path: Path, gait: Gait) -> Motion {
        Motion {
            path,
            gait,
            clock: 0,
            running: true,
            back: false,
            waits: false,
        }
    }

    #[test]
    fn a_shuttle_goes_there_rests_and_comes_back() {
        let mut shuttle = motion(
            LINE,
            Gait::Shuttle {
                travel: 100,
                rest: 20,
            },
        );
        let mut at = |ticks: u32| {
            shuttle.advance(ticks);
            shuttle.place(0.0).x
        };
        assert_eq!([at(0), at(50), at(50), at(20)], [1.0, 3.0, 5.0, 5.0]);
        assert_eq!([at(50), at(50), at(20)], [3.0, 1.0, 1.0]);
        assert_eq!(shuttle.clock, 0);
    }

    #[test]
    fn a_run_waits_goes_once_and_the_next_one_leads_back() {
        let gait = Gait::Once {
            lead: 30,
            travel: 60,
        };
        let mut run = motion(LINE, gait);
        run.advance(30);
        assert!(run.place(0.0).x == 1.0 && run.goes());
        run.advance(60);
        assert!(!run.running && run.place(0.0).x == 5.0);
        run.advance(500);
        assert_eq!(run.place(0.0).x, 5.0);
        assert!(run.start() && !run.start());
        run.advance(60);
        assert_eq!(run.place(0.0).x, 3.0);
        run.advance(30);
        assert_eq!(run.place(0.0).x, 1.0);
    }

    #[test]
    fn a_pendulum_swings_through_its_lowest_point_and_a_lantern_turns() {
        let mut swing = motion(
            Path::Swing {
                pivot: p3(0.0, 5.0, 2.0),
                length: 3.0,
                reach: 0.5,
                along: p3(1.0, 0.0, 0.0),
                pushed: false,
            },
            Gait::Round { period: 400 },
        );
        assert!(swing.place(0.0).x > 1.4);
        swing.advance(100);
        assert!(swing.place(0.0).x.abs() < 1e-9 && (swing.place(0.0).y - 2.0).abs() < 1e-9);
        let mut lantern = motion(
            Path::Turn {
                at: p3(0.0, 1.0, 0.0),
                open: (1.0, 1.0),
            },
            Gait::Round { period: 400 },
        );
        let middle = |m: &Motion| m.opening(0.0).unwrap().iter().map(|p| p.x).sum::<f64>() / 4.0;
        assert!(middle(&lantern).abs() < 1e-9);
        lantern.advance(100);
        assert!((middle(&lantern) - 0.16).abs() < 1e-9);
    }

    #[test]
    fn a_table_turns_a_quarter_and_back_and_what_waits_stands_still_between_ticks() {
        let wheel = Path::Wheel {
            at: p3(0.0, 0.0, 0.0),
            from: 0.5,
            by: 1.0,
        };
        let gait = Gait::Shuttle {
            travel: 100,
            rest: 20,
        };
        let mut table = motion(wheel, gait);
        table.advance(110);
        assert_eq!(table.angle(0.0), 1.5);
        table.advance(60);
        assert_eq!(table.angle(0.0), 1.0);
        assert!(table.angle(-0.5) > 1.0);
        table.waits = true;
        assert_eq!(table.angle(-0.5), 1.0);
        table.advance(1);
        assert!(!table.waits && table.angle(0.0) < 1.0);
    }
}
