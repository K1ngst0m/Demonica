//! Native cells in the battle and Team pickers. The active party contains
//! four slots. Each stock row has three, even when a slot is empty.
use super::Grid;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReserveGrid {
    pub focus: u8,
    pub thumb: Option<u8>,
    pub party: u8,
    pub battle: bool,
}
impl ReserveGrid {
    pub fn cell(self, x: u16, y: u16) -> Option<u8> {
        match (x, y) {
            (0..=319, 0..=95) if self.battle || y >= 12 => {
                let index = (x / 80) as u8;
                (self.party & (1 << index) != 0).then_some(index)
            }
            (1..=302, 102..=186) if (x - 1) % 101 < 99 => {
                let column = ((x - 1) / 101) as u8;
                // The glowing edge extends across the shared boundary.
                if (144..=145).contains(&y) && self.focus >= 4 && (self.focus - 4) % 3 == column {
                    return Some(self.focus);
                }
                Some(if y < 145 { 4 + column } else { 7 + column })
            }
            _ => None,
        }
    }
}

impl Grid<'_> {
    pub(super) fn stock_track(&self) -> bool {
        self.rgb(312, 105) == [255; 3] && self.rgb(312, 182) == [255; 3]
    }

    pub(super) fn reserve_party(&self, battle: bool) -> u8 {
        // In Change, the commander's gold frame stays lit but the card
        // inside it is dimmed blue. A vacant position is a summon target.
        // Revival items keep the commander's HP strip black instead.
        let change =
            self.stock_track() && self.rgb(2, 93) == [255, 255, 0] && self.rgb(5, 80)[2] > 32;
        if !battle || change {
            return 0b1111;
        }
        (0..4)
            .filter(|&i| self.occupied(i))
            .fold(0, |mask, i| mask | (1 << i))
    }

    pub(super) fn reserve_grid(&self, battle: bool) -> Option<ReserveGrid> {
        // The gold rim marks the caster or first selection. Look for green
        // on the leading edge only. Row one's glow reaches y=145, just
        // below the leading edge of row two.
        let green = |x: usize, y: usize| {
            (x + 8..x + 72)
                .step_by(2)
                .filter(|&i| {
                    let [r, g, b] = self.rgb(i, y);
                    (90..215).contains(&r) && g > 225 && b < 138
                })
                .count()
                > 20
        };
        let mut selected = (0..10).filter(|&i| {
            if i < 4 {
                green(80 * i, 14)
            } else {
                green(1 + 101 * ((i - 4) % 3), 102 + 42 * ((i - 4) / 3))
            }
        });
        let focus = selected.next()?;
        if selected.next().is_some() {
            return None;
        }
        // Up can scroll the stock under a stationary cursor before reaching
        // the party. Read the blue thumb, not the white ends of the track.
        let thumb = (115..174).find(|&y| {
            let [r, g, b] = self.rgb(312, usize::from(y));
            r < 125 && g > 90 && b > 200
        });
        Some(ReserveGrid {
            focus: focus as u8,
            thumb,
            battle,
            party: self.reserve_party(battle),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    #[test]
    fn cursor_tracks_only_the_live_edge_at_both_resolutions() {
        for k in [1usize, 2] {
            let mut rgba = vec![0; 320 * 240 * 4 * k * k];
            let mut line = |start: usize, y: usize, color: [u8; 3]| {
                for x in start..start + 75 {
                    let i = 4 * ((y * k + k / 2) * 320 * k + x * k + k / 2);
                    rgba[i..i + 3].copy_from_slice(&color);
                }
            };
            line(2, 14, [255, 255, 0]);
            line(162, 17, [74, 94, 130]);
            line(104, 102, [151, 253, 29]);
            line(104, 145, [151, 253, 29]);
            let screen = (Arc::new(rgba), (320 * k) as u32, (240 * k) as u32);
            let g = Grid(&screen);
            let battle = g.reserve_grid(true).unwrap();
            assert_eq!(battle.focus, 5);
            assert_eq!(battle.cell(143, 145), Some(5));
            assert_eq!(battle.cell(143, 146), Some(8));
            assert_eq!(battle.cell(184, 53), None);
            assert_eq!(g.reserve_grid(false).unwrap().cell(184, 53), Some(2));
            assert_eq!(battle.cell(313, 138), None);
            assert_eq!(battle.cell(120, 190), None);
        }
    }
}
