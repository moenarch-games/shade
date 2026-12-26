//! Rooms from seeds. The forge generates and tests: it draws a candidate, asks the [`plan`]ner
//! whether the untouched room is passable (then it is worthless), draws arrangements of what can
//! be moved until some let the player through (else it is not solvable, as far as one can see),
//! strips the best of them of every change it does without, and finally lets a [`Bot`] play that
//! solution in the real game. Only a room the bot has got out of is handed out.
//!
//! The work is cut into small [`Forge::work`] portions, so a client can forge the next room while
//! the player is in this one. A seed and a level fix the room on every platform.

mod carried;
mod moving;
mod store;

use crate::bot::{Act, Bot, Turn};
use crate::game::{Game, Input};
use crate::hash::mix;
use crate::math::{P3, p2, p3};
use crate::plan::{self, crossing, has_goal, reachable, stands};
use crate::room::{Fitting, Idea, Room, Side, Solid, Thing};
use crate::scene;
use crate::shadow::Wall;

/// How hard a room is: which ideas it needs. Levels past the last are like it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Level(pub u8);

impl Level {
    pub const LAST: Self = Self(22);
    /// The first one with lights that move.
    pub const MOVING: Self = Self(10);
    /// The first one with casts that move.
    pub const CARRIED: Self = Self(16);

    /// The level of room `number` (from 0) of the sequence that teaches the game.
    #[must_use]
    pub fn of_room(number: u32) -> Self {
        const LESSONS: [u8; 42] = [
            1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 7, 6, 8, 7, 8, 10, 10, 11, 11, 12, 12, 13, 13, 14, 15,
            14, 15, 16, 16, 17, 17, 18, 18, 19, 19, 20, 20, 21, 21, 22, 22,
        ];
        /// After the lessons everything mixes, the hard ones more often.
        const MIXED: [u8; 12] = [22, 15, 9, 20, 13, 19, 14, 22, 8, 18, 15, 11];
        let level = LESSONS.get(number as usize).copied();
        Self(level.unwrap_or(MIXED[number as usize % MIXED.len()]))
    }

    /// The first room of a sequence that is of this level or beyond: where the lights begin to move,
    /// say, or the things.
    #[must_use]
    pub fn first_of(level: Self) -> u32 {
        (0..).find(|&i| Self::of_room(i) >= level).unwrap_or(0)
    }

    /// The ideas a room of this level cannot do without.
    #[must_use]
    pub fn ideas(self) -> &'static [Idea] {
        match self.0 {
            0 | 1 => &[Idea::Cross],
            2 => &[Idea::Thing],
            3 => &[Idea::Lamp],
            4 => &[Idea::Height],
            5 => &[Idea::Turn],
            6 => &[Idea::Two],
            7 => &[Idea::Lights],
            8 => &[Idea::Twice],
            10 => &[Idea::Ride],
            11 => &[Idea::Rise],
            12 => &[Idea::Start],
            13 => &[Idea::Rhythm],
            14 => &[Idea::Start, Idea::Thing],
            16 => &[Idea::Travel, Idea::Ride],
            17 => &[Idea::Whirl],
            19 => &[Idea::Board],
            20 => &[Idea::Load, Idea::Start],
            21 => &[Idea::Both],
            // Rises, swings or grows (18), and everything mixed.
            _ => &[],
        }
    }

    /// The fewest changes a solution may have.
    fn least(self) -> usize {
        match self.0 {
            0 | 1 => 0,
            2..=5 => 1,
            _ => 2,
        }
    }

    /// How many arrangements are drawn for a candidate, and after how many without one that works
    /// it is given up. A turntable has only seven others.
    fn draws(self) -> (u32, u32) {
        match self.0 {
            5 => (40, 24),
            8 => (160, 48),
            _ => (200, 80),
        }
    }

    /// The least and greatest share of arrangements that may let the player through.
    fn band(self) -> (f64, f64) {
        match self.0 {
            2..=4 => (0.02, 0.45),
            5 => (0.01, 0.5),
            _ => (0.002, 0.25),
        }
    }
}

/// The seed of one room of the sequence `seed` stands for: every room of every sequence has its own.
#[must_use]
pub fn seed_of(seed: u64, number: u32) -> u64 {
    seed << 32 | u64::from(number)
}

