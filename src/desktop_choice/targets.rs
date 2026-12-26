//! Walk to a requested portrait using the live cursor, one edge at a time.
use super::Pad;
use crate::view::Targets;

#[derive(Default)]
pub struct TargetClick {
    repeat: Option<(Targets, Pad)>,
    step: Option<(Targets, u8, u8)>,
    cooldown: u8,
}
impl TargetClick {
    pub fn poll(&mut self, current: Option<Targets>, click: Option<u8>, buttons: &mut Pad) {
        let Some(grid) = current.filter(|_| buttons.is_empty()) else {
            *self = Self::default();
            return;
        };
        self.cooldown = self.cooldown.saturating_sub(1);
        if let Some((from, key)) = self.repeat.take() {
            if from == grid {
                buttons.insert(key);
            }
            return;
        }
        let key = if let Some((from, to, wait)) = self.step.take() {
            if !from.same_options(grid) || wait == 0 || grid.focus == to {
                return;
            }
            if from.focus == grid.focus || wait > 20 {
                self.step = Some((from, to, wait - 1));
                return;
            }
            // A blocked or ineligible target can cause the guest to skip
            // a position or wrap. Never chase it past the requested slot.
            if !(from.focus.min(to)..=from.focus.max(to)).contains(&grid.focus) {
                return;
            }
            self.move_to(grid, to)
        } else if let Some(to) = click.filter(|_| self.cooldown == 0) {
            if grid.focus == to {
                Pad::A
            } else {
                self.move_to(grid, to)
            }
        } else {
            return;
        };
        self.cooldown = 10;
        self.repeat = Some((grid, key));
        buttons.insert(key);
    }
    fn move_to(&mut self, grid: Targets, to: u8) -> Pad {
        self.step = Some((grid, to, 24));
        if to < grid.focus {
            Pad::LEFT
        } else {
            Pad::RIGHT
        }
    }
}
