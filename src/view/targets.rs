//! Only a green cursor on the live target sheet owns a confirmation.
//! The smaller green frames on an all-enemy attack are not cursors.
use super::{Grid, Layout, ListColumn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Enemy,
    Ally,
    Party,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Targets {
    pub focus: u8,
    mask: u16,
    kind: Kind,
}

impl Targets {
    pub fn same_options(self, other: Self) -> bool {
        self.kind == other.kind && self.mask == other.mask
    }

    pub fn hit(self, x: f32, y: f32, touch: Option<(u16, u16)>) -> Option<u8> {
        // The bottom-left portrait in the enemy's status bar also works
        // when there is only one foe and no row of small portraits.
        if self.kind == Kind::Enemy && (42.0..76.).contains(&x) && (204.0..237.).contains(&y) {
            return Some(self.focus);
        }
        let (u, v) = touch?;
        if self.kind != Kind::Enemy {
            let slot = (u / 80) as u8;
            // On a party-wide action every lit card owns the same Confirm.
            return (v < 96 && self.mask & (1 << slot) != 0).then_some(
                if self.kind == Kind::Party {
                    self.focus
                } else {
                    slot
                },
            );
        }
        (0..11).find(|&i| {
            let extent = if i == self.focus { 19 } else { 17 };
            let center = 30 + 26 * u16::from(i);
            self.mask & (1 << i) != 0
                && (center - extent..center + extent).contains(&u)
                && (158 - extent..158 + extent).contains(&v)
        })
    }
}

impl Grid<'_> {
    fn enemy_targets(&self) -> Option<Targets> {
        let mut mask = 0;
        let mut focus = None;
        // Even and odd groups use alternating centres, 52 pixels apart.
        for i in 0..11 {
            let x = 30 + 26 * i;
            let selected = [139, 176].into_iter().all(|y| {
                [x - 9, x + 9].into_iter().all(|u| {
                    let [r, g, b] = self.rgb(u, y);
                    r > 100 && g > 215 && b < 90
                })
            });
            let rim = || {
                [141, 174].into_iter().all(|y| {
                    [x - 9, x, x + 9].into_iter().all(|u| {
                        let [r, g, b] = self.rgb(u, y);
                        r > 125 && g > 125 && b > 115
                    })
                })
            };
            if selected && focus.replace(i as u8).is_some() {
                return None;
            }
            if selected || rim() {
                mask |= 1 << i;
            }
        }
        Some(Targets {
            focus: focus?,
            mask,
            kind: Kind::Enemy,
        })
    }

    fn ally_targets(&self) -> Option<Targets> {
        // An item or skill remains raised beneath the recipient cursor.
        self.row_list(&[ListColumn::Battle])?;
        let mut mask = 0u16;
        let mut lit = 0u16;
        for i in 0..4 {
            if self.occupied(i) {
                mask |= 1 << i;
                let [r, g, b] = self.rgb(80 * i + 6, 14);
                if g > 180 && g > r && b < 90 {
                    lit |= 1 << i;
                }
            }
        }
        let focus = lit.trailing_zeros() as u8;
        match lit.count_ones() {
            0 => None,
            1 => Some(Targets {
                focus,
                mask,
                kind: Kind::Ally,
            }),
            _ => Some(Targets {
                focus,
                mask: lit,
                kind: Kind::Party,
            }),
        }
    }
}

impl Layout {
    pub(super) fn battle_input(&mut self, g: &Grid<'_>) {
        let keys = g.strip_keys();
        if !keys[5] {
            return;
        }
        self.targets = if self.page == "target" {
            g.enemy_targets()
        } else if self.row_list.is_none() && self.commands.is_none() {
            g.ally_targets()
        } else {
            None
        };
        // Root combat has B ---; only the open command menus and the
        // target sheet have B BACK. Exclude the action and notice strips.
        if keys[4] && (self.commands.is_some() || self.row_list.is_some() || self.targets.is_some())
        {
            self.key_strip = Some(keys);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simultaneous_recipients_share_one_confirmation() {
        let group = Targets {
            focus: 0,
            mask: 0b1011,
            kind: Kind::Party,
        };
        assert_eq!(group.hit(0., 0., Some((240, 59))), Some(0));
        assert_eq!(group.hit(0., 0., Some((168, 35))), None);
        assert_eq!(group.hit(0., 0., Some((80, 98))), None);
        let single = Targets {
            kind: Kind::Ally,
            ..group
        };
        assert!(!single.same_options(group));
        assert_eq!(single.hit(0., 0., Some((240, 59))), Some(3));
    }

    #[test]
    fn enemy_portraits_leave_gaps_and_keep_the_status_portrait_live() {
        let grid = Targets {
            focus: 3,
            mask: 0b10101000,
            kind: Kind::Enemy,
        };
        assert_eq!(grid.hit(0., 0., Some((89, 139))), Some(3));
        assert_eq!(grid.hit(0., 0., Some((130, 157))), None);
        assert_eq!(grid.hit(0., 0., Some((212, 158))), Some(7));
        assert_eq!(grid.hit(0., 0., Some((212, 176))), None);
        assert_eq!(grid.hit(62., 221., None), Some(3));
    }
}
