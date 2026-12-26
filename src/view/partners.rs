//! Basic fusion uses a three-column roster, then a scrolling list of
//! partner/result pairs with the selected pair fixed in the middle.
use super::{Grid, Layout};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Partners {
    pub second: bool,
    pub focus: u8,
    pub thumb: Option<u8>,
    pub occupied: u16,
    pub confirm: bool,
}

impl Partners {
    pub fn cell(self, x: u16, y: u16) -> Option<u8> {
        let slot = if self.second {
            if !(104..=199).contains(&x) && !(204..=303).contains(&x) {
                return None;
            }
            match y {
                14..=51 => 0,
                60..=103 => 1,
                106..=143 => 2,
                146..=185 => 3,
                _ => return None,
            }
        } else {
            let y = y.checked_sub(18)?;
            // The selected rim reaches two pixels above and below
            // the normal card. Test it before the next rank.
            let left = u16::from(self.focus % 3) * 102;
            let top = u16::from(self.focus / 3) * 42;
            if (left..left + 100).contains(&x) && (top..top + 44).contains(&y) {
                return Some(self.focus);
            }
            if x >= 303 || y >= 168 || !(2..=97).contains(&(x % 102)) || y % 42 < 2 {
                return None;
            }
            let i = (x / 102 + 3 * (y / 42)) as u8;
            i
        };
        (self.occupied & (1 << slot) != 0).then_some(slot)
    }
}

impl Grid<'_> {
    pub(super) fn partners(&self, keys: [bool; 6]) -> Option<Partners> {
        if !keys[3] || !keys[4] {
            return None;
        }
        let thumb = (39..174)
            .find(|&y| self.rgb(312, y) == [72, 152, 255])
            .map(|y| y as u8);
        let mut grid = Partners {
            second: self.rgb(7, 57) == [72, 152, 255] && self.rgb(7, 105) == [72, 152, 255],
            focus: 1,
            occupied: 0,
            thumb,
            confirm: keys[5],
        };
        if grid.second {
            // The neighbouring recipes are dimmed. Detect the partner
            // border, not the result: a recipe can have no valid result.
            grid.occupied = 2;
            for (slot, y) in [(0, 14), (2, 106), (3, 146)] {
                if [119, 165].into_iter().all(|x| self.rgb(x, y + 1)[1] < 38) {
                    grid.occupied |= 1 << slot;
                }
            }
        } else {
            let mut focus = None;
            for i in 0..12 {
                let x = 14 + i % 3 * 102;
                let y = 18 + i / 3 * 42;
                let [r, g, b] = self.rgb(x, y + 2);
                if r > 110 && g > 130 && b > 45 {
                    grid.occupied |= 1 << i;
                }
                if [x, x + 50].into_iter().all(|u| {
                    let [_, g, b] = self.rgb(u, y);
                    g > 180 && b < 105
                }) {
                    if focus.replace(i as u8).is_some() {
                        return None;
                    }
                    grid.occupied |= 1 << i;
                }
            }
            grid.focus = focus?;
        }
        Some(grid)
    }
}

impl Layout {
    pub(super) fn partner_sheet(&mut self, grid: Partners, keys: [bool; 6]) {
        self.parts.clear();
        self.console_back();
        self.partners = Some(grid);
        self.key_strip = Some(keys);
        // Keep the face, name, stats and six skills on the same plane.
        // The stock heading and description fit below the stats while
        // all four card rows remain visible below the skill plate.
        let k = 240. / (159. + 192. * 174. / 320.);
        let left = 200. * (1. - k);
        let split = left + 208. * k;
        self.add(false, [0., 0., 400., 224.], left, 0., k);
        self.add(
            true,
            [0., 14., 320., 174.],
            split,
            159. * k,
            192. * k / 320.,
        );
        // Keep fusion level, phase and stock together on one line.
        let info = 224. * k;
        self.badge([0., 0., 93., 12.], left, info + 4., 0.8);
        self.add(false, [317., 202., 83., 38.], left + 75., info, 0.47);
        self.badge([236., 0., 84., 12.], split - 70., info + 4., 0.8);
        self.note(left, 240. - 30. * 208. * k / 320., 208. * k / 320.);
    }
}