/// Why a candidate was thrown away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reject {
    /// Its things did not fit into it.
    Crowded,
    /// Passable as it is, or (at level 1) not.
    Untouched,
    /// No drawn arrangement lets the player through, or too few.
    Unsolved,
    /// Too many do.
    Easy,
    /// It can be passed without its lesson, or with fewer changes than it should take.
    Shortcut,
    /// The bot could not carry the solution out.
    Clumsy,
    /// Passable with the light that moves held still somewhere.
    Still,
    /// Only with better timing than a player should need.
    Tight,
}

impl Reject {
    pub const ALL: [Self; 8] = [
        Self::Crowded,
        Self::Untouched,
        Self::Unsolved,
        Self::Easy,
        Self::Shortcut,
        Self::Clumsy,
        Self::Still,
        Self::Tight,
    ];
}

/// A finished room and how it is solved.
#[derive(Clone, Debug, PartialEq)]
pub struct Forged {
    pub room: Room,
    /// Which candidate it was, and which of its drawn arrangements solves it.
    pub attempt: u32,
    pub draw: u32,
    pub acts: Vec<Act>,
    /// What the bot did, tick by tick: a solution.
    pub tape: Vec<Input>,
    /// How many changes the solution takes: things moved, turned, cranked, opened.
    pub changes: usize,
    /// The share of the drawn arrangements that let the player through.
    pub share: f64,
}

/// A repeatable stream of random numbers.
#[derive(Clone, Debug)]
struct Dice(u64);

impl Dice {
    #[allow(clippy::cast_precision_loss)]
    fn unit(&mut self) -> f64 {
        self.0 = mix(self.0);
        (self.0 >> 11) as f64 / (1_u64 << 53) as f64
    }

    /// Between two lengths, in whole steps of 5 cm.
    fn between(&mut self, low: f64, high: f64) -> f64 {
        ((low + (high - low) * self.unit()) * 20.0).round() / 20.0
    }

    fn chance(&mut self, share: f64) -> bool {
        self.unit() < share
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[((self.unit() * of.len() as f64) as usize).min(of.len() - 1)]
    }
}

/// A candidate: the room and what the forge knows about its plan.
#[derive(Clone, Debug)]
struct Draft {
    room: Room,
    walls: Vec<Wall>,
    /// The part of the floor on which things are moved.
    floor: (P3, P3),
    /// The solids one starts on, gets to on the way, and has to get to.
    start: usize,
    middle: Option<usize>,
    goal: usize,
}

#[derive(Clone, Debug)]
struct Found {
    things: Vec<Thing>,
    /// The things to move before the first crossing, and on the ledge between two.
    first: Vec<usize>,
    then: Vec<usize>,
}

enum Stage {
    Draw,
    /// Drawing arrangements: how many, how many worked, the best and which that was.
    Search(Box<Draft>, u32, u32, Option<(Found, u32)>),
    /// The bot plays: draft, acts, bot, game, tape, share, changes.
    Play(Box<Playing>),
    /// A candidate whose light moves.
    Watch(Box<moving::Watch>),
}

struct Playing {
    room: Room,
    acts: Vec<Act>,
    bot: Bot,
    game: Game,
    tape: Vec<Input>,
    share: f64,
    changes: usize,
    draw: u32,
}

/// See the module.
pub struct Forge {
    seed: u64,
    level: Level,
    attempt: u32,
    dice: Dice,
    stage: Stage,
    rejected: [u32; 8],
    /// The draw that is known to solve the candidate to begin with.
    trusted: Option<u32>,
}

impl Forge {
    #[must_use]
    pub fn new(seed: u64, level: Level) -> Self {
        Self::from_attempt(seed, level, 0)
    }

    /// Starts at a candidate known to be good, to get the same room sooner.
    #[must_use]
    pub fn from_attempt(seed: u64, level: Level, attempt: u32) -> Self {
        Self {
            seed,
            level,
            attempt,
            dice: Dice(0),
            stage: Stage::Draw,
            rejected: [0; 8],
            trusted: None,
        }
    }

    /// The room at a place of a sequence: one of those the store knows to be good for its level, tested
    /// once more by the bot. It takes a moment instead of a search.
    #[must_use]
    pub fn of_place(seed: u64, number: u32) -> Self {
        let level = Level::of_room(number);
        let before = (0..number).filter(|&i| Level::of_room(i) == level).count();
        store::known(level, seed, before).unwrap_or_else(|| Self::new(seed_of(seed, number), level))
    }

    /// The `which`th room the store knows of a level.
    #[must_use]
    pub fn known(level: Level, which: usize) -> Option<Self> {
        store::room(level, which)
    }

    /// How many candidates were thrown away, by [`Reject::ALL`].
    #[must_use]
    pub fn rejected(&self) -> [u32; 8] {
        self.rejected
    }

