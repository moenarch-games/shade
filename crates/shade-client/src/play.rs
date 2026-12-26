//! The game as it is played: input to ticks, ticks to a picture. The simulation runs at its own
//! rate; what is shown lies between its last two states.

use crate::audio::Sounds;
use crate::camera::Camera;
use crate::controls::{self, Controls};
use crate::figure::{Doing, Figure};
use crate::gpu::Gpu;
use crate::hud::{Button, Hud, Prompt, Shown};
use crate::release::Release;
use crate::session::{Place, Session};
use crate::settings::{Setting, Settings};
use crate::stage::{Stage, lamps, top_of, vec3};
use crate::store::{self, Kept};
use render_engine::glam::{Vec2, Vec3};
use render_engine::scene::{
    Ambient, Camera as Lens, Scene, ShadowFilter, ShadowMapSizes, Tonemapping,
};
use shade_sim::game::CROSSING;
use shade_sim::motion::{Gait, Path};
use shade_sim::props::Handling;
use shade_sim::{Event, Game, Input, Level, Mode, Refusal, TICK};
use web_time::Duration;
use winit::keyboard::KeyCode;

/// How much of a frame the next room's forge may take.
const FORGE_SHARE: Duration = Duration::from_millis(5);
/// While the player waits for it, it may take more.
const FORGE_ALL: Duration = Duration::from_millis(24);
/// Seconds after getting out before the next room comes.
const AFTER: f32 = 1.8;
/// Seconds a notice stays, and the lesson after the player's first change or crossing.
const NOTICE: f32 = 2.6;

/// What of a tick is drawn.
#[derive(Clone, Copy)]
struct Snap {
    /// The figure's feet in the room: in the wall, where it stepped in or comes out.
    at: Vec3,
    /// Its feet on the wall.
    foot: Vec3,
    facing: Vec3,
    /// How far it is in which wall.
    inside: Option<(usize, f32)>,
}

impl Snap {
    fn of(game: &Game, stood: Vec3) -> Self {
        let figure = game.figure();
        let (x, z) = figure.facing;
        let foot = |wall: usize| vec3(game.walls()[wall].point(game.on_wall(), 0.0));
        let (at, foot, inside) = match game.mode() {
            Mode::Room => (vec3(figure.at), vec3(figure.at), None),
            Mode::Wall(wall) => (stood, foot(wall), Some((wall, 1.0))),
            Mode::Crossing { wall, into, left } => {
                let share = f32::from(left) / f32::from(CROSSING);
                let at = if into { stood } else { vec3(figure.at) };
                let share = if into { 1.0 - share } else { share };
                (at, foot(wall), Some((wall, share)))
            }
        };
        Self {
            at,
            foot,
            facing: Vec3::new(x, 0.0, z),
            inside,
        }
    }

    /// What lies between this and the next; a jump from place to place is not blended.
    fn towards(self, next: Self, share: f32) -> Self {
        let mix = |a: Vec3, b: Vec3| {
            if a.distance(b) < 0.6 {
                a.lerp(b, share)
            } else {
                b
            }
        };
        let inside = match (self.inside, next.inside) {
            (Some((a, from)), Some((b, to))) if a == b => Some((b, from + (to - from) * share)),
            (Some((a, from)), None) => Some((a, from * (1.0 - share))),
            (None, Some((b, to))) => Some((b, to * share)),
            _ => next.inside,
        };
        let turned = self.facing.lerp(next.facing, share);
        Self {
            at: mix(self.at, next.at),
            foot: if next.inside.is_some() {
                mix(self.foot, next.foot)
            } else {
                self.foot
            },
            facing: turned.normalize_or(next.facing),
            inside,
        }
    }

    /// Where it is, as far as the eye that follows it is concerned.
    fn seen(&self) -> Vec3 {
        let share = self.inside.map_or(0.0, |(_, share)| share);
        self.at.lerp(self.foot, share)
    }
}

