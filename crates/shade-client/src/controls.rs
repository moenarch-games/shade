//! Keys and gamepad buttons over the shared `input-bindings` runtime: the catalog of actions with
//! its default strokes, the player's own bindings on top, held actions and presses out. The sticks
//! are analog.

use crate::gamepad;
use input_bindings_core::{
    ActionDefinition, ActionRegistry, AnalogActionKind, AnalogInputController, AnalogValue, Axis2D,
    Binding, DeviceClass, DeviceStroke, GamepadAnalogBinding, GamepadAnalogPoller, GamepadAxes,
    GamepadPoller, GamepadSnapshot, InputRuntime, InputRuntimeOptions, InputStroke, KeyMatch,
    KeyStroke, Modifiers, Profile, RepeatPolicy, RuntimeActionPhase, RuntimeDecision,
    SemanticControlState, WhenExpr, profile_from_bindings,
};
use winit::keyboard::KeyCode;

pub const LEFT: &str = "move.left";
pub const RIGHT: &str = "move.right";
pub const AWAY: &str = "move.away";
pub const NEAR: &str = "move.near";
pub const JUMP: &str = "act.jump";
pub const CROSS: &str = "act.cross";
pub const HOLD: &str = "act.hold";
pub const TURN: &str = "act.turn";
pub const REWIND: &str = "room.rewind";
pub const RESTART: &str = "room.restart";
pub const NEW_ROOM: &str = "room.new";
pub const SHOW: &str = "room.show";
pub const LOOK_LEFT: &str = "look.left";
pub const LOOK_RIGHT: &str = "look.right";
pub const MENU: &str = "menu.toggle";
const STICK: &str = "stick.move";
const LOOK: &str = "stick.look";

/// The actions: name, title, keys, gamepad buttons (as browsers number them).
pub const CATALOG: [(&str, &str, &[&str], &[u16]); 15] = [
    (LEFT, "Left", &["KeyA", "ArrowLeft"], &[14]),
    (RIGHT, "Right", &["KeyD", "ArrowRight"], &[15]),
    (AWAY, "Away", &["KeyW", "ArrowUp"], &[12]),
    (NEAR, "Nearer", &["KeyS", "ArrowDown"], &[13]),
    (JUMP, "Jump", &["Space"], &[0]),
    (CROSS, "Into the wall, and out", &["KeyF", "Enter"], &[3]),
    (HOLD, "Take hold, let go", &["KeyE"], &[2]),
    (TURN, "Turn what you hold", &["KeyQ"], &[1]),
    (REWIND, "Take back a step", &["KeyZ", "Backspace"], &[4]),
    (RESTART, "Start the room over", &["KeyR"], &[8]),
    (NEW_ROOM, "Another room", &["KeyN"], &[]),
    (SHOW, "Show me the way", &["KeyH"], &[]),
    (LOOK_LEFT, "Look from the left", &["Comma"], &[]),
    (LOOK_RIGHT, "Look from the right", &["Period"], &[]),
    (MENU, "Menu", &["Escape"], &[9]),
];

/// Keys resolve at once; nothing in the catalog waits for a second stroke.
const NO_CLOCK_MS: u64 = 0;

fn key(code: &str) -> InputStroke {
    InputStroke::Keyboard(KeyStroke {
        key: KeyMatch::Physical {
            value: code.to_owned(),
        },
        modifiers: Modifiers::default(),
    })
}

fn button(button: u16) -> InputStroke {
    InputStroke::Device(DeviceStroke::GamepadButton {
        button,
        threshold: 50,
        gamepad: None,
    })
}

fn registry() -> ActionRegistry {
    let actions = CATALOG.iter().map(|&(id, title, keys, buttons)| {
        let strokes = keys.iter().map(|code| key(code));
        let strokes = strokes.chain(buttons.iter().map(|&b| button(b)));
        ActionDefinition {
            id: id.to_owned(),
            title: title.to_owned(),
            description: None,
            category_path: vec![id.split('.').next().unwrap_or(id).to_owned()],
            repeat_policy: RepeatPolicy::Never,
            allowed_devices: vec![DeviceClass::Keyboard, DeviceClass::Gamepad],
            defaults: strokes
                .enumerate()
                .map(|(i, stroke)| Binding {
                    id: format!("{id}.{i}"),
                    action: id.to_owned(),
                    sequence: vec![stroke],
                    when: WhenExpr::Always,
                    priority: 0,
                })
                .collect(),
            provenance: None,
        }
    });
    ActionRegistry {
        actions: actions.collect(),
    }
}

