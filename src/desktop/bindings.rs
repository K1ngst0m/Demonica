//! Keep guest action names stable across keyboards, pads and artwork changes.
//! Settings use the same SDL names and swap behavior as the SMT IV ports.
use super::{Button, Key, Pad, Result};
use std::path::Path;
use toml_edit::{value, DocumentMut, Item, Table};

const BUTTONS: [(&str, Pad, Key, Button); 12] = [
    ("Confirm", Pad::A, Key::Return, Button::South),
    ("Back", Pad::B, Key::Escape, Button::East),
    ("X", Pad::X, Key::X, Button::West),
    ("Y", Pad::Y, Key::Y, Button::North),
    ("L", Pad::L, Key::Q, Button::LeftShoulder),
    ("R", Pad::R, Key::E, Button::RightShoulder),
    ("Start", Pad::START, Key::Space, Button::Start),
    ("Select", Pad::SELECT, Key::Backspace, Button::Back),
    ("Up", Pad::UP, Key::Up, Button::DPadUp),
    ("Down", Pad::DOWN, Key::Down, Button::DPadDown),
    ("Left", Pad::LEFT, Key::Left, Button::DPadLeft),
    ("Right", Pad::RIGHT, Key::Right, Button::DPadRight),
];
const KEYS: [(&str, Key); 7] = [
    ("Move forward", Key::W),
    ("Move back", Key::S),
    ("Move left", Key::A),
    ("Move right", Key::D),
    ("Map", Key::M),
    ("Touch screen", Key::Tab),
    ("Fast-forward", Key::LShift),
];
pub(super) const COUNT: usize = BUTTONS.len() + KEYS.len();
pub(super) const MAP: usize = BUTTONS.len() + 4;
pub(super) const PEEK: usize = MAP + 1;
pub(super) const FAST: usize = PEEK + 1;