pub struct Play {
    session: Session,
    stage: Stage,
    camera: Camera,
    figure: Figure,
    hud: Hud,
    controls: Controls,
    settings: Settings,
    sounds: Option<Sounds>,
    /// Whether progress is kept.
    kept: bool,
    last: Snap,
    now: Snap,
    /// Where the player stood before it went into the wall.
    stood: Vec3,
    /// Presses that no tick has seen yet.
    pressed: Input,
    /// Seconds the simulation owes.
    owed: f32,
    seconds: f32,
    solved_for: f32,
    /// Seconds until the lesson is gone; none while the player has not done anything yet.
    lesson: Option<f32>,
    notice: Option<(String, f32)>,
    menu: bool,
    binding: Option<usize>,
    typed: Option<String>,
    pointer: Vec2,
    density: f32,
    /// How much of the figure's way is turned smoothly.
    facing: Vec3,
    changes: u32,
}

impl Play {
    pub fn new(gpu: &mut Gpu, place: Place, sounds: Option<Sounds>, kept: bool) -> Self {
        let session = Session::new(place);
        let mut stage = Stage::new(&mut gpu.world);
        stage.begin(&mut gpu.world, &session.game);
        let stood = vec3(session.game.figure().at);
        let snap = Snap::of(&session.game, stood);
        let profile = kept.then(|| store::read(Kept::Keys)).flatten();
        let profile = profile.and_then(|json| serde_json::from_str(&json).ok());
        let mut this = Self {
            session,
            stage,
            camera: Camera::new(),
            figure: Figure::default(),
            hud: Hud::default(),
            controls: Controls::new(profile),
            settings: Settings::open(kept),
            sounds,
            kept,
            last: snap,
            now: snap,
            stood,
            pressed: Input::default(),
            owed: 0.0,
            seconds: 0.0,
            solved_for: 0.0,
            lesson: None,
            notice: None,
            menu: false,
            binding: None,
            typed: None,
            pointer: Vec2::ZERO,
            density: 1.0,
            facing: snap.facing,
            changes: 0,
        };
        this.entered();
        this
    }

    /// The player is in a new room.
    fn entered(&mut self) {
        let place = self.session.place;
        #[cfg(target_arch = "wasm32")]
        crate::web::remember(place.seed, place.number + 1);
        if self.kept {
            let _ = store::write(Kept::Progress, &place.write());
        }
        crate::log(&format!(
            "seed {}, room {}: level {}, forged in {} ms",
            place.seed,
            place.number + 1,
            place.level().0,
            self.session.forged_in.as_millis()
        ));
        self.camera.cut();
        self.camera.home();
        self.begun();
    }

    /// The room begins, new or anew.
    fn begun(&mut self) {
        self.stood = vec3(self.session.game.figure().at);
        self.now = Snap::of(&self.session.game, self.stood);
        self.last = self.now;
        self.facing = self.now.facing;
        self.solved_for = 0.0;
        self.owed = 0.0;
        self.lesson = None;
        self.changes = 0;
        self.pressed = Input::default();
    }

    fn go(&mut self, place: Place) {
        self.session.go(place);
        self.menu = false;
    }

    pub fn controls(&mut self) -> &mut Controls {
        &mut self.controls
    }

    pub fn set_density(&mut self, density: f32) {
        self.density = density;
    }

    pub fn unlock_sound(&mut self) {
        if let Some(sounds) = &mut self.sounds {
            sounds.unlock();
        }
    }

    pub fn point(&mut self, at: Vec2) {
        self.pointer = at;
    }

    /// Looks about by a drag over `by` of the frame's height.
    pub fn drag(&mut self, by: Vec2) {
        let speed = self.settings.share(Setting::Look);
        self.camera
            .turn(Vec2::new(-by.x, by.y) * std::f32::consts::FRAC_PI_2 * speed);
    }

    pub fn zoom(&mut self, notches: f32) {
        self.camera.zoom(notches);
    }

    /// A click at `at`; whether the HUD took it.
    pub fn press(&mut self, at: Vec2) -> bool {
        self.pointer = at;
        let Some(button) = self.hud.button(at) else {
            self.typed = None;
            return false;
        };
        match button {
            Button::Panel => {}
            Button::Action(action) => self.act(action),
            Button::Seed => self.ask_seed(),
            Button::First => self.go(Place {
                number: 0,
                ..self.session.place
            }),
            Button::Carried => self.go(Place {
                number: Level::first_of(Level::CARRIED),
                ..self.session.place
            }),
            Button::Moving => self.go(Place {
                number: Level::first_of(Level::MOVING),
                ..self.session.place
            }),
            Button::Option(setting, steps) => self.settings.step(setting, steps),
            Button::Bind(action) => self.binding = Some(action),
            Button::DefaultKeys => {
                self.controls.reset();
                self.binding = None;
                if self.kept {
                    store::clear(Kept::Keys);
                }
            }
        }
        true
    }