    /// Counts on from what another forge threw away.
    pub fn count(&mut self, rejected: [u32; 8]) {
        self.rejected = rejected;
    }

    /// Works until a room is finished.
    #[must_use]
    pub fn finish(mut self) -> Forged {
        loop {
            if let Some(forged) = self.work() {
                return forged;
            }
        }
    }

    fn reject(&mut self, why: Reject) {
        self.rejected[why as usize] += 1;
        self.attempt += 1;
        self.trusted = None;
        self.stage = Stage::Draw;
    }

    /// Does a small piece of the work; the room when it is finished.
    pub fn work(&mut self) -> Option<Forged> {
        match std::mem::replace(&mut self.stage, Stage::Draw) {
            Stage::Draw => {
                let stream = u64::from(self.level.0) << 32 | u64::from(self.attempt);
                self.dice = Dice(mix(mix(self.seed) ^ stream));
                match self.draw() {
                    Ok(stage) => self.stage = stage,
                    Err(why) => self.reject(why),
                }
            }
            Stage::Search(draft, drawn, hits, best) => self.search(draft, drawn, hits, best),
            Stage::Play(playing) => return self.play(playing),
            Stage::Watch(watch) => return self.watch(watch),
        }
        None
    }

    fn watch(&mut self, mut watch: Box<moving::Watch>) -> Option<Forged> {
        match watch.work(&mut self.dice) {
            None => self.stage = Stage::Watch(watch),
            Some(moving::Verdict::Rejected(why)) => self.reject(why),
            Some(moving::Verdict::Good(good)) => {
                return Some(Forged {
                    room: good.room,
                    attempt: self.attempt,
                    draw: good.draw,
                    acts: good.acts,
                    tape: good.tape,
                    changes: good.changes,
                    share: good.share,
                });
            }
        }
        None
    }

    fn draw(&mut self) -> Result<Stage, Reject> {
        if self.level >= Level::MOVING {
            let (draft, board) = if self.level >= Level::CARRIED {
                let drawn = carried::draft(&mut self.dice, self.level).ok_or(Reject::Crowded)?;
                ((drawn.draft, drawn.solved), drawn.board)
            } else {
                let draft = moving::draft(&mut self.dice, self.level);
                (draft.ok_or(Reject::Crowded)?, None)
            };
            let watch = moving::Watch::new(draft, board, self.level, self.trusted);
            return Ok(Stage::Watch(Box::new(watch)));
        }
        let draft = draft(&mut self.dice, self.level).ok_or(Reject::Crowded)?;
        let Draft { room, walls, .. } = &draft;
        if self.trusted.is_some() && self.level.least() > 0 {
            return Ok(Stage::Search(Box::new(draft), 0, 0, None));
        }
        if self.level.least() > 0 {
            let open = reachable(room, walls, &room.things, room.start);
            // Nor is the ledge between two crossings to be had for nothing.
            let ledge = draft.middle.map(|i| room.solids[i].to.y);
            let given = |y: f64| open.iter().any(|s| s.to.y == y);
            if has_goal(room, &open) || ledge.is_some_and(given) {
                return Err(Reject::Untouched);
            }
            return Ok(Stage::Search(Box::new(draft), 0, 0, None));
        }
        // The first lesson: the way is there, but only through the wall.
        let on_foot = reachable(room, &[], &room.things, room.start);
        if has_goal(room, &on_foot)
            || crossing(room, walls, &room.things, draft.start, draft.goal).is_none()
        {
            return Err(Reject::Untouched);
        }
        let found = Found {
            things: room.things.clone(),
            first: Vec::new(),
            then: Vec::new(),
        };
        Ok(self.start_play(&draft, &found, 1.0, 0))
    }

    fn start_play(&self, draft: &Draft, found: &Found, share: f64, draw: u32) -> Stage {
        let mut room = draft.room.clone();
        room.ideas = ideas(&room, found, self.level);
        let act = |&i: &usize| {
            let to = &found.things[i];
            match &to.fitting {
                Some(Fitting::Rail { at, .. }) => Act::Crank { thing: i, at: *at },
                Some(Fitting::Window { .. }) => Act::Shutter { thing: i },
                None => Act::Put {
                    thing: i,
                    at: to.at,
                    turn: to.turn,
                },
            }
        };
        let mut acts: Vec<Act> = found.first.iter().map(act).collect();
        let mut from = draft.start;
        if let Some(middle) = draft.middle {
            acts.push(Act::Cross { from, onto: middle });
            acts.extend(found.then.iter().map(act));
            from = middle;
        }
        acts.push(Act::Cross {
            from,
            onto: draft.goal,
        });
        acts.push(Act::Walk {
            to: plan::goal_foot(&room),
        });
        Stage::Play(Box::new(Playing {
            bot: Bot::new(acts.iter().copied()),
            game: Game::new(room.clone()),
            tape: Vec::new(),
            share,
            changes: found.first.len() + found.then.len(),
            draw,
            room,
            acts,
        }))
    }

