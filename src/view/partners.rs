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
        // Keep the profile and the six skill slots stationary when picking
        // a second ingredient. Only the active pair needs full gauges.
        self.add(false, [0., 0., 400., 224.], 18., 0., 0.86);
        if grid.second {
            for (slot, sy, dy) in [(0, 14., 138.), (2, 104., 201.), (3, 146., 220.)] {
                if grid.occupied & (1 << slot) != 0 {
                    for col in 0..2 {
                        self.compact(
                            102. + 102. * col as f32,
                            sy,
                            204. + 90. * col as f32,
                            dy,
                            86.,
                            18.5,
                        );
                    }
                }
            }
            self.add(true, [101., 52., 205., 52.], 201., 157.5, 0.89);
            self.parts.last_mut().unwrap().dest[3] = 43.;
            self.add(true, [306., 14., 14., 174.], 388., 139., 0.56);
            self.badge([0., 52., 99., 8.], 6., 194., 0.84);
            self.compact(0., 62., 6., 201., 83., 19.);
            self.badge([0., 0., 93., 12.], 99., 194., 0.96);
            self.badge([236., 0., 84., 12.], 99., 208., 1.05);
            self.note(1., 222., 0.61);
        } else {
            for slot in 0..12 {
                if grid.occupied & (1 << slot) == 0 {
                    continue;
                }
                let (col, row) = ((slot % 3) as f32, (slot / 3) as f32);
                self.compact(
                    102. * col,
                    18. + 42. * row,
                    198. + 63. * col,
                    139. + 24.5 * row,
                    62.,
                    21.,
                );
            }
            self.add(true, [306., 14., 14., 174.], 388., 139., 0.56);
            self.badge([0., 0., 93., 12.], 8., 198., 0.95);
            self.badge([236., 0., 84., 12.], 105., 198., 0.97);
            self.note(1., 215., 0.61);
        }
    }

    // Keep the 32px face square. Reclaim the repeated analysis gauges
    // for the name and level; the full gauge is on the active profile.
    fn compact(&mut self, sx: f32, sy: f32, x: f32, y: f32, w: f32, h: f32) {
        let first = self.partners.is_some_and(|p| !p.second);
        let (offset, height) = if first { (0., 27.) } else { (1., 24.) };
        self.add(
            true,
            [
                sx + if first { 0. } else { 3. },
                sy + offset,
                if first { 61. } else { 58. },
                height,
            ],
            x,
            y,
            1.,
        );
        self.parts.last_mut().unwrap().dest = [x, y, w - h, h];
        // The result's UNREG tag extends past the right and lower
        // edges of its portrait. Keep that whole badge in the thumbnail.
        let art = if !first && sx == 204. {
            [sx + 60., sy + 1., 42., 40.]
        } else {
            [sx + 63., sy + if first { 7. } else { 5. }, 32., 32.]
        };
        self.add(true, art, x + w - h, y, h / art[2]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_the_picture_and_the_name_select_the_same_recipe() {
        for second in [false, true] {
            let grid = Partners {
                second,
                focus: 1,
                thumb: None,
                occupied: 0xfff,
                confirm: true,
            };
            let mut plan = Layout::empty("fusion-list");
            plan.partner_sheet(grid, [true; 6]);
            let pick = |x, y| plan.touch(x, y).and_then(|(a, b)| grid.cell(a, b));
            if second {
                for (i, y) in [147., 180., 211., 230.].into_iter().enumerate() {
                    for x in [220., 275., 310., 363.] {
                        assert_eq!(pick(x, y), Some(i as u8), "{x} {y}");
                    }
                }
                assert_eq!(pick(30., 211.), None);
            } else {
                for i in 0..12 {
                    let y = 149. + 24.5 * (i / 3) as f32;
                    for x in [209., 249.] {
                        assert_eq!(pick(x + 63. * (i % 3) as f32, y), Some(i));
                    }
                }
            }
        }
    }
}