    fn ask_seed(&mut self) {
        #[cfg(target_arch = "wasm32")]
        if let Some(seed) = crate::web::ask_seed(self.session.place.seed) {
            self.go(Place { seed, number: 0 });
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.typed = Some(String::new());
        }
    }

    /// A key while something is typed or bound; whether it was for that.
    pub fn type_key(&mut self, code: KeyCode) -> bool {
        if let Some(action) = self.binding {
            self.binding = None;
            if code != KeyCode::Escape {
                let profile = self.controls.bind(controls::CATALOG[action].0, code);
                if self.kept
                    && let Ok(json) = serde_json::to_string(&profile)
                {
                    let _ = store::write(Kept::Keys, &json);
                }
            }
            return true;
        }
        let Some(typed) = &mut self.typed else {
            return false;
        };
        let name = format!("{code:?}");
        let digit = name
            .strip_prefix("Digit")
            .or_else(|| name.strip_prefix("Numpad"))
            .filter(|digit| digit.len() == 1);
        match (digit, code) {
            (Some(digit), _) if typed.len() < 9 => typed.push_str(digit),
            (_, KeyCode::Backspace) => {
                typed.pop();
            }
            (_, KeyCode::Enter | KeyCode::NumpadEnter) => {
                let seed = typed.parse();
                self.typed = None;
                if let Ok(seed) = seed {
                    self.go(Place { seed, number: 0 });
                }
            }
            (_, KeyCode::Escape) => self.typed = None,
            _ => {}
        }
        true
    }

    /// What a press does, by its action.
    fn act(&mut self, action: &str) {
        let play = |input: &mut Input| match action {
            controls::JUMP => input.jump = true,
            controls::CROSS => input.cross = true,
            controls::HOLD => input.hold = true,
            controls::TURN => input.turn = true,
            controls::REWIND => input.rewind = true,
            controls::RESTART => input.restart = true,
            _ => {}
        };
        match action {
            controls::MENU => {
                self.menu = !self.menu;
                self.binding = None;
            }
            controls::NEW_ROOM => self.go(Place {
                seed: crate::any_seed(),
                ..self.session.place
            }),
            controls::SHOW => self.show_way(),
            _ if !self.menu => {
                let mut pressed = self.pressed;
                play(&mut pressed);
                if pressed != self.pressed {
                    self.session.take_over();
                }
                self.pressed = pressed;
            }
            _ => {}
        }
    }

    /// Plays the forge's solution from the room's start.
    pub fn show_way(&mut self) {
        self.menu = false;
        self.session.show_way();
        self.begun();
    }

    /// What the player does in the next tick.
    #[allow(clippy::cast_possible_truncation)]
    fn input(&mut self) -> Input {
        if self.session.is_shown() {
            return self.session.next_shown().unwrap_or_default();
        }
        let (right, near) = if self.menu {
            (0.0, 0.0)
        } else {
            self.controls.way()
        };
        let in_wall = matches!(self.session.game.mode(), Mode::Wall(_));
        let (x, z) = if in_wall {
            (right, 0.0)
        } else {
            // As the room is looked at.
            let (sin, cos) = self.camera.yaw(self.session.game.room()).sin_cos();
            (right * cos + near * sin, near * cos - right * sin)
        };
        let whole = (x * x + z * z).sqrt().max(1.0);
        let hundredths = |v: f32| (v / whole * 100.0).round() as i8;
        let pressed = std::mem::take(&mut self.pressed);
        // The simulation finds the presses: a button is down in the tick of its press.
        Input {
            x: hundredths(x),
            z: hundredths(z),
            jump: pressed.jump || self.controls.is_held(controls::JUMP) && !self.menu,
            ..pressed
        }
    }

