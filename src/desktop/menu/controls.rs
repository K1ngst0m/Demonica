use super::{
    bindings::{self, Bindings},
    language::Language,
    Button, Event, Gamepad, Key, Line, Result,
};
use mido::i18n;
use sdl3::{event::WindowEvent, gamepad::ButtonLabel, mouse::MouseButton};
use std::path::Path;

pub(super) const TITLE: &str = i18n::IV_CONTROL_BINDINGS;
pub(super) const ROWS: usize = bindings::COUNT + 1;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Browse,
    Capture,
    Reset,
}

pub(super) struct Controls {
    pub bindings: Bindings,
    pub mode: Mode,
}

fn button_name(pad: Option<&Gamepad>, b: Button) -> &'static str {
    use Button::*;
    match b {
        South | East | North | West => match pad
            .map(|p| p.button_label_for_gamepad_type(b))
            .unwrap_or(ButtonLabel::Unknown)
        {
            ButtonLabel::Cross => "Cross",
            ButtonLabel::Square => "Square",
            ButtonLabel::Circle => "Circle",
            ButtonLabel::Triangle => "Triangle",
            ButtonLabel::A => "A",
            ButtonLabel::B => "B",
            ButtonLabel::X => "X",
            ButtonLabel::Y => "Y",
            _ => match b {
                South => "A",
                East => "B",
                West => "X",
                _ => "Y",
            },
        },
        LeftShoulder => "LB / L1",
        RightShoulder => "RB / R1",
        DPadUp => "D-pad ↑",
        DPadDown => "D-pad ↓",
        DPadLeft => "D-pad ←",
        DPadRight => "D-pad →",
        Back => "Back / Select",
        Start => "Start",
        _ => "—",
    }
}

impl Controls {
    pub fn rows(&self, lang: &Language, pad: Option<&Gamepad>) -> Vec<Line> {
        let mut rows = Vec::with_capacity(ROWS);
        for (i, key) in self.bindings.keys.iter().enumerate() {
            let action = lang.text(i18n::binding(bindings::label(i)));
            let label = match i {
                0 => format!("A    {action}"),
                1 => format!("B    {action}"),
                _ => action,
            };
            let key = match key {
                Key::Return => "Enter",
                Key::Escape => "Esc",
                k => k.name(),
            };
            let controller = match i {
                bindings::MAP => "RT / R2",
                bindings::PEEK => "LT / L2",
                bindings::FAST => "RS ↑",
                i if i < self.bindings.buttons.len() => button_name(pad, self.bindings.buttons[i]),
                i => ["LS ↑", "LS ↓", "LS ←", "LS →"][i - self.bindings.buttons.len()],
            };
            rows.push(Line::Binding(label, key.into(), controller));
        }
        rows.push(Line::Setting(
            lang.text(i18n::RESET_BINDINGS),
            String::new(),
            false,
        ));
        rows
    }
    pub fn hint(&self, row: usize) -> &'static str {
        match self.mode {
            Mode::Reset => "Confirm again to reset keyboard and controller. Back cancels.",
            Mode::Capture if row >= self.bindings.buttons.len() => {
                "Press a key. Esc or R3 cancels. Stick and trigger controls stay fixed."
            }
            Mode::Capture => "Press a key or a controller button. Esc or R3 cancels.",
            Mode::Browse if row == bindings::COUNT => {
                "Restore the default controls for both devices."
            }
            Mode::Browse if row == bindings::FAST => {
                "Hold the key or push the right stick up for 2× speed. Release to resume."
            }
            Mode::Browse if row >= self.bindings.buttons.len() => {
                "Change the keyboard shortcut. Stick and trigger controls stay fixed."
            }
            Mode::Browse => {
                "Select an action, then press a key or button. Assigned controls swap places."
            }
        }
    }
    pub fn select(&mut self, row: usize, root: &Path) -> Result<()> {
        if row != bindings::COUNT {
            self.mode = Mode::Capture;
        } else if self.mode == Mode::Reset {
            self.mode = Mode::Browse;
            self.apply(Bindings::default(), root)?;
        } else {
            self.mode = Mode::Reset;
        }
        Ok(())
    }
    fn apply(&mut self, next: Bindings, root: &Path) -> Result<()> {
        if next != self.bindings {
            next.save(&self.bindings, root)?;
            self.bindings = next;
        }
        Ok(())
    }
    // Returns true if this event belongs to rebinding, not navigation.
    pub fn capture(&mut self, ev: &Event, row: usize, root: &Path) -> Result<bool> {
        if matches!(
            ev,
            Event::Window {
                win_event: WindowEvent::FocusLost,
                ..
            } | Event::GamepadRemoved { .. }
        ) {
            self.mode = Mode::Browse;
        }
        if self.mode != Mode::Capture {
            return Ok(false);
        }
        let mut next = self.bindings;
        let valid = match *ev {
            Event::KeyDown { repeat: true, .. } => return Ok(true),
            Event::KeyDown {
                scancode: Some(Key::Escape),
                ..
            }
            | Event::GamepadButtonDown {
                button: Button::RightStick,
                ..
            }
            | Event::MouseButtonDown {
                mouse_btn: MouseButton::Right,
                ..
            } => {
                self.mode = Mode::Browse;
                return Ok(true);
            }
            Event::KeyDown {
                scancode: Some(k), ..
            } => next.key(row, k),
            Event::GamepadButtonDown { button, .. } => next.button(row, button),
            Event::MouseButtonDown { .. } | Event::MouseWheel { .. } => return Ok(true),
            _ => return Ok(false),
        };
        if !valid {
            return Err(i18n::RESERVED_KEY.into());
        }
        self.mode = Mode::Browse;
        self.apply(next, root)?;
        Ok(true)
    }
}