pub(super) fn label(i: usize) -> &'static str {
    if i < BUTTONS.len() {
        BUTTONS[i].0
    } else {
        KEYS[i - BUTTONS.len()].0
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Bindings {
    pub keys: [Key; COUNT],
    pub buttons: [Button; BUTTONS.len()],
}
impl Default for Bindings {
    fn default() -> Self {
        Self {
            keys: std::array::from_fn(|i| {
                if i < BUTTONS.len() {
                    BUTTONS[i].2
                } else {
                    KEYS[i - BUTTONS.len()].1
                }
            }),
            buttons: BUTTONS.map(|v| v.3),
        }
    }
}
fn assign<T: Eq>(items: &mut [T], i: usize, to: T) {
    if let Some(j) = items.iter().position(|v| *v == to) {
        items.swap(i, j)
    } else {
        items[i] = to;
    }
}
impl Bindings {
    pub fn key(&mut self, i: usize, k: Key) -> bool {
        if i >= COUNT
            || matches!(k, Key::F6 | Key::F7 | Key::F8 | Key::F10 | Key::F11)
            || k.name().is_empty()
            || Key::from_name(k.name()) != Some(k)
        {
            return false;
        }
        assign(&mut self.keys, i, k);
        true
    }
    pub fn button(&mut self, i: usize, b: Button) -> bool {
        if i >= BUTTONS.len() || !BUTTONS.iter().any(|v| v.3 == b) {
            return false;
        }
        assign(&mut self.buttons, i, b);
        true
    }
    pub fn load(doc: &DocumentMut) -> Self {
        let mut settings = Self::default();
        for i in 0..COUNT {
            let read = |device: &str| doc.get(device)?.get(label(i))?.as_str();
            if let Some(k) = read("keyboard").and_then(Key::from_name) {
                settings.key(i, k);
            }
            if let Some(b) = read("gamepad").and_then(Button::from_string) {
                settings.button(i, b);
            }
        }
        settings
    }
    pub fn save(&self, old: &Self, root: &Path) -> Result<()> {
        let mut doc = crate::settings::read(root)?;
        // A full device permutation also preserves the displaced action on reload.
        for (device, count, changed) in [
            ("keyboard", COUNT, self.keys != old.keys),
            ("gamepad", BUTTONS.len(), self.buttons != old.buttons),
        ] {
            if !changed {
                continue;
            }
            let table = doc
                .entry(device)
                .or_insert(Item::Table(Table::new()))
                .as_table_like_mut()
                .ok_or_else(|| format!("Invalid [{device}] in settings.toml"))?;
            for i in 0..count {
                let name = if device == "keyboard" {
                    self.keys[i].name().to_owned()
                } else {
                    self.buttons[i].string()
                };
                table.insert(label(i), value(name));
            }
        }
        crate::setup::atomic(root, "settings.toml", &doc.to_string())
    }
    pub fn guest(&self, key: impl Fn(Key) -> bool, button: impl Fn(Button) -> bool) -> Pad {
        let mut out = Pad::empty();
        for (i, &(_, mask, _, _)) in BUTTONS.iter().enumerate() {
            if key(self.keys[i]) || button(self.buttons[i]) {
                out.insert(mask)
            }
        }
        out
    }
    pub fn movement(&self, key: impl Fn(Key) -> bool) -> [bool; 4] {
        std::array::from_fn(|i| key(self.keys[BUTTONS.len() + i]))
    }
    pub fn confirm(&self, keys: &[Key], buttons: &[Button]) -> bool {
        keys.contains(&self.keys[0]) || buttons.contains(&self.buttons[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings;

    #[test]
    fn swaps_follow_held_and_tapped_actions_across_restart() -> Result<()> {
        let root = tempfile::tempdir()?;
        let p = root.path();
        std::fs::write(
            p.join("settings.toml"),
            "volume = 41 # launcher\n[gamepad]\nUnknown = 'stay'\n",
        )?;
        let mut b = Bindings::default();
        assert!(b.key(0, Key::J));
        assert!(b.key(MAP, Key::W));
        assert!(b.key(PEEK, Key::X));
        assert!(b.button(0, Button::East));
        assert!(b.button(5, Button::DPadUp));
        b.save(&Bindings::default(), p)?;
        let doc = settings::read(p)?;
        assert_eq!(doc["gamepad"]["Unknown"].as_str(), Some("stay"));
        assert!(doc.to_string().contains("41 # launcher"));
        let loaded = Bindings::load(&doc);
        assert_eq!(loaded, b);
        assert_eq!(
            loaded.guest(|k| k == Key::J, |b| b == Button::DPadUp),
            Pad::A | Pad::R
        );
        assert_eq!(
            loaded.guest(|k| k == Key::Tab, |b| b == Button::South),
            Pad::X | Pad::B
        );
        assert!(loaded.confirm(&[Key::J], &[]));
        assert!(loaded.confirm(&[], &[Button::East]));
        assert!(!loaded.confirm(&[Key::Return], &[Button::South]));
        assert_eq!(
            loaded.movement(|k| k == Key::M),
            [true, false, false, false]
        );
        assert_eq!(loaded.movement(|k| k == Key::W), [false; 4]);
        Bindings::default().save(&loaded, p)?;
        assert_eq!(Bindings::load(&settings::read(p)?), Bindings::default());
        Ok(())
    }

    #[test]
    fn fast_forward_does_not_steal_a_previously_assigned_shift_key() -> Result<()> {
        let old: DocumentMut = "[keyboard]\nConfirm='Left Shift'".parse()?;
        let loaded = Bindings::load(&old);
        assert_eq!(loaded.keys[0], Key::LShift);
        assert_eq!(loaded.keys[FAST], Key::Return);
        let mut b = Bindings::default();
        assert!(b.key(FAST, Key::M));
        assert_eq!(b.keys[MAP], Key::LShift);
        let root = tempfile::tempdir()?;
        b.save(&Bindings::default(), root.path())?;
        assert_eq!(Bindings::load(&settings::read(root.path())?), b);
        Ok(())
    }

    #[test]
    fn invalid_and_reserved_controls_leave_every_action_reachable() -> Result<()> {
        let doc: DocumentMut =
            "[keyboard]\nBack='F10'\nX='??'\n[gamepad]\nY='guide'\nL='rightstick'".parse()?;
        let mut b = Bindings::load(&doc);
        assert_eq!(b, Bindings::default());
        for k in [Key::F6, Key::F7, Key::F8, Key::F10, Key::F11] {
            assert!(!b.key(0, k));
        }
        assert!(!b.button(MAP, Button::West));
        for i in 0..COUNT {
            assert!(b.key(i, Key::Return));
            assert!(!b
                .keys
                .iter()
                .enumerate()
                .any(|(row, k)| b.keys[..row].contains(k)));
        }
        for i in 0..BUTTONS.len() {
            assert!(b.button(i, Button::South));
            assert!(!b
                .buttons
                .iter()
                .enumerate()
                .any(|(row, k)| b.buttons[..row].contains(k)));
        }
        Ok(())
    }
}