    /// Goes on by `seconds`.
    pub fn play(&mut self, gpu: &mut Gpu, seconds: f32) {
        self.seconds += seconds;
        self.controls.poll();
        for action in self.controls.take_pressed() {
            self.act(&action);
        }
        if self.controls.way() != (0.0, 0.0) && !self.menu {
            self.session.take_over();
        }
        let look = self.controls.look();
        let speed = 1.6 * seconds * self.settings.share(Setting::Look);
        self.camera.turn(Vec2::new(look.0, look.1) * speed);
        if !self.menu {
            self.owed += seconds;
        }
        let forging = if self.session.waiting {
            FORGE_ALL
        } else {
            FORGE_SHARE
        };
        if self.session.work(forging) {
            self.stage.begin(&mut gpu.world, &self.session.game);
            self.entered();
        }
        while self.owed >= TICK {
            self.owed -= TICK;
            self.tick();
        }
        if self.session.game.solved() && !self.session.waiting {
            self.solved_for += seconds;
            if self.solved_for > AFTER {
                self.session.go(self.session.place.next());
            }
        }
        if let Some((_, left)) = &mut self.notice {
            *left -= seconds;
        }
        self.notice.take_if(|(_, left)| *left <= 0.0);
        if let Some(left) = &mut self.lesson {
            *left -= seconds;
        }
        if let Some(sounds) = &mut self.sounds {
            sounds.set_volume(self.settings.share(Setting::Volume));
        }
        let share = (self.owed / TICK).clamp(0.0, 1.0);
        let snap = self.last.towards(self.now, share);
        self.camera.step(snap.seen(), snap.inside, seconds);
        self.facing = turn(self.facing, snap.facing, seconds);
    }

    fn tick(&mut self) {
        let input = self.input();
        let game = &mut self.session.game;
        let before = vec3(game.figure().at);
        let was_out = game.mode() == Mode::Room;
        let things = game.revision();
        let events = game.tick(input);
        if events.contains(&Event::SteppedIn) && was_out {
            self.stood = before;
        }
        self.last = self.now;
        self.now = Snap::of(game, self.stood);
        let moved = (self.now.seen() - self.last.seen()).with_y(0.0).length();
        let speed = if moved < 0.5 { moved / TICK } else { 0.0 };
        let held = game.held().map(|i| game.things()[i].prop().handling);
        let figure = *game.figure();
        let doing = match held {
            Some(Handling::Crank) => Doing::Cranking,
            Some(Handling::Push) => Doing::Pushing,
            _ if matches!(game.mode(), Mode::Crossing { .. }) => Doing::Standing,
            _ if !figure.grounded && figure.velocity.1 > 0.0 => Doing::Rising,
            _ if !figure.grounded => Doing::Falling,
            Some(_) => Doing::Carrying,
            None if speed > 0.25 => Doing::Walking,
            None => Doing::Standing,
        };
        self.figure.step(doing, speed, TICK);
        if events.contains(&Event::Landed) {
            self.figure.land();
        }
        let in_wall = matches!(game.mode(), Mode::Wall(_));
        let going = rhythm(game);
        let (steps, now_ms) = (self.figure.take_steps(), f64::from(self.seconds) * 1e3);
        if let Some(sounds) = &mut self.sounds {
            sounds.tick(&events, now_ms);
            for (kind, at) in going {
                sounds.cue(kind, Some(at), now_ms);
            }
            if steps > 0 {
                let kind = if in_wall { "step.wall" } else { "step.room" };
                sounds.cue(kind, Some(self.now.at), now_ms);
            }
            if game.revision() != things {
                match held {
                    Some(Handling::Crank) => sounds.cue("crank", Some(self.now.at), now_ms),
                    Some(Handling::Push) => sounds.cue("push", Some(self.now.at), now_ms),
                    _ => {}
                }
            }
        }
        for event in events {
            match event {
                Event::Refused(why) => self.notice = Some((refusal(why).to_owned(), NOTICE)),
                Event::Fell => {
                    self.notice = Some(("Back to where you stood".to_owned(), NOTICE));
                }
                Event::Squeezed => {
                    self.notice = Some(("The shadows closed on you".to_owned(), NOTICE));
                }
                Event::LetGo(_) | Event::Shutter(_) | Event::Turned(_) | Event::Started(_) => {
                    self.changes += 1;
                }
                Event::SteppedOut => {
                    self.lesson.get_or_insert(4.0);
                }
                _ => {}
            }
        }
    }

