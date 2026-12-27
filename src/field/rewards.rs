//! RESULT draws its background first, then each member and finally the stock
//! and enemy list on the touch LCD. Collect one complete draw before placing
//! the blocks. The game owns the text, gauges, pulses and every item row.
use super::{place, Vertex};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
struct Contents {
    active: u8,
    reserves: u8,
    enemies: u8,
    drops: u8,
    pending: u8,
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Rewards {
    pub(crate) showing: bool,
    current: Contents,
    prior: Contents,
    empty: u8,
}
#[derive(Clone, Copy)]
pub(crate) struct Row {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
}
pub(crate) struct Composition {
    party: Row,
    loot_y: f32,
    pub reserve: Row,
    pub enemy: Row,
    pub reserves: usize,
    pub columns: usize,
    pub enemies: usize,
}
impl Contents {
    fn place(self) -> Option<Composition> {
        let count = self.active.count_ones();
        if count == 0 || (1..=8).contains(&self.pending) {
            return None;
        }
        let (n, m) = (self.reserves as usize, self.enemies as usize);
        let loot_height = if self.drops == 0 {
            0.
        } else {
            12. + 18. * self.drops.div_ceil(2) as f32
        };
        let end = 240. - loot_height;
        let span = 95. * count as f32 - 10.;
        let enemy_width = m as f32 * 100.;
        // Reflow the six-column stock instead of stranding the seventh
        // member in a second row. Both rows stay balanced for a large stock.
        let columns = if n > 9 { n.div_ceil(2) } else { n.max(1) };
        // A short party and one or two analyzed species fit side by side.
        let side = count <= 2 && n == 0 && (1..=2).contains(&m);
        let (party, enemy, reserve) = if side {
            let k = ((end - 43.) / 125.)
                .min(369. / (span + enemy_width))
                .min(1.5);
            let start = (400. - k * (span + enemy_width) - 17.) * 0.5;
            let mid = (end + 30.) * 0.5;
            (
                Row {
                    x: start,
                    y: mid - k * if count == 1 { 56. } else { 62.5 },
                    scale: k,
                },
                Row {
                    x: start + span * k + 17.,
                    y: mid - k * 25.,
                    scale: k,
                },
                Row {
                    x: 0.,
                    y: 0.,
                    scale: 1.,
                },
            )
        } else {
            let gap = if n == 0 || m == 0 { 0. } else { 8. };
            let rows = n.div_ceil(columns).max(1) as f32;
            let stock = n.min(columns) as f32 * 50. / rows;
            let k = ((388. - gap) / (enemy_width + stock).max(1.)).min(if self.drops == 0 {
                1.16
            } else {
                0.96
            });
            let x = (400. - (enemy_width + stock) * k - gap) * 0.5;
            let y = if n + m == 0 { end } else { end - 56. * k - 3. };
            let size = ((y - 39.) / 125.).min(388. / span).min(1.21);
            (
                Row {
                    x: (400. - span * size) * 0.5,
                    y: (y + 30. - 125. * size) * 0.5,
                    scale: size,
                },
                Row {
                    x: x + stock * k + gap,
                    y: y + 3. * k,
                    scale: k,
                },
                Row {
                    x,
                    y,
                    scale: k / rows,
                },
            )
        };
        Some(Composition {
            party,
            enemy,
            reserve,
            reserves: n,
            columns,
            enemies: m,
            loot_y: end,
        })
    }
}
impl Rewards {
    pub fn next(self) -> Self {
        Self {
            prior: self.current,
            ..Default::default()
        }
    }
    pub fn layout(self) -> Option<Composition> {
        self.prior.place()
    }
    pub fn lower(&mut self, rect: [f32; 4]) {
        let [x, y, r, b] = rect;
        if r - x == 46. && b - y == 52. && y >= 0. && b <= 168. {
            self.current.reserves = (self.current.reserves + 1).min(18);
        }
        if r - x == 96. && y == 177. && b == 217. {
            self.current.enemies = (self.current.enemies + 1).min(3);
        }
    }
    pub fn upper(&mut self, dim: u32, rect: [f32; 4], v: &mut [Vertex]) {
        let [x, y, r, b] = rect;
        if dim == 0x1000080 && rect == [-8., -8., 408., 171.] {
            self.showing = true;
            for p in v {
                if p[0][1] == 171. {
                    p[0][1] = 248.;
                }
            }
            return;
        }
        if !self.showing || b <= 31. {
            return;
        }
        if dim == 0x1000080 && y == 37. && r - x == 79. && matches!(b as i32, 149 | 162) {
            let bit = 1 << ((x - 18.) / 95.).round().clamp(0., 3.) as u8;
            // EMPTY begins with a translucent navy tile. Occupied cells
            // start directly with the silver frame on the same coordinates.
            if v[0][1][0] < 0.1 {
                self.empty |= bit;
            }
            if self.empty & bit == 0 {
                self.current.active |= bit;
            }
        }
        // The strip arrives before either the loot or NOT FOUND. At
        // that point zero is still unknown. Count the left end cap by
        // its atlas cell even while both item columns start off-screen.
        if dim == 0x1000080 && rect == [-8., 171., 408., 180.] {
            // A custom text pack may omit the empty message. Never leave
            // the members hidden in that case.
            if self.prior.active == 0 || self.prior.pending != 0 {
                self.current.pending = self.prior.pending.saturating_add(1);
            }
        }
        if dim == 0x1000080
            && r - x == 20.
            && b - y == 18.
            && y >= 183.
            && v[0][2][..2] == [36. / 256., 0.]
        {
            self.current.drops = (self.current.drops + 1).min(6);
            self.current.pending = 0;
        }
        // Use the text line rather than a particular localized glyph.
        if dim == 0x4000100 && y == 203. && b == 217. {
            self.current.pending = 0;
        }
        let hide = |v: &mut [Vertex]| {
            for p in v {
                p[0][0] = -16.;
            }
        };
        let Some(layout) = self.layout() else {
            hide(v);
            return;
        };
        if y >= 171. {
            // Omit the empty loot well, including the NOT FOUND glyphs.
            if self.prior.drops == 0 {
                hide(v);
                return;
            }
            let shift = if self.prior.drops == 1 && r - x < 400. && y >= 180. {
                98.
            } else {
                0.
            };
            place(v, 0., 171., shift, layout.loot_y, 1.);
        } else {
            let slot = ((x - 7.) / 95.).floor().clamp(0., 3.) as u8;
            let bit = 1 << slot;
            if self.prior.active & bit == 0 || self.empty & bit != 0 {
                hide(v);
                return;
            }
            let index = (self.prior.active & (bit - 1)).count_ones();
            let p = layout.party;
            place(
                v,
                12. + slot as f32 * 95.,
                37.,
                p.x + index as f32 * 95. * p.scale,
                p.y,
                p.scale,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn entering_item_columns_do_not_resize_the_party() {
        let draw = |mut rewards: Rewards, items: &[f32]| {
            let mut v = [Vertex::default(); 4];
            v[0][1][0] = 1.;
            rewards.upper(0x1000080, [-8., -8., 408., 171.], &mut v);
            rewards.upper(0x1000080, [-8., 171., 408., 180.], &mut v);
            for x in [18., 113., 208., 303.] {
                rewards.upper(0x1000080, [x, 37., x + 79., 149.], &mut v);
            }
            for &x in items {
                v[0][2][0] = 36. / 256.;
                rewards.upper(0x1000080, [x, 183., x + 20., 201.], &mut v);
                v[0][2][0] = 56. / 256.;
                rewards.upper(0x1000080, [x + 162., 183., x + 182., 201.], &mut v);
            }
            rewards.lower([12., 177., 108., 217.]);
            rewards.next()
        };
        let mut r = Rewards::default();
        for _ in 0..5 {
            r = draw(r, &[]);
            assert!(r.layout().is_none());
        }
        r = draw(r, &[420., 420.]);
        assert_eq!(r.prior.drops, 2);
        let first = r.layout().unwrap().party;
        let last = draw(r, &[11., 207.]).layout().unwrap().party;
        assert_eq!(
            (first.x, first.y, first.scale),
            (last.x, last.y, last.scale)
        );
    }

    #[test]
    fn no_placeholders_and_no_loot_well_after_the_first_battle() {
        let c = Contents {
            active: 1,
            enemies: 1,
            ..Default::default()
        };
        let r = c.place().unwrap();
        assert_eq!(r.loot_y, 240.);
        assert!(r.party.scale > 1.);
        assert!(r.party.x + 85. * r.party.scale < r.enemy.x);
        assert!(
            r.enemy.y > r.party.y
                && r.enemy.y + 50. * r.enemy.scale < r.party.y + 112. * r.party.scale
        );
    }
    #[test]
    fn keep_the_last_reserve_analysis_and_all_three_loot_rows_on_screen() {
        for n in [0, 1, 5, 6, 7, 10, 15, 17] {
            for enemies in 1..=3 {
                for drops in 0..=6 {
                    let r = Contents {
                        active: 15,
                        reserves: n,
                        enemies,
                        drops,
                        pending: 0,
                    }
                    .place()
                    .unwrap();
                    let p = r.party;
                    assert!(p.x >= 0. && p.x + 370. * p.scale <= 400. && p.y >= 30.);
                    assert!(p.y + 125. * p.scale <= r.reserve.y);
                    let stock_height = (n as usize).div_ceil(r.columns) as f32 * 56.;
                    assert!(r.reserve.y + stock_height * r.reserve.scale <= r.loot_y);
                    assert!(r.enemy.x + 100. * enemies as f32 * r.enemy.scale <= 400.);
                    assert!(r.enemy.y + 50. * r.enemy.scale <= r.loot_y);
                    assert!(r.loot_y + 18. * drops.div_ceil(2) as f32 <= 240.);
                }
            }
        }
    }
}
