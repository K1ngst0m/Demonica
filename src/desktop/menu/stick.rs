//! A menu tilt is one command, including when both axes cross the threshold.
//! This keeps a diagonal movement from also editing the newly selected row.
use super::{Action, Axis, Gamepad};

#[derive(Default)]
pub(super) struct Stick {
    held: bool,
}

impl Stick {
    pub fn new(pad: Option<&Gamepad>) -> Self {
        let mut stick = Self::default();
        stick.motion(pad);
        stick
    }

    pub fn motion(&mut self, pad: Option<&Gamepad>) -> Option<Action> {
        let pad = pad?;
        self.tilt(pad.axis(Axis::LeftX), pad.axis(Axis::LeftY))
    }

    fn tilt(&mut self, x: i16, y: i16) -> Option<Action> {
        let magnitude = x.unsigned_abs().max(y.unsigned_abs());
        if magnitude < 8000 {
            self.held = false;
        }
        if self.held || magnitude < 17000 {
            return None;
        }
        self.held = true;
        Some(if y.unsigned_abs() >= x.unsigned_abs() {
            Action::Move(i32::from(y.signum()))
        } else {
            Action::Edit(i32::from(x.signum()))
        })
    }
}

#[test]
fn changing_direction_or_sliding_off_a_diagonal_requires_a_new_tilt() {
    let mut s = Stick::default();
    assert!(s.tilt(2000, 16000).is_none());
    assert!(matches!(s.tilt(18000, 26000), Some(Action::Move(1))));
    assert!(s.tilt(31000, 11000).is_none());
    assert!(s.tilt(0, 8400).is_none());
    assert!(s.tilt(0, -26000).is_none());
    assert!(s.tilt(-2000, 0).is_none());
    assert!(matches!(s.tilt(i16::MIN, 0), Some(Action::Edit(-1))));
    assert!(s.tilt(0, 0).is_none());
    assert!(matches!(s.tilt(0, i16::MIN), Some(Action::Move(-1))));
}
