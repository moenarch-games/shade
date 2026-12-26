//! The HUD: which room it is and what it is about, what can be done where one stands, and the menu
//! with the options and the keys. It is laid out anew every frame.

use crate::controls::{self, Controls};
use crate::session::Place;
use crate::settings::{Setting, Settings};
use crate::ui::{self, CAP_HEIGHT, Item, advance};
use render_engine::glam::{Vec2, Vec4};

/// What a click does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// Nothing: the panel only keeps the click from what is behind it.
    Panel,
    Action(&'static str),
    /// Type the seed.
    Seed,
    /// The first room again.
    First,
    /// The first room whose lights move.
    Moving,
    Carried,
    /// Walk a setting down or up.
    Option(Setting, i64),
    /// Press a key for the action of this number.
    Bind(usize),
    DefaultKeys,
}

#[derive(Clone, Copy, Debug)]
struct Region {
    from: Vec2,
    to: Vec2,
    button: Button,
}

/// Something that can be done, and where: a key's name and what it does.
pub struct Prompt {
    pub key: String,
    pub what: String,
    /// Where it belongs in the frame, if it is about a place.
    pub at: Option<Vec2>,
}

pub struct Shown<'a> {
    pub place: Place,
    pub lesson: &'a str,
    /// How strongly the lesson is shown.
    pub lesson_share: f32,
    pub prompts: &'a [Prompt],
    /// Something that did not work, or happened.
    pub notice: Option<(&'a str, f32)>,
    pub solved: bool,
    pub waiting: bool,
    /// The solution is being shown.
    pub shown: bool,
    pub rewinds: usize,
    pub in_wall: bool,
    pub menu: bool,
    pub binding: Option<usize>,
    pub typed: Option<&'a str>,
    pub pointer: Vec2,
    pub controls: &'a Controls,
    pub settings: &'a Settings,
}

#[derive(Default)]
pub struct Hud {
    items: Vec<Item>,
    regions: Vec<Region>,
    scale: f32,
}

const INK: Vec4 = Vec4::new(0.87, 0.82, 0.72, 1.0);
const FADED: Vec4 = Vec4::new(0.46, 0.43, 0.40, 1.0);
const PANEL: Vec4 = Vec4::new(0.010, 0.010, 0.014, 0.80);
const RAISED: Vec4 = Vec4::new(0.055, 0.052, 0.062, 0.95);
const LIT: Vec4 = Vec4::new(0.16, 0.14, 0.13, 0.98);
const LAMP: Vec4 = Vec4::new(1.0, 0.60, 0.19, 1.0);

#[derive(Clone, Copy)]
enum Side {
    Left,
    Middle,
    Right,
}

fn faint(color: Vec4, share: f32) -> Vec4 {
    color * Vec4::new(1.0, 1.0, 1.0, share.clamp(0.0, 1.0))
}

