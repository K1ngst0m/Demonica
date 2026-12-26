//! The guest ignores stylus input on Team and battle reserve cards. Move
//! through the guest cursor, and never append a confirmation to a move.
use super::Pad;
use crate::view::ReserveGrid;
use std::cmp::Ordering;

#[derive(Default)]
pub struct ReserveClick {
    repeat: Option<(ReserveGrid, Pad)>,
    pending: Option<Move>,
    cooldown: u8,
}
struct Move {
    from: ReserveGrid,
    target: u8,
    wait: u8,
    remaining: u8,
}
fn row(slot: u8) -> u8 {
    match slot {
        0..=3 => 0,
        4..=6 => 1,
        _ => 2,
    }
}

impl ReserveClick {
    pub fn poll(
        &mut self,
        grid: Option<ReserveGrid>,
        press: Option<(u16, u16)>,
        buttons: &mut Pad,
    ) {
        let Some(grid) = grid.filter(|_| buttons.is_empty()) else {
            *self = Self::default();
            return;
        };
        self.cooldown = self.cooldown.saturating_sub(1);
        if let Some((old, key)) = self.repeat.take() {
            if old == grid {
                buttons.insert(key);
            }
            return;
        }
        let (target, remaining) = if let Some(mut m) = self.pending.take() {
            if grid.battle != m.from.battle
                || grid.party != m.from.party
                || m.wait == 0
                || m.remaining == 0
            {
                return;
            }
            // Wait through the presentation delay and check the actual
            // landing cell, including any column change across the ranks.
            if m.wait > 20 || (grid.focus == m.from.focus && grid.thumb == m.from.thumb) {
                m.wait -= 1;
                self.pending = Some(m);
                return;
            }
            if m.target == grid.focus {
                return;
            }
            (m.target, m.remaining)
        } else {
            let Some((x, y)) = press.filter(|_| self.cooldown == 0) else {
                return;
            };
            if (306..=317).contains(&x) && grid.thumb.is_some() {
                let key = match y {
                    102..=110 => Pad::UP,
                    177..=186 => Pad::DOWN,
                    _ => return,
                };
                self.tap(grid, key, buttons);
                return;
            }
            let Some(target) = grid.cell(x, y) else {
                return;
            };
            if target == grid.focus {
                self.tap(grid, Pad::A, buttons);
                return;
            }
            (target, 10)
        };
        let key = match row(target).cmp(&row(grid.focus)) {
            Ordering::Less => Pad::UP,
            Ordering::Greater => Pad::DOWN,
            Ordering::Equal if target < grid.focus => Pad::LEFT,
            Ordering::Equal => Pad::RIGHT,
        };
        self.pending = Some(Move {
            from: grid,
            target,
            wait: 24,
            remaining: remaining - 1,
        });
        self.tap(grid, key, buttons);
    }
    fn tap(&mut self, grid: ReserveGrid, key: Pad, buttons: &mut Pad) {
        buttons.insert(key);
        self.repeat = Some((grid, key));
        self.cooldown = if key == Pad::A { 16 } else { 10 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn grid(focus: u8) -> ReserveGrid {
        ReserveGrid {
            focus,
            party: 0b1011,
            battle: true,
            thumb: Some(116),
        }
    }
    fn poll(cursor: &mut ReserveClick, grid: ReserveGrid, xy: Option<(u16, u16)>) -> Pad {
        let mut keys = Pad::empty();
        cursor.poll(Some(grid), xy, &mut keys);
        keys
    }
    #[test]
    fn crossing_ranks_does_not_confirm_even_with_an_early_second_click() {
        let mut cursor = ReserveClick::default();
        let click = Some((142, 161));
        assert_eq!(poll(&mut cursor, grid(0), click), Pad::DOWN);
        assert_eq!(poll(&mut cursor, grid(0), None), Pad::DOWN);
        for (slot, key) in [(6, Pad::DOWN), (9, Pad::LEFT), (8, Pad::empty())] {
            for _ in 0..4 {
                assert_eq!(poll(&mut cursor, grid(slot), click), Pad::empty());
            }
            assert_eq!(poll(&mut cursor, grid(slot), None), key);
            if !key.is_empty() {
                assert_eq!(poll(&mut cursor, grid(slot), None), key);
            }
        }
        for _ in 0..10 {
            assert_eq!(poll(&mut cursor, grid(8), None), Pad::empty());
        }
        assert_eq!(poll(&mut cursor, grid(8), click), Pad::A);
        assert_eq!(poll(&mut cursor, grid(8), None), Pad::A);
        assert_eq!(poll(&mut cursor, grid(8), click), Pad::empty());
    }
    #[test]
    fn scrolling_observes_the_thumb_and_cancels_on_manual_input() {
        let mut cursor = ReserveClick::default();
        assert_eq!(poll(&mut cursor, grid(5), Some((36, 68))), Pad::UP);
        for _ in 0..10 {
            poll(&mut cursor, grid(5), None);
        }
        let next = ReserveGrid {
            thumb: Some(124),
            ..grid(5)
        };
        assert_eq!(poll(&mut cursor, next, None), Pad::UP);
        let mut buttons = Pad::B;
        cursor.poll(Some(next), None, &mut buttons);
        assert_eq!(buttons, Pad::B);
        for _ in 0..20 {
            assert_eq!(poll(&mut cursor, grid(3), None), Pad::empty());
        }
        assert_eq!(poll(&mut cursor, grid(3), Some((313, 182))), Pad::DOWN);
        cursor.poll(None, None, &mut Pad::empty());
        assert_eq!(poll(&mut cursor, grid(3), None), Pad::empty());
    }
}
