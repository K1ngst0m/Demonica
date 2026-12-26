use super::Pad;
use crate::view::Partners;

#[derive(Default)]
pub struct PartnerClick {
    repeat: Option<(Partners, Pad)>,
    moving: Option<(Partners, u8, u8)>,
    cooldown: u8,
}

impl PartnerClick {
    pub fn poll(&mut self, grid: Option<Partners>, press: Option<(u16, u16)>, buttons: &mut Pad) {
        let Some(grid) = grid.filter(|_| buttons.is_empty()) else {
            *self = Self::default();
            return;
        };
        self.cooldown = self.cooldown.saturating_sub(1);
        if let Some((from, button)) = self.repeat.take() {
            if from == grid {
                buttons.insert(button);
            }
            return;
        }
        let target = if let Some((old, target, wait)) = self.moving.take() {
            if old.second != grid.second || wait == 0 {
                return;
            }
            if wait > 20 || (old.focus == grid.focus && old.thumb == grid.thumb) {
                self.moving = Some((old, target, wait - 1));
                return;
            }
            if grid.focus == target || grid.occupied & (1 << target) == 0 {
                return;
            }
            if !grid.second {
                let distance =
                    |slot: u8| (slot / 3).abs_diff(target / 3) + (slot % 3).abs_diff(target % 3);
                if old.occupied != grid.occupied
                    || old.thumb != grid.thumb
                    || distance(grid.focus) >= distance(old.focus)
                {
                    return;
                }
            }
            target
        } else {
            let Some((x, y)) = press.filter(|_| self.cooldown == 0) else {
                return;
            };
            if (306..318).contains(&x) {
                match y {
                    25..=32 => self.tap(grid, Pad::UP, buttons),
                    179..=186 => self.tap(grid, Pad::DOWN, buttons),
                    _ => (),
                }
                return;
            }
            let Some(target) = grid.cell(x, y) else {
                return;
            };
            if target == grid.focus {
                if grid.confirm {
                    self.tap(grid, Pad::A, buttons);
                }
                return;
            }
            target
        };
        let button = if grid.second {
            // The guest scrolls each recipe into the centre slot.
            // The second row below the cursor needs two separate taps.
            if target == 3 {
                self.moving = Some((grid, 2, 24));
            }
            if target < 1 {
                Pad::UP
            } else {
                Pad::DOWN
            }
        } else {
            // Reach the requested column before moving into a short last row.
            let row = grid.focus / 3;
            let col = target % 3;
            let key = if grid.focus % 3 != col && grid.occupied & (1 << (row * 3 + col)) != 0 {
                if col < grid.focus % 3 {
                    Pad::LEFT
                } else {
                    Pad::RIGHT
                }
            } else if target / 3 < row {
                Pad::UP
            } else {
                Pad::DOWN
            };
            self.moving = Some((grid, target, 24));
            key
        };
        self.tap(grid, button, buttons);
    }
    fn tap(&mut self, grid: Partners, button: Pad, buttons: &mut Pad) {
        buttons.insert(button);
        self.repeat = Some((grid, button));
        self.cooldown = if button == Pad::A { 18 } else { 10 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_occupied_card_or_the_selected_rim_is_live() {
        let grid = Partners {
            second: false,
            focus: 2,
            thumb: None,
            occupied: 0x1ff,
            confirm: true,
        };
        assert_eq!(grid.cell(211, 61), Some(2));
        assert_eq!(grid.cell(211, 62), Some(5));
        assert_eq!(grid.cell(202, 59), None);
        assert_eq!(grid.cell(113, 162), None);
    }
    #[test]
    fn reaching_a_pair_waits_for_the_scroll_and_does_not_confirm() {
        let mut grid = Partners {
            second: true,
            focus: 1,
            thumb: Some(39),
            occupied: 0b1110,
            confirm: true,
        };
        let mut input = PartnerClick::default();
        let mut press = |grid: Partners, xy| {
            let mut buttons = Pad::empty();
            input.poll(Some(grid), xy, &mut buttons);
            buttons
        };
        assert_eq!(press(grid, Some((115, 40))), Pad::empty());
        assert_eq!(press(grid, Some((230, 164))), Pad::DOWN);
        assert_eq!(press(grid, None), Pad::DOWN);
        for _ in 0..6 {
            assert_eq!(press(grid, Some((220, 75))), Pad::empty());
        }
        grid.thumb = Some(55);
        assert_eq!(press(grid, None), Pad::DOWN);
        grid.thumb = Some(72);
        assert_eq!(press(grid, None), Pad::empty());
        for _ in 0..12 {
            assert_eq!(press(grid, None), Pad::empty());
        }
        assert_eq!(press(grid, Some((230, 78))), Pad::A);
    }
}