pub struct Controls {
    runtime: InputRuntime,
    held: SemanticControlState,
    pressed: Vec<String>,
    buttons: GamepadPoller,
    sticks: GamepadAnalogPoller,
    analog: AnalogInputController,
    source: gamepad::Source,
    /// Whether the last thing pressed was on a gamepad: hints name its buttons then.
    pad: bool,
}

impl Controls {
    pub fn new(profile: Option<Profile>) -> Self {
        let registry = registry();
        let mut runtime =
            InputRuntime::new(registry.clone(), profile, InputRuntimeOptions::default());
        if !runtime.validation_report().valid {
            // Bindings from another time that no longer fit.
            runtime = InputRuntime::new(registry, None, InputRuntimeOptions::default());
        }
        let report = runtime.validation_report();
        assert!(
            report.valid,
            "the catalog is invalid: {:?}",
            report.diagnostics
        );
        let stick = |action: &str, x_axis, y_axis| GamepadAnalogBinding {
            action: action.to_owned(),
            gamepad: None,
            deadzone: Some(0.2),
            exponent: None,
            sensitivity: None,
            axes: GamepadAxes::Stick {
                x_axis,
                y_axis,
                invert_y: false,
            },
        };
        let kinds = [STICK, LOOK].map(|id| (id.to_owned(), AnalogActionKind::Axis2D));
        Self {
            buttons: GamepadPoller::new(runtime.effective_bindings()),
            sticks: GamepadAnalogPoller::new(vec![stick(STICK, 0, 1), stick(LOOK, 2, 3)]),
            analog: AnalogInputController::new(kinds).expect("two sticks"),
            runtime,
            held: SemanticControlState::new(),
            pressed: Vec::new(),
            source: gamepad::Source::new(),
            pad: false,
        }
    }

    pub fn key(&mut self, code: KeyCode, down: bool, repeat: bool) {
        let stroke = key(&format!("{code:?}"));
        let decisions = if down {
            self.pad = false;
            self.runtime.input_down(stroke, repeat, NO_CLOCK_MS)
        } else {
            self.runtime.input_up(&stroke, NO_CLOCK_MS)
        };
        self.apply(&decisions);
    }

    /// Reads the gamepads; once a frame.
    pub fn poll(&mut self) {
        let pads = self.source.read();
        self.read(&pads);
    }

    fn read(&mut self, pads: &[GamepadSnapshot]) {
        let decisions = self.buttons.poll(pads, &mut self.runtime, NO_CLOCK_MS);
        self.pad |= !decisions.is_empty();
        self.apply(&decisions);
        match self.sticks.poll(pads, &mut self.analog) {
            Ok(changes) => self.pad |= !changes.is_empty(),
            Err(error) => crate::log(&format!("gamepad: {error}")),
        }
    }

    /// Lets everything go, when the window loses the keyboard.
    pub fn release_all(&mut self) {
        let decision = self.runtime.reset("focusLost");
        self.apply(&[decision]);
    }

    fn apply(&mut self, decisions: &[RuntimeDecision]) {
        self.held.apply_decisions(decisions);
        for dispatch in decisions.iter().flat_map(|decision| &decision.dispatches) {
            if dispatch.phase == RuntimeActionPhase::Press && !dispatch.repeat {
                self.pressed.push(dispatch.action.clone());
            }
        }
    }