    /// What can be done here, named by its key.
    fn prompts(&self, size: Vec2) -> Vec<Prompt> {
        let game = &self.session.game;
        if self.menu || self.session.is_shown() || game.solved() || self.session.waiting {
            return Vec::new();
        }
        let aspect = size.x / size.y;
        let view = self.camera.view(game.room(), game.walls(), aspect);
        let named = |action: &str, what: &str, at: Option<Vec3>| Prompt {
            key: self.controls.name_of(action),
            what: what.to_owned(),
            at: at.and_then(|at| view.project(at, size)),
        };
        let ways = [controls::LEFT, controls::RIGHT].map(|a| self.controls.name_of(a));
        let along = |what: &str| Prompt {
            key: ways.join(" "),
            what: what.to_owned(),
            at: None,
        };
        let mut prompts = Vec::new();
        match (game.mode(), game.held()) {
            (Mode::Wall(_), _) => {
                prompts.push(along("Run"));
                prompts.push(named(controls::JUMP, "Jump", None));
                if game.can_cross().is_ok() {
                    prompts.push(named(controls::CROSS, "Step out here", None));
                }
            }
            (Mode::Crossing { .. }, _) => {}
            (Mode::Room, Some(i)) => {
                let thing = &game.things()[i];
                match thing.prop().handling {
                    Handling::Crank => prompts.push(along("Crank the lamp")),
                    Handling::Carry => {
                        prompts.push(named(controls::HOLD, "Put it down", None));
                        return prompts;
                    }
                    _ => {
                        if !thing.swivel {
                            let all = [controls::AWAY, controls::NEAR];
                            let keys = all.map(|a| self.controls.name_of(a));
                            prompts.push(Prompt {
                                key: format!("{} {}", keys.join(" "), ways.join(" ")),
                                what: "Push and pull".to_owned(),
                                at: None,
                            });
                        }
                        if thing.prop().turns {
                            prompts.push(named(controls::TURN, "Turn it", None));
                        }
                    }
                }
                prompts.push(named(controls::HOLD, "Let go", None));
                if game.could_load() {
                    prompts.push(Prompt {
                        key: String::new(),
                        what: "Push it on: it goes up".to_owned(),
                        at: None,
                    });
                }
            }
            (Mode::Room, None) => {
                if let Some(i) = game.focus() {
                    let thing = &game.things()[i];
                    let what = match thing.prop().handling {
                        Handling::Carry => "Pick up",
                        Handling::Crank => "Take the crank",
                        Handling::Shutter => "Work the shutter",
                        Handling::Start if thing.prop().boxes.is_empty() => "Give it a push",
                        Handling::Start => "Start the clockwork",
                        Handling::Push if thing.on.is_some() => "Take it down",
                        _ if thing.swivel => "Hold, to turn it",
                        _ => "Take hold",
                    };
                    prompts.push(named(controls::HOLD, what, Some(top_of(game.things(), i))));
                }
                if game.entry().is_some() {
                    prompts.push(named(controls::CROSS, "Into the wall", None));
                }
            }
        }
        prompts
    }

    /// The kit has come: the room is furnished with it.
    pub fn stock(&mut self, gpu: &mut Gpu, release: Release) {
        self.stage
            .stock(&mut gpu.world, release, &self.session.game);
    }