    fn search(
        &mut self,
        draft: Box<Draft>,
        mut drawn: u32,
        mut hits: u32,
        mut best: Option<(Found, u32)>,
    ) {
        if let Some(draw) = self.trusted {
            return self.trust(&draft, draw);
        }
        let (draws, patience) = self.level.draws();
        for _ in 0..4 {
            drawn += 1;
            let Some(things) = shuffled(&mut self.dice, &draft, 0.75) else {
                continue;
            };
            let Some(found) = solves(&draft, &things) else {
                continue;
            };
            hits += 1;
            if hits > 12 && best.is_some() {
                continue;
            }
            let found = stripped(&draft, found);
            let changes = |f: &Found| f.first.len() + f.then.len();
            if changes(&found) < self.level.least() || !teaches(&draft.room, &found, self.level) {
                return self.reject(Reject::Shortcut);
            }
            if best
                .as_ref()
                .is_none_or(|(best, _)| changes(&found) < changes(best))
            {
                best = Some((found, drawn - 1));
            }
        }
        if hits == 0 && drawn >= patience {
            return self.reject(Reject::Unsolved);
        }
        if drawn < draws {
            self.stage = Stage::Search(draft, drawn, hits, best);
            return;
        }
        let share = f64::from(hits) / f64::from(drawn);
        let (low, high) = self.level.band();
        let Some((best, draw)) = best.filter(|_| share >= low) else {
            return self.reject(Reject::Unsolved);
        };
        if share > high {
            return self.reject(Reject::Easy);
        }
        self.stage = self.start_play(&draft, &best, share, draw);
    }

    /// Takes the arrangement the store vouches for, without looking at the others.
    fn trust(&mut self, draft: &Draft, draw: u32) {
        let mut things = None;
        for _ in 0..=draw.min(self.level.draws().0) {
            things = shuffled(&mut self.dice, draft, 0.75);
        }
        let found = things.and_then(|things| solves(draft, &things));
        match found {
            Some(found) => {
                self.stage = self.start_play(draft, &stripped(draft, found), 0.0, draw);
            }
            None => self.reject(Reject::Unsolved),
        }
    }

    fn play(&mut self, mut playing: Box<Playing>) -> Option<Forged> {
        for _ in 0..60 {
            match playing.bot.next(&playing.game) {
                Ok(Turn::Do(input)) => {
                    playing.tape.push(input);
                    playing.game.tick(input);
                }
                Ok(Turn::Think) => {}
                Ok(Turn::Done) => break,
                Err(_) => {
                    self.reject(Reject::Clumsy);
                    return None;
                }
            }
            if playing.game.solved() {
                break;
            }
        }
        if playing.game.solved() {
            return Some(Forged {
                room: playing.room,
                attempt: self.attempt,
                draw: playing.draw,
                acts: playing.acts,
                tape: playing.tape,
                changes: playing.changes,
                share: playing.share,
            });
        }
        self.stage = Stage::Play(playing);
        None
    }
}

/// Which things differ, and whether a crossing or two lead to the goal with them so.
fn solves(draft: &Draft, things: &[Thing]) -> Option<Found> {
    let Draft { room, walls, .. } = draft;
    let changed: Vec<usize> = (0..things.len())
        .filter(|&i| things[i] != room.things[i])
        .collect();
    let Some(middle) = draft.middle else {
        crossing(room, walls, things, draft.start, draft.goal)?;
        return Some(Found {
            things: things.to_vec(),
            first: changed,
            then: Vec::new(),
        });
    };
    // What is worked from the ledge is changed there, the rest before.
    let ledge = |&i: &usize| things[i].fitting.is_some() && scene::grip(things, i).y > 0.5;
    let (then, first): (Vec<usize>, Vec<usize>) = changed.into_iter().partition(ledge);
    let mut before = things.to_vec();
    for &i in &then {
        before[i] = room.things[i].clone();
    }
    crossing(room, walls, &before, draft.start, middle)?;
    crossing(room, walls, things, middle, draft.goal)?;
    Some(Found {
        things: things.to_vec(),
        first,
        then,
    })
}