    /// The actions pressed since the last call.
    pub fn take_pressed(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pressed)
    }

    pub fn is_held(&self, action: &str) -> bool {
        self.held.is_held(action)
    }

    fn stick(&self, id: &str) -> Axis2D {
        match self.analog.value(id) {
            Ok(AnalogValue::Axis2D(value)) => value,
            _ => Axis2D::default(),
        }
    }

    fn pair(&self, less: &str, more: &str) -> f32 {
        let held = |action| f32::from(u8::from(self.held.is_held(action)));
        held(more) - held(less)
    }

    /// Right and nearer, each −1..=1, by keys or stick.
    #[allow(clippy::cast_possible_truncation)]
    pub fn way(&self) -> (f32, f32) {
        let stick = self.stick(STICK);
        let clamp = |v: f32| v.clamp(-1.0, 1.0);
        (
            clamp(self.pair(LEFT, RIGHT) + stick.x as f32),
            clamp(self.pair(AWAY, NEAR) + stick.y as f32),
        )
    }

    /// How the view is to be turned, right and up.
    #[allow(clippy::cast_possible_truncation)]
    pub fn look(&self) -> (f32, f32) {
        let stick = self.stick(LOOK);
        (
            self.pair(LOOK_LEFT, LOOK_RIGHT) + stick.x as f32,
            -stick.y as f32,
        )
    }

    /// What to press for `action`, by its name on the device in use.
    pub fn name_of(&self, action: &str) -> String {
        let strokes = || {
            let bindings = self.runtime.effective_bindings().iter();
            bindings
                .filter(|binding| binding.action == action)
                .filter_map(|binding| binding.sequence.first())
        };
        let pad = strokes().find(|s| matches!(s, InputStroke::Device(_)));
        let key = strokes().find(|s| matches!(s, InputStroke::Keyboard(_)));
        let stroke = if self.pad { pad.or(key) } else { key.or(pad) };
        stroke.map_or_else(|| "–".to_owned(), name)
    }

    /// Gives `action` the key `code` instead of its first one, and takes it from whatever had it.
    pub fn bind(&mut self, action: &str, code: KeyCode) -> Profile {
        let stroke = key(&format!("{code:?}"));
        let mut bindings: Vec<Binding> = self.runtime.effective_bindings().to_vec();
        bindings.retain(|b| b.action == action || b.sequence != [stroke.clone()]);
        let is_key = |b: &&mut Binding| {
            b.action == action && matches!(b.sequence[..], [InputStroke::Keyboard(_)])
        };
        if let Some(binding) = bindings.iter_mut().find(is_key) {
            binding.sequence = vec![stroke];
        } else {
            bindings.push(Binding {
                id: format!("{action}.own"),
                action: action.to_owned(),
                sequence: vec![stroke],
                when: WhenExpr::Always,
                priority: 0,
            });
        }
        let profile = profile_from_bindings(&registry(), &bindings, "player");
        self.wear(Some(profile.clone()));
        profile
    }

    /// Back to the default keys.
    pub fn reset(&mut self) {
        self.wear(None);
    }

    fn wear(&mut self, profile: Option<Profile>) {
        let decision = self.runtime.update_profile(profile);
        self.apply(&[decision]);
        self.buttons = GamepadPoller::new(self.runtime.effective_bindings());
    }
}

/// What is written on the key or button.
fn name(stroke: &InputStroke) -> String {
    match stroke {
        InputStroke::Keyboard(KeyStroke {
            key: KeyMatch::Physical { value },
            ..
        }) => match value.as_str() {
            "ArrowLeft" => "‹".to_owned(),
            "ArrowRight" => "›".to_owned(),
            "Comma" => ",".to_owned(),
            "Period" => ".".to_owned(),
            "Escape" => "Esc".to_owned(),
            value => value
                .strip_prefix("Key")
                .or_else(|| value.strip_prefix("Digit"))
                .unwrap_or(value)
                .to_owned(),
        },
        InputStroke::Device(DeviceStroke::GamepadButton { button, .. }) => {
            const NAMES: [&str; 16] = [
                "A", "B", "X", "Y", "LB", "RB", "LT", "RT", "Back", "Start", "LS", "RS", "Up",
                "Down", "Left", "Right",
            ];
            NAMES
                .get(usize::from(*button))
                .map_or_else(|| format!("Button {button}"), |&name| name.to_owned())
        }
        _ => "?".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use input_bindings_core::GamepadButton;

    #[test]
    fn keys_and_gamepads_press_and_hold_actions() {
        let mut controls = Controls::new(None);
        controls.key(KeyCode::Space, true, false);
        controls.key(KeyCode::Space, true, true);
        controls.key(KeyCode::KeyD, true, false);
        assert_eq!(controls.take_pressed(), [JUMP, RIGHT]);
        assert_eq!(controls.way(), (1.0, 0.0));
        controls.release_all();
        assert_eq!(controls.way(), (0.0, 0.0));
        assert_eq!(controls.name_of(CROSS), "F");

        let mut buttons = vec![GamepadButton::default(); 16];
        buttons[3].pressed = true;
        let pad = GamepadSnapshot {
            index: 0,
            buttons,
            axes: vec![0.0, -1.0, 0.0, 0.0],
        };
        controls.read(&[pad]);
        assert_eq!(controls.take_pressed(), [CROSS]);
        assert!(controls.way().1 < -0.9);
        assert_eq!(controls.name_of(CROSS), "Y");
    }

    #[test]
    fn a_key_can_be_given_to_another_action() {
        let mut controls = Controls::new(None);
        // Space was the jump's.
        let profile = controls.bind(CROSS, KeyCode::Space);
        controls.key(KeyCode::Space, true, false);
        assert_eq!(controls.take_pressed(), [CROSS]);
        controls.bind(JUMP, KeyCode::KeyJ);
        assert_eq!(controls.name_of(JUMP), "J");
        // It lasts, and it can be undone.
        let mut later = Controls::new(Some(profile));
        later.key(KeyCode::Space, true, false);
        assert_eq!(later.take_pressed(), [CROSS]);
        later.reset();
        assert_eq!(later.name_of(JUMP), "Space");
    }
}