impl Hud {
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Every button and its middle, for the page's checks.
    pub fn buttons(&self) -> impl Iterator<Item = (Button, Vec2)> + '_ {
        let regions = self.regions.iter().filter(|r| r.button != Button::Panel);
        regions.map(|region| (region.button, (region.from + region.to) / 2.0))
    }

    /// The button under `at`, topmost first.
    pub fn button(&self, at: Vec2) -> Option<Button> {
        let hit = |r: &&Region| at.cmpge(r.from).all() && at.cmplt(r.to).all();
        self.regions.iter().rev().find(hit).map(|r| r.button)
    }

    fn rect(&mut self, at: Vec2, size: Vec2, radius: f32, color: Vec4) {
        self.items.push(Item::Rect {
            position: at,
            size,
            radius: radius * self.scale,
            color,
        });
    }

    fn wide(&self, text: &str, size: f32) -> f32 {
        advance(text, (size * self.scale).round())
    }

    /// `text` with its capitals centred on `at.y`.
    fn text(&mut self, text: &str, at: Vec2, size: f32, color: Vec4, side: Side) {
        let shift = match side {
            Side::Left => 0.0,
            Side::Middle => self.wide(text, size) / 2.0,
            Side::Right => self.wide(text, size),
        };
        let size = (size * self.scale).round();
        let pen = Vec2::new(at.x - shift, at.y + size * CAP_HEIGHT / 2.0).round();
        self.items.extend(ui::glyphs(text, pen, size, color));
    }

    fn click(&mut self, at: Vec2, size: Vec2, button: Button) {
        self.regions.push(Region {
            from: at,
            to: at + size,
            button,
        });
    }

    fn push(&mut self, label: &str, at: Vec2, size: Vec2, on: bool, pointer: Vec2, button: Button) {
        let over = pointer.cmpge(at).all() && pointer.cmplt(at + size).all();
        self.rect(at, size, 5.0, if over { LIT } else { RAISED });
        let color = if on { LAMP } else { INK };
        self.text(label, at + size / 2.0, 15.0, color, Side::Middle);
        self.click(at, size, button);
    }

    /// A key's cap and what it does, from `at` (its left, middle height); how wide it was.
    fn prompt(&mut self, prompt: &Prompt, at: Vec2, middle: bool) -> f32 {
        let s = self.scale;
        let cap = Vec2::new(self.wide(&prompt.key, 15.0) + 16.0 * s, 26.0 * s);
        let wide = cap.x + 9.0 * s + self.wide(&prompt.what, 16.0) + 24.0 * s;
        let at = if middle {
            Vec2::new(at.x - wide / 2.0, at.y)
        } else {
            at
        };
        self.rect(
            at - Vec2::new(0.0, 19.0 * s),
            Vec2::new(wide, 38.0 * s),
            8.0,
            PANEL,
        );
        let cap_at = Vec2::new(at.x + 8.0 * s, at.y - cap.y / 2.0);
        self.rect(cap_at, cap, 5.0, INK);
        self.text(
            &prompt.key,
            cap_at + cap / 2.0,
            15.0,
            Vec4::new(0.01, 0.01, 0.012, 1.0),
            Side::Middle,
        );
        let label = Vec2::new(cap_at.x + cap.x + 9.0 * s, at.y);
        self.text(&prompt.what, label, 16.0, INK, Side::Left);
        wide
    }

    /// Lays the HUD out in a frame of `size` pixels whose layout pixel is `density` of them.
    pub fn lay_out(&mut self, shown: &Shown, size: Vec2, density: f32) {
        self.items.clear();
        self.regions.clear();
        // The layout is made for 1280×720 and shrinks with the frame, down to what can be read.
        let room = (size.x / density / 1280.0).min(size.y / density / 720.0);
        self.scale = density * room.clamp(0.62, 1.4) * shown.settings.share(Setting::HudSize);
        self.place(shown);
        self.actions(shown, size);
        self.prompts(shown, size);
        self.lesson(shown, size);
        if shown.menu {
            self.menu(shown, size);
        }
    }

    fn place(&mut self, shown: &Shown) {
        let s = self.scale;
        let at = Vec2::splat(16.0 * s);
        let panel = Vec2::new(232.0 * s, 92.0 * s);
        self.rect(at, panel, 8.0, PANEL);
        self.click(at, panel, Button::Panel);
        let left = at.x + 14.0 * s;
        let title = format!("ROOM {}", shown.place.number + 1);
        self.text(
            &title,
            Vec2::new(left, at.y + 23.0 * s),
            21.0,
            INK,
            Side::Left,
        );
        let world = if shown.in_wall {
            "in the wall"
        } else {
            "in the room"
        };
        let right = Vec2::new(at.x + panel.x - 14.0 * s, at.y + 23.0 * s);
        self.text(world, right, 14.0, FADED, Side::Right);
        let seed = match shown.typed {
            Some(typed) => format!("Seed {typed}_"),
            None => format!("Seed {}", shown.place.seed),
        };
        let button = Vec2::new(98.0 * s, 30.0 * s);
        let place = Vec2::new(left, at.y + 47.0 * s);
        let typing = shown.typed.is_some();
        self.push(&seed, place, button, typing, shown.pointer, Button::Seed);
        let place = place + Vec2::new(button.x + 8.0 * s, 0.0);
        self.push(
            "New room",
            place,
            button,
            false,
            shown.pointer,
            Button::Action(controls::NEW_ROOM),
        );
    }

    fn actions(&mut self, shown: &Shown, size: Vec2) {
        let s = self.scale;
        let button = Vec2::new(150.0 * s, 30.0 * s);
        let at = Vec2::new(size.x - button.x - 16.0 * s, 16.0 * s);
        let rows = [
            ("Take back", controls::REWIND, shown.rewinds > 0),
            ("Start over", controls::RESTART, true),
            ("Show me the way", controls::SHOW, true),
            ("Menu and keys", controls::MENU, true),
        ];
        let mut y = at.y;
        for (label, action, _) in rows.iter().filter(|(.., there)| *there) {
            let on = *action == controls::SHOW && shown.shown;
            let place = Vec2::new(at.x, y);
            self.push(
                label,
                place,
                button,
                on,
                shown.pointer,
                Button::Action(action),
            );
            y += button.y + 6.0 * s;
        }
    }

    fn prompts(&mut self, shown: &Shown, size: Vec2) {
        let s = self.scale;
        let mut row: Vec<&Prompt> = Vec::new();
        for prompt in shown.prompts {
            match prompt.at {
                Some(at) => {
                    let at = at.clamp(
                        Vec2::new(130.0 * s, 40.0 * s),
                        Vec2::new(size.x - 130.0 * s, size.y - 120.0 * s),
                    );
                    self.prompt(prompt, at, true);
                }
                None => row.push(prompt),
            }
        }
        let gap = 10.0 * s;
        let width =
            |hud: &Self, p: &Prompt| hud.wide(&p.key, 15.0) + hud.wide(&p.what, 16.0) + 49.0 * s;
        let whole: f32 = row.iter().map(|p| width(self, p) + gap).sum::<f32>() - gap;
        let mut x = (size.x - whole) / 2.0;
        for prompt in row {
            x += self.prompt(prompt, Vec2::new(x, size.y - 38.0 * s), false) + gap;
        }
        if let Some((notice, share)) = shown.notice {
            let at = Vec2::new(size.x / 2.0, size.y - 92.0 * s);
            let wide = self.wide(notice, 17.0) + 36.0 * s;
            let panel = Vec2::new(wide, 36.0 * s);
            self.rect(at - panel / 2.0, panel, 8.0, faint(PANEL, share * 0.85));
            self.text(notice, at, 17.0, faint(LAMP, share), Side::Middle);
        }
    }

    fn lesson(&mut self, shown: &Shown, size: Vec2) {
        let s = self.scale;
        let (line, color, share) = if shown.waiting {
            ("Building the next room …", INK, 1.0)
        } else if shown.solved {
            ("Out!", LAMP, 1.0)
        } else if shown.shown {
            ("This is one way. Move to take over.", LAMP, 1.0)
        } else {
            (shown.lesson, INK, shown.lesson_share)
        };
        if share <= 0.0 || line.is_empty() {
            return;
        }
        let at = Vec2::new(size.x / 2.0, 40.0 * s);
        let big = if shown.solved { 26.0 } else { 19.0 };
        let panel = Vec2::new(self.wide(line, big) + 44.0 * s, 46.0 * s);
        self.rect(at - panel / 2.0, panel, 9.0, faint(PANEL, share * 0.8));
        self.text(line, at, big, faint(color, share), Side::Middle);
    }

    #[allow(clippy::cast_precision_loss)]
    fn menu(&mut self, shown: &Shown, size: Vec2) {
        let s = self.scale;
        self.rect(Vec2::ZERO, size, 0.0, Vec4::new(0.0, 0.0, 0.0, 0.45));
        self.click(Vec2::ZERO, size, Button::Action(controls::MENU));
        let row = 32.0 * s;
        let rows = controls::CATALOG.len().div_ceil(2) as f32;
        let panel = Vec2::new(700.0 * s, 300.0 * s + rows * row);
        let at = ((size - panel) / 2.0).round();
        self.rect(at, panel, 10.0, Vec4::new(0.012, 0.012, 0.016, 0.96));
        self.click(at, panel, Button::Panel);
        let left = at.x + 26.0 * s;
        let right = at.x + panel.x - 26.0 * s;
        self.text(
            "SHADE",
            Vec2::new(left, at.y + 34.0 * s),
            26.0,
            INK,
            Side::Left,
        );
        let pointer = shown.pointer;
        let button = Vec2::new(120.0 * s, 32.0 * s);
        self.push(
            "Back to it",
            Vec2::new(right - button.x, at.y + 18.0 * s),
            button,
            true,
            pointer,
            Button::Action(controls::MENU),
        );
        let first = Vec2::new(right - 2.0 * button.x - 10.0 * s, at.y + 18.0 * s);
        self.push("First room", first, button, false, pointer, Button::First);
        let moving = first - Vec2::X * (button.x + 10.0 * s);
        self.push(
            "Moving lamps",
            moving,
            button,
            false,
            pointer,
            Button::Moving,
        );
        let things = moving - Vec2::X * (button.x + 10.0 * s);
        self.push(
            "Moving things",
            things,
            button,
            false,
            pointer,
            Button::Carried,
        );
        let mut y = at.y + 84.0 * s;
        for setting in Setting::ALL {
            self.text(setting.title(), Vec2::new(left, y), 16.0, INK, Side::Left);
            let knob = Vec2::splat(28.0 * s);
            let less = Vec2::new(left + 250.0 * s, y - knob.y / 2.0);
            let more = less + Vec2::new(110.0 * s, 0.0);
            self.push("−", less, knob, false, pointer, Button::Option(setting, -1));
            self.push("+", more, knob, false, pointer, Button::Option(setting, 1));
            let value = format!("{} %", shown.settings.percent(setting));
            let middle = Vec2::new(less.x + 69.0 * s, y);
            self.text(&value, middle, 16.0, INK, Side::Middle);
            y += 36.0 * s;
        }
        y += 10.0 * s;
        let hint = if shown.binding.is_some() {
            "Press the key for it"
        } else {
            "Click a key to choose another"
        };
        self.text("KEYS", Vec2::new(left, y), 17.0, INK, Side::Left);
        self.text(hint, Vec2::new(left + 64.0 * s, y), 14.0, FADED, Side::Left);
        let reset = Vec2::new(right - button.x, y - button.y / 2.0);
        self.push(
            "Default keys",
            reset,
            button,
            false,
            pointer,
            Button::DefaultKeys,
        );
        y += 34.0 * s;
        let half = (panel.x - 52.0 * s) / 2.0;
        for (i, (action, title, ..)) in controls::CATALOG.iter().enumerate() {
            let column = (i % 2) as f32;
            let line = y + (i / 2) as f32 * row;
            let x = left + column * (half + 12.0 * s);
            self.text(title, Vec2::new(x, line), 15.0, FADED, Side::Left);
            let cap = Vec2::new(96.0 * s, 26.0 * s);
            let place = Vec2::new(x + half - cap.x - 12.0 * s, line - cap.y / 2.0);
            let waits = shown.binding == Some(i);
            let name = if waits {
                "…".to_owned()
            } else {
                shown.controls.name_of(action)
            };
            self.push(&name, place, cap, waits, pointer, Button::Bind(i));
        }
        y += rows * row + 8.0 * s;
        self.text(
            "Drag, or the right stick, looks about. Wheel for closer and farther.",
            Vec2::new(left, y),
            14.0,
            FADED,
            Side::Left,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_can_be_clicked_at_every_size() {
        let (controls, settings) = (Controls::new(None), Settings::open(false));
        for (size, density) in [
            (Vec2::new(1280.0, 720.0), 1.0),
            (Vec2::new(3840.0, 2160.0), 2.0),
            (Vec2::new(960.0, 540.0), 1.0),
        ] {
            let mut hud = Hud::default();
            hud.lay_out(
                &Shown {
                    place: Place { seed: 7, number: 3 },
                    lesson: "Push it nearer to the lamp.",
                    lesson_share: 1.0,
                    prompts: &[],
                    notice: Some(("No room", 1.0)),
                    solved: false,
                    waiting: false,
                    shown: false,
                    rewinds: 1,
                    in_wall: false,
                    menu: true,
                    binding: None,
                    typed: None,
                    pointer: Vec2::ZERO,
                    controls: &controls,
                    settings: &settings,
                },
                size,
                density,
            );
            let wanted = Setting::ALL
                .iter()
                .flat_map(|&s| [Button::Option(s, 1), Button::Option(s, -1)])
                .chain((0..controls::CATALOG.len()).map(Button::Bind))
                .chain([
                    Button::First,
                    Button::Moving,
                    Button::Carried,
                    Button::DefaultKeys,
                ]);
            for button in wanted {
                let region = hud.regions.iter().find(|r| r.button == button).unwrap();
                let middle = (region.from + region.to) / 2.0;
                assert!(region.from.cmpge(Vec2::ZERO).all() && region.to.cmple(size).all());
                assert_eq!(hud.button(middle), Some(button), "{size}");
            }
        }
    }

    #[test]
    fn the_font_has_every_character_the_hud_uses() {
        for character in "−+%…–‹›".chars() {
            assert!(ui::FONT.lookup_glyph_index(character) != 0, "{character}");
        }
    }
}