/// The solution without the changes it can do without.
fn stripped(draft: &Draft, mut found: Found) -> Found {
    let mut changed: Vec<usize> = found.first.clone();
    changed.extend(&found.then);
    for i in changed {
        let was = &draft.room.things[i];
        let mut without = vec![found.things.clone()];
        without[0][i] = was.clone();
        if found.things[i].turn != was.turn && found.things[i].at != was.at {
            // Moved but not turned, turned but not moved.
            let mut moved = found.things.clone();
            moved[i].turn = was.turn;
            without.push(moved);
            let mut turned = found.things.clone();
            turned[i].at = was.at;
            without.push(turned);
        }
        for things in without {
            let fits = things[i].fitting.is_some() || stands(&draft.room, &things, i, 0.05);
            if let (true, Some(less)) = (fits, solves(draft, &things)) {
                found = less;
                break;
            }
        }
    }
    found
}

/// What a solution makes use of.
fn ideas(room: &Room, found: &Found, level: Level) -> Vec<Idea> {
    let mut ideas = Vec::new();
    let (mut things, mut lights) = (0, 0);
    for &i in found.first.iter().chain(&found.then) {
        let (was, is) = (&room.things[i], &found.things[i]);
        let lamp = is.prop().light.is_some();
        match &is.fitting {
            Some(Fitting::Window { .. }) => lights += 1,
            Some(Fitting::Rail { from, to, .. }) => {
                let upright = (to.y - from.y).abs() > 0.5;
                ideas.push(if upright { Idea::Height } else { Idea::Lamp });
            }
            None if lamp => ideas.push(Idea::Lamp),
            None => {
                things += 1;
                if is.at != was.at {
                    ideas.push(Idea::Thing);
                }
                if is.turn != was.turn {
                    ideas.push(Idea::Turn);
                }
            }
        }
    }
    if things > 1 {
        ideas.push(Idea::Two);
    }
    if lights > 0 {
        ideas.push(Idea::Lights);
    }
    if level.0 == 8 {
        ideas.push(Idea::Twice);
    }
    ideas.push(Idea::Cross);
    ideas.sort_unstable();
    ideas.dedup();
    ideas
}

/// Whether the solution needs what the level is about.
fn teaches(room: &Room, found: &Found, level: Level) -> bool {
    let has = ideas(room, found, level);
    // A second crossing teaches nothing if the ledge has nothing to do.
    let used = level.0 != 8 || !found.then.is_empty();
    used && level.ideas().iter().all(|idea| has.contains(idea))
}

/// A box of the room, given along a wall: by its stretch along it, its heights and its distances.
fn boxed(wall: &Wall, u: (f64, f64), y: (f64, f64), d: (f64, f64)) -> (P3, P3) {
    let (a, b) = (wall.point(p2(u.0, y.0), d.0), wall.point(p2(u.1, y.1), d.1));
    (
        p3(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z)),
        p3(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z)),
    )
}

/// Everything loose in a new place, or as it was with a chance.
fn shuffled(dice: &mut Dice, draft: &Draft, change: f64) -> Option<Vec<Thing>> {
    let mut things = draft.room.things.clone();
    for i in 0..things.len() {
        // Without its window nothing leads on from the ledge between two crossings.
        let needed = draft.middle.is_some() && things[i].fitting.is_some();
        // A clockwork stays where it is.
        if things[i].motion.is_some()
            || things[i].on.is_some()
            || things[i].fixed
            || !(needed || dice.chance(change))
        {
            continue;
        }
        let swivel = things[i].swivel;
        match &mut things[i].fitting {
            Some(Fitting::Rail { at, .. }) => *at = dice.between(0.0, 1.0),
            Some(Fitting::Window { open, .. }) => *open = !*open,
            None if swivel => {
                things[i].turn = (things[i].turn + dice.pick(&[1, 2, 3, 4, 5, 6, 7])) % 8;
                if !stands(&draft.room, &things, i, 0.05) {
                    return None;
                }
            }
            None => {
                let turns = things[i].prop().turns;
                let mut fits = false;
                for _ in 0..8 {
                    things[i].at = somewhere(dice, draft.floor);
                    if turns && dice.chance(0.6) {
                        things[i].turn = dice.pick(&[0, 2, 4, 6]);
                    }
                    fits = stands(&draft.room, &things, i, 0.35);
                    if fits {
                        break;
                    }
                }
                if !fits {
                    return None;
                }
            }
        }
    }
    Some(things)
}

