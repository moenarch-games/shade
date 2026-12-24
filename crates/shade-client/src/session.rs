//! Which room is being played and which comes next. Rooms are forged from the seed while the
//! player is in the one before, a few milliseconds a frame; the first rooms of the first seed are
//! begun at candidates known to be good, so that nobody waits for them.

use shade_sim::{Forge, Forged, Game, Input, Level};
use std::sync::Arc;
use web_time::{Duration, Instant};

/// The seed of who asks for none.
pub const FIRST_SEED: u32 = 1;
/// Which candidate of [`FIRST_SEED`]'s rooms is the good one, from
/// `cargo run --release -p shade-sim --example forge -- openings 1 16`. A wrong number only costs
/// time: the forge tests whatever it starts at.
const OPENINGS: [u32; 16] = [
    8, 4, 47, 49, 8, 15, 1, 14, 120, 5, 28, 151, 27, 686, 120, 2438,
];

/// A room's place: the seed of the sequence and its number in it, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub seed: u32,
    pub number: u32,
}

impl Place {
    pub fn next(self) -> Self {
        Self {
            number: self.number.saturating_add(1),
            ..self
        }
    }

    /// Read from what [`Self::write`] wrote.
    pub fn read(text: &str) -> Option<Self> {
        let (seed, number) = text.trim().split_once(' ')?;
        Some(Self {
            seed: seed.parse().ok()?,
            number: number.parse().ok()?,
        })
    }

    pub fn write(self) -> String {
        format!("{} {}", self.seed, self.number)
    }

    pub fn level(self) -> Level {
        Level::of_room(self.number)
    }

    fn forge(self) -> Forge {
        let known = OPENINGS.get(self.number as usize);
        let known = known.filter(|_| self.seed == FIRST_SEED).copied();
        let seed = shade_sim::forge::seed_of(u64::from(self.seed), self.number);
        Forge::from_attempt(seed, self.level(), known.unwrap_or(0))
    }
}

/// A room on its way.
struct Order {
    place: Place,
    forge: Forge,
    done: Option<Forged>,
    spent: Duration,
}

impl Order {
    fn new(place: Place) -> Self {
        Self {
            place,
            forge: place.forge(),
            done: None,
            spent: Duration::ZERO,
        }
    }

    fn work(&mut self, most: Duration) {
        let start = Instant::now();
        while self.done.is_none() && start.elapsed() < most {
            self.done = self.forge.work();
        }
        self.spent += start.elapsed();
    }
}

/// A room and the game in it.
pub struct Session {
    pub place: Place,
    pub game: Game,
    solution: Arc<Vec<Input>>,
    /// How far the solution has been shown, if it is being shown.
    shown: Option<usize>,
    order: Order,
    /// Whether the player waits for the order.
    pub waiting: bool,
    /// How long the present room took to forge.
    pub forged_in: Duration,
}

impl Session {
    pub fn new(place: Place) -> Self {
        let mut order = Order::new(place);
        order.work(Duration::MAX);
        let forged = order.done.take().expect("it works until it is done");
        Self {
            place,
            game: Game::new(forged.room),
            solution: Arc::new(forged.tape),
            shown: None,
            order: Order::new(place.next()),
            waiting: false,
            forged_in: order.spent,
        }
    }

    /// Asks for another room; [`Self::work`] says when it is there.
    pub fn go(&mut self, place: Place) {
        if self.order.place != place {
            self.order = Order::new(place);
        }
        self.waiting = true;
    }

    /// Goes on with the next room for up to `most`; true when the player has just got into it.
    pub fn work(&mut self, most: Duration) -> bool {
        self.order.work(most);
        if !self.waiting {
            return false;
        }
        let Some(forged) = self.order.done.take() else {
            return false;
        };
        self.place = self.order.place;
        self.forged_in = self.order.spent;
        self.game = Game::new(forged.room);
        self.solution = Arc::new(forged.tape);
        self.shown = None;
        self.waiting = false;
        self.order = Order::new(self.place.next());
        true
    }

    /// Starts the room over and plays the forge's solution in it.
    pub fn show_way(&mut self) {
        self.game = Game::new(self.game.room().clone());
        self.shown = Some(0);
    }

    pub fn is_shown(&self) -> bool {
        self.shown.is_some()
    }

    /// Leaves the rest to the player.
    pub fn take_over(&mut self) {
        self.shown = None;
    }

    /// The solution's next input, while it is shown.
    pub fn next_shown(&mut self) -> Option<Input> {
        let at = self.shown?;
        let input = self.solution.get(at).copied();
        self.shown = input.map(|_| at + 1);
        input
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_room_is_made_meanwhile_and_every_room_shows_its_way() {
        let start = Place {
            seed: FIRST_SEED,
            number: 0,
        };
        let mut session = Session::new(start);
        session.show_way();
        while let Some(input) = session.next_shown() {
            session.game.tick(input);
        }
        assert!(session.game.solved() && !session.is_shown());
        assert!(!session.work(Duration::from_millis(1)));
        session.go(start.next());
        while !session.work(Duration::from_millis(5)) {}
        assert_eq!(session.place.number, 1);
        assert!(!session.game.solved());
    }
}