    pub fn draw(&mut self, gpu: &mut Gpu) -> Result<(), String> {
        #[allow(clippy::cast_precision_loss)]
        let size = Vec2::new(gpu.size().0 as f32, gpu.size().1 as f32);
        let share = (self.owed / TICK).clamp(0.0, 1.0);
        let snap = self.last.towards(self.now, share);
        let game = &self.session.game;
        let view = self.camera.view(game.room(), game.walls(), size.x / size.y);
        let world = &mut gpu.world;
        // The picture lies between the last two ticks: the lamps, their shadows and the figure on them
        // are all shown as they were at the same moment.
        let early = f64::from(1.0 - share);
        self.stage
            .show(world, game, early, (self.camera.share, view.eye));
        let into = snap
            .inside
            .map(|(wall, share)| (&game.walls()[wall], snap.foot, share));
        self.stage
            .show_figure(world, &self.figure, (snap.at, self.facing), into);
        let playing = !self.session.is_shown() && !game.solved();
        let ghost = game.entry().filter(|_| playing && game.held().is_none());
        let ghost = ghost.map(|(wall, at)| {
            let wall = &game.walls()[wall];
            (wall, vec3(wall.point(at, 0.0)))
        });
        self.stage.show_ghost(world, &self.figure, ghost);
        let prompts = self.prompts(size);
        let game = &self.session.game;
        let lesson = lesson(self.session.place.level().0);
        self.hud.lay_out(
            &Shown {
                place: self.session.place,
                lesson,
                lesson_share: self.lesson.unwrap_or(1.0).clamp(0.0, 1.0),
                prompts: &prompts,
                notice: self
                    .notice
                    .as_ref()
                    .map(|(text, left)| (text.as_str(), left.min(1.0))),
                solved: game.solved(),
                waiting: self.session.waiting,
                shown: self.session.is_shown(),
                rewinds: game.rewinds(),
                in_wall: matches!(game.mode(), Mode::Wall(_)),
                menu: self.menu,
                binding: self.binding,
                typed: self.typed.as_deref(),
                pointer: self.pointer,
                controls: &self.controls,
                settings: &self.settings,
            },
            size,
            self.density,
        );
        if let Some(sounds) = &mut self.sounds {
            let forward = view.target - view.eye;
            sounds.pump(view.eye, forward.cross(Vec3::Y).normalize_or(Vec3::X));
        }
        let (point_lights, spot_lights) = lamps(game.things(), -early);
        let mut scene = Scene {
            camera: Lens {
                eye: view.eye,
                target: view.target,
                fov_y: view.fov_y,
                near: 0.3,
                ev100: 6.2,
                shadow_filter: ShadowFilter::Gaussian,
                tonemapping: Tonemapping::AcesFitted,
            },
            clear_color: Vec3::new(0.012, 0.012, 0.018),
            sun: None,
            moon: None,
            sky: None,
            point_lights,
            spot_lights,
            shadow_maps: ShadowMapSizes::default(),
            ambient: Ambient {
                color: Vec3::new(0.62, 0.70, 1.0),
                brightness: 70.0,
            },
            environment: None,
            fog: None,
            overlay: Vec::new(),
            time: self.seconds,
        };
        gpu.render(&mut scene, self.hud.items())
    }

    /// What the page and its checks can read (`window.shade`).
    pub fn state(&self, renderer: &str) -> String {
        let game = &self.session.game;
        let buttons: serde_json::Map<String, serde_json::Value> = self
            .hud
            .buttons()
            .map(|(button, at)| (format!("{button:?}"), serde_json::json!([at.x, at.y])))
            .collect();
        let at = game.figure().at;
        let on = game.on_wall();
        let mode = match game.mode() {
            Mode::Room => "room",
            Mode::Wall(_) => "wall",
            Mode::Crossing { .. } => "crossing",
        };
        serde_json::json!({
            "renderer": renderer,
            "seed": self.session.place.seed,
            "room": self.session.place.number + 1,
            "level": self.session.place.level().0,
            "forged_ms": self.session.forged_in.as_millis() as u64,
            "waiting": self.session.waiting,
            "mode": mode,
            "at": [at.x, at.y, at.z],
            "on_wall": [on.u, on.v],
            "grounded": game.figure().grounded,
            "can_cross": game.can_cross().is_ok(),
            "ticks": game.ticks(),
            "changes": self.changes,
            "solved": game.solved(),
            "shown": self.session.is_shown(),
            "menu": self.menu,
            "buttons": buttons,
        })
        .to_string()
    }
}

/// What the lamps that move by themselves sound like in this tick, and where: the clockwork ticks
/// twice a second as long as it runs, a trolley or a cart rolls, a pulley and a turning table click,
/// a pendulum or a platform passes its lowest point.
fn rhythm(game: &Game) -> Vec<(&'static str, Vec3)> {
    let mut all = Vec::new();
    for thing in game.things() {
        let Some(motion) = thing.motion.filter(|m| m.running && !m.waits) else {
            continue;
        };
        if motion.clock.is_multiple_of(30) && !thing.prop().boxes.is_empty() {
            all.push(("clock.tick", vec3(thing.at)));
        }
        let at = vec3(motion.place(0.0));
        match motion.gait {
            Gait::Round { period } => {
                let half = (period / 2).max(1);
                match motion.path {
                    Path::Swing { pushed, .. } => {
                        let since = if pushed { 0 } else { period / 4 };
                        if (motion.clock + since).is_multiple_of(half) {
                            all.push(("swing", at));
                        }
                    }
                    Path::Wheel { .. } if motion.clock.is_multiple_of(20) => {
                        all.push(("wheel", at));
                    }
                    _ => {}
                }
            }
            _ if !motion.goes() => {}
            _ if matches!(motion.path, Path::Wheel { .. }) => {
                if motion.clock.is_multiple_of(20) {
                    all.push(("wheel", at));
                }
            }
            _ if thing.kind == "carrier.hoist" => {
                if motion.clock.is_multiple_of(24) {
                    all.push(("pulley", at));
                }
            }
            // A cart is heavier than a trolley, and goes over the joints of its track.
            _ if thing.prop().deck.is_some() => {
                if motion.clock.is_multiple_of(12) {
                    all.push(("cart", at));
                }
            }
            _ if motion.clock.is_multiple_of(9) => all.push(("roll", at)),
            _ => {}
        }
    }
    all
}