fn somewhere(dice: &mut Dice, (from, to): (P3, P3)) -> P3 {
    p3(
        dice.between(from.x, to.x),
        from.y,
        dice.between(from.z, to.z),
    )
}

/// The lamps and things of a level: names, and whether they can be moved.
fn cast_list(dice: &mut Dice, level: Level) -> (Vec<(&'static str, bool)>, bool) {
    const LAMPS: [&str; 3] = ["lamp.low", "lamp.stand", "lamp.mast"];
    const FREE_LAMPS: [&str; 4] = ["lamp.stand", "lamp.low", "lamp.lantern", "lamp.rail"];
    const PLAIN: [&str; 2] = ["crate", "drum"];
    const SHAPED: [&str; 3] = ["steps", "hand", "arch"];
    const ANY: [&str; 5] = ["crate", "drum", "steps", "hand", "arch"];
    let mut window = false;
    let list = match level.0 {
        0 | 1 => vec![
            (dice.pick(&LAMPS), false),
            (dice.pick(&ANY), false),
            (dice.pick(&ANY), false),
        ],
        2 => {
            let mut list = vec![
                (dice.pick(&LAMPS), false),
                (dice.pick(&["crate", "drum", "arch", "hand"]), true),
            ];
            if dice.chance(0.4) {
                list.push((dice.pick(&ANY), false));
            }
            list
        }
        3 => vec![
            (dice.pick(&FREE_LAMPS), true),
            (dice.pick(&ANY), false),
            (dice.pick(&ANY), false),
        ],
        4 => vec![
            ("lamp.mast", true),
            (dice.pick(&ANY), false),
            (dice.pick(&ANY), false),
        ],
        5 => vec![(dice.pick(&LAMPS), false), (dice.pick(&SHAPED), true)],
        6 => vec![
            (dice.pick(&LAMPS), false),
            (dice.pick(&ANY), true),
            (dice.pick(&ANY), true),
        ],
        7 | 8 => {
            window = true;
            let mut list = vec![(dice.pick(&LAMPS), false), (dice.pick(&ANY), true)];
            if dice.chance(0.5) {
                list.push((dice.pick(&PLAIN), true));
            }
            list
        }
        _ => {
            window = dice.chance(0.35);
            let lamp = dice.chance(0.6);
            let lamps = if lamp { &FREE_LAMPS[..] } else { &LAMPS[..] };
            let kind = dice.pick(lamps);
            let mut list = vec![
                (kind, lamp || kind == "lamp.mast"),
                (dice.pick(&SHAPED), true),
                (dice.pick(&ANY), dice.chance(0.8)),
            ];
            if dice.chance(0.3) {
                list.push(("lamp.stand", false));
            }
            list
        }
    };
    (list, window)
}

/// What the empty room of a candidate is to be like.
#[derive(Clone, Copy, Debug)]
struct Shape {
    /// The share of rooms with a gap in the floor instead of a ledge to get to.
    gaps: f64,
    /// A ledge on the way.
    twice: bool,
    /// How wide the gap and how high the ledge.
    width: (f64, f64),
    high: (f64, f64),
    /// The length of a room whose back wall matters.
    long: (f64, f64),
    /// The share of rooms with a second plaster wall.
    second: f64,
}

/// An empty room and where things may go in it.
struct Shell {
    draft: Draft,
    main: Side,
    wall: Wall,
    /// Along the main wall and away from it.
    length: f64,
    depth: f64,
    /// Whether the goal is at the main wall's far end.
    far: bool,
    /// How far along the start's floor goes.
    floor_end: f64,
}

impl Shell {
    /// A stretch of the main wall counted from the end where the player starts.
    fn along(&self, u: (f64, f64)) -> (f64, f64) {
        if self.far {
            u
        } else {
            (self.length - u.1, self.length - u.0)
        }
    }

    /// Somewhere on the floor, in a stretch along the main wall and one away from it.
    fn near(&self, dice: &mut Dice, u: (f64, f64), d: (f64, f64)) -> P3 {
        let (from, to) = boxed(&self.wall, self.along(u), (0.0, 0.0), d);
        somewhere(dice, (from, to))
    }
}

#[allow(clippy::too_many_lines)]
fn shell(dice: &mut Dice, shape: Shape) -> Shell {
    // The wall that matters.
    let main = if dice.chance(0.6) {
        Side::Back
    } else {
        dice.pick(&[Side::Left, Side::Right])
    };
    let height = dice.between(4.8, 6.0);
    let size = match main {
        Side::Back => p3(
            dice.between(shape.long.0, shape.long.1),
            height,
            dice.between(6.4, 8.4),
        ),
        _ => p3(dice.between(7.4, 9.4), height, dice.between(9.0, 11.0)),
    };
    // The doorway is in the wall at the main wall's end; never on the open side.
    let (far, door) = match main {
        Side::Back if dice.chance(0.5) => (true, Side::Right),
        Side::Back => (false, Side::Left),
        Side::Left => (true, Side::Back),
        Side::Right => (false, Side::Back),
    };
    let twice = shape.twice;
    let gap = !twice && dice.chance(shape.gaps);
    let mut room = Room {
        size,
        plaster: vec![main],
        bottom: if gap { -2.4 } else { 0.0 },
        solids: Vec::new(),
        things: Vec::new(),
        start: P3::default(),
        goal: (P3::default(), P3::default()),
        door,
        ideas: Vec::new(),
    };
    let wall = room.wall(main);
    let (length, depth) = match main {
        Side::Back => (size.x, size.z),
        _ => (size.z, size.x),
    };
    let along = |u: (f64, f64)| {
        if far { u } else { (length - u.1, length - u.0) }
    };
    let put = |solids: &mut Vec<Solid>, look: &str, u: (f64, f64), y, d| {
        let (from, to) = boxed(&wall, along(u), y, d);
        solids.push(Solid {
            look: look.to_owned(),
            from,
            to,
        });
        solids.len() - 1
    };
    let solids = &mut room.solids;
    let (start, mut middle) = (0, None);
    let base = -3.0;
    // How far along the start's floor goes, and the goal's stretch, height and depth.
    let (floor_end, goal_at, goal_y, goal_d);
    let goal;
    if gap {
        let landing = dice.between(1.9, 2.8);
        let width = dice.between(shape.width.0, shape.width.1);
        floor_end = length - landing - width;
        put(solids, "floor", (0.0, floor_end), (base, 0.0), (0.0, depth));
        goal = put(
            solids,
            "floor",
            (length - landing, length),
            (base, 0.0),
            (0.0, depth),
        );
        (goal_at, goal_y, goal_d) = ((length - 1.0, length), 0.0, (0.0, 2.4));
    } else {
        floor_end = length;
        put(solids, "floor", (0.0, length), (base, 0.0), (0.0, depth));
        let width = dice.between(1.7, 2.8);
        let high = dice.between(shape.high.0, shape.high.1);
        let out = dice.between(0.9, 1.3);
        goal = put(
            solids,
            "ledge",
            (length - width, length),
            (high - 0.22, high),
            (0.0, out),
        );
        (goal_at, goal_y, goal_d) = ((length - 0.9, length), high, (0.0, out));
    }
    if twice {
        let (width, high) = (dice.between(1.5, 2.2), dice.between(1.8, 2.4));
        let from = dice.between(0.0, length - 6.0);
        let out = dice.between(0.9, 1.2);
        middle = Some(put(
            solids,
            "ledge",
            (from, from + width),
            (high - 0.22, high),
            (0.0, out),
        ));
    }
    let (from, to) = boxed(&wall, along(goal_at), (goal_y - 0.2, goal_y + 0.4), goal_d);
    room.goal = (from, to);
    // The other plaster wall, where there is no door.
    let other = match main {
        Side::Back if door == Side::Right => Some(Side::Left),
        Side::Back => Some(Side::Right),
        _ => None,
    };
    if let Some(other) = other.filter(|_| dice.chance(shape.second)) {
        room.plaster.push(other);
    }
    let floor = boxed(
        &wall,
        along((0.7, floor_end - 0.7)),
        (0.0, 0.0),
        (0.7, depth - 0.7),
    );
    let draft = Draft {
        walls: room.walls(),
        room,
        floor,
        start,
        middle,
        goal,
    };
    Shell {
        draft,
        main,
        wall,
        length,
        depth,
        far,
        floor_end,
    }
}

/// Draws a candidate; none if its things do not fit into it.
fn draft(dice: &mut Dice, level: Level) -> Option<Draft> {
    let twice = level.0 == 8;
    let shape = Shape {
        gaps: 0.4,
        twice,
        width: (3.4, 4.8),
        high: if twice { (2.8, 3.5) } else { (1.9, 3.1) },
        long: (9.5, 13.0),
        second: 0.35,
    };
    let mut shell = shell(dice, shape);
    let (wall, length, depth, floor_end) = (shell.wall, shell.length, shell.depth, shell.floor_end);
    let (list, window) = cast_list(dice, level);
    for (kind, loose) in list {
        let lamp = kind.starts_with("lamp");
        // Lamps stand far from the wall, things between.
        let d = if lamp {
            (depth * 0.5, depth - 0.8)
        } else {
            (1.0, depth * 0.62)
        };
        let mut placed = false;
        for _ in 0..12 {
            let at = shell.near(dice, (0.7, floor_end.min(length) - 0.7), d);
            let mut thing = Thing {
                fixed: !loose,
                swivel: loose && level.0 == 5,
                ..Thing::new(kind, at)
            };
            if kind == "lamp.mast" {
                let foot = wall.foot(at).0.u;
                let crank = wall.point(p2(foot, 0.0), wall.foot(at).1 + 0.05);
                thing.fitting = Some(Fitting::Rail {
                    from: p3(at.x, 0.5, at.z),
                    to: p3(at.x, 3.2, at.z),
                    crank,
                    at: dice.between(0.0, 1.0),
                });
            } else if kind == "lamp.rail" {
                let (foot, off) = wall.foot(at);
                let y = dice.between(2.4, 3.4);
                let (a, b) = (0.8, length - 0.8);
                thing.fitting = Some(Fitting::Rail {
                    from: wall.point(p2(a, y), off),
                    to: wall.point(p2(b, y), off),
                    crank: wall.point(p2(foot.u, 0.0), off),
                    at: dice.between(0.0, 1.0),
                });
            } else if thing.prop().turns {
                thing.turn = dice.pick(&[0, 2, 4, 6]);
            }
            shell.draft.room.things.push(thing);
            let last = shell.draft.room.things.len() - 1;
            if stands(&shell.draft.room, &shell.draft.room.things, last, 0.35) {
                placed = true;
                break;
            }
            shell.draft.room.things.pop();
        }
        if !placed {
            return None;
        }
    }
    if window {
        let thing = shutter(dice, &shell)?;
        shell.draft.room.things.push(thing);
    }
    // The player starts away from the goal and clear of everything.
    let start_at = (0..20).find_map(|_| {
        let at = shell.near(dice, (0.6, (floor_end * 0.6).max(1.2)), (1.2, depth - 0.8));
        plan::is_free(&shell.draft.room, &shell.draft.room.things, at, 0.5, None).then_some(at)
    })?;
    shell.draft.room.start = start_at;
    Some(shell.draft)
}

/// A shuttered window, closed: high in the wall across from the main one's end or opposite it.
fn shutter(dice: &mut Dice, shell: &Shell) -> Option<Thing> {
    let Shell {
        draft,
        main,
        wall,
        far,
        ..
    } = shell;
    let (main, far) = (*main, *far);
    let side = match main {
        Side::Back if far => Side::Left,
        Side::Back => Side::Right,
        Side::Left => Side::Right,
        Side::Right => Side::Left,
    };
    if draft.room.plaster.contains(&side) {
        return None;
    }
    let plane = draft.room.wall(side);
    let run = plane.to.u;
    let (width, tall) = (dice.between(0.9, 1.5), dice.between(1.0, 1.6));
    let (u, v) = (dice.between(run * 0.35, run * 0.65), dice.between(1.6, 2.6));
    let (a, b) = (p2(u - width / 2.0, v), p2(u + width / 2.0, v + tall));
    let opening = [a, p2(b.u, a.v), b, p2(a.u, b.v)].map(|p| plane.point(p, 0.0));
    // The light outside: beyond the window, and further from the main wall.
    let middle = plane.point(p2(u, v + tall / 2.0), -dice.between(3.0, 6.0));
    let back = wall.normal * dice.between(0.5, 3.0);
    let source = middle + p3(0.0, dice.between(-0.4, 1.2), 0.0) + back;
    let handle = if let Some(ledge) = draft.middle {
        let solid = &draft.room.solids[ledge];
        let foot = (solid.from + solid.to) * 0.5;
        p3(foot.x, solid.to.y, foot.z)
    } else {
        plane.point(p2(u, 0.0), 0.35)
    };
    if draft.middle.is_none()
        && !plan::is_free(
            &draft.room,
            &draft.room.things,
            handle + p3(0.0, 0.0, 0.0),
            0.3,
            None,
        )
    {
        return None;
    }
    Some(Thing {
        fitting: Some(Fitting::Window {
            source,
            opening,
            handle,
            open: false,
        }),
        ..Thing::new("lamp.window", plane.point(p2(u, v), 0.0))
    })
}