/// Turns towards a facing the shorter way about, not at once.
fn turn(from: Vec3, to: Vec3, seconds: f32) -> Vec3 {
    let (a, b) = (from.x.atan2(from.z), to.x.atan2(to.z));
    let off = (b - a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU);
    let off = off - std::f32::consts::PI;
    let yaw = a + off * (1.0 - (-16.0 * seconds).exp());
    Vec3::new(yaw.sin(), 0.0, yaw.cos())
}

fn refusal(why: Refusal) -> &'static str {
    match why {
        Refusal::NoWall => "There is no plaster within reach",
        Refusal::NoLight => "The wall is dark here: you can only step into the light",
        Refusal::NoFooting => "There is nothing to stand on before the wall here",
        Refusal::NoRoom => "Something is in the way",
        Refusal::MidAir => "Stand still first",
        Refusal::Running => "It is on its way already",
    }
}

/// What a level is about, in a line.
fn lesson(level: u8) -> &'static str {
    match level {
        0 | 1 => "Step into the lit wall. In there, shadows are solid ground.",
        2 => "Move what casts the shadow, and the shadow moves.",
        3 => "Move the lamp: every shadow goes the other way.",
        4 => "A lower lamp throws a higher shadow.",
        5 => "Turned, the same thing casts another shadow.",
        6 => "Two shadows, one path.",
        7 => "Moonlight wipes out no lamp's shadow, but it casts its own.",
        8 => "The way may lead out of the wall, and in again.",
        16 => "Here the thing goes, not the lamp. Step up, wait for its shadow, and ride.",
        17 => "It turns: now a wall, now a bridge. Cross while the bridge is there.",
        18 => "What rises or swings takes its shadow along, and you on it.",
        19 => "You can step out of the wall onto what has come there.",
        20 => "Push a thing up onto it, and then set it going.",
        21 => "The lamp goes along, the thing goes up. Its shadow does both.",
        10 => "The lamp goes, and its shadows go the other way. Let one carry you.",
        11 => "As the lamp sinks, the shadow rises, and you with it.",
        12 => "Wind the clockwork, then be in the wall before the lamp sets off.",
        13 => "It comes round again. Wait for the moment.",
        14 => "Choose what stands in the light before you set it going.",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(x: f32, inside: Option<(usize, f32)>) -> Snap {
        Snap {
            at: Vec3::X * x,
            foot: Vec3::Y,
            facing: Vec3::X,
            inside,
        }
    }

    #[test]
    fn what_is_shown_lies_between_two_ticks_but_does_not_fly_across_the_room() {
        let half = snap(1.0, None).towards(snap(1.1, None), 0.5);
        assert!((half.at.x - 1.05).abs() < 1e-6);
        let back = snap(1.0, None).towards(snap(6.0, None), 0.5);
        assert!((back.at.x - 6.0).abs() < 1e-6);
        let into = snap(1.0, Some((0, 0.2))).towards(snap(1.0, Some((0, 0.4))), 0.5);
        assert!((into.inside.unwrap().1 - 0.3).abs() < 1e-6);
        assert!((into.seen() - Vec3::X.lerp(Vec3::Y, 0.3)).length() < 1e-6);
    }

    #[test]
    fn it_turns_the_shorter_way() {
        let (from, to) = (Vec3::new(0.1, 0.0, -1.0), Vec3::new(-0.1, 0.0, -1.0));
        let next = turn(from.normalize(), to.normalize(), 0.02);
        assert!(next.z < -0.99, "{next}");
    }
}
