//! Discrete selections belong to one item. Moving their individual
//! background quads between two items can erase both captions.
use super::*;

#[derive(Default, PartialEq, Eq)]
struct Selection {
    page: &'static str,
    rows: Option<RowList>,
    grid: Option<u8>,
    answer: Option<i32>,
    file: Option<u16>,
    parent: Option<u8>,
    party: Option<u8>,
    target: Option<u8>,
}

#[derive(Default)]
pub(crate) struct Motion {
    last: Selection,
    frame: u64,
    held: bool,
    slide: f32,
    scroll: f32,
}

impl Motion {
    // Run once per present. Work with the same rectangles the pointer
    // uses, and clear motion across cuts, replay seeks and mode changes.
    pub fn advance(&mut self, plan: &mut Layout, frame: u64, upper_mid: bool) -> bool {
        let continuous = self.frame + 1 == frame;
        self.frame = frame;
        if continuous && self.held && upper_mid && plan.page == "mission-log" {
            *plan = Layout::empty("mission-transition");
        }
        self.held = plan.hold_menu();
        let next = Selection {
            page: plan.page,
            rows: plan.row_list,
            grid: plan.commands.map(|g| g.focus),
            answer: plan.choices.map(|a| a.focus),
            file: plan.file_list.and_then(|f| f.focus),
            parent: plan.partners.map(|p| p.focus),
            party: plan.reserve_grid.map(|p| p.focus),
            target: plan.targets.map(|t| t.focus),
        };
        let old = std::mem::replace(&mut self.last, next);
        let same = continuous && old == self.last;
        if continuous && plan.page == "mission-log" {
            // The journal has separate 10-unit rows on a 13.5-unit
            // pitch. Ease a new selection from the gap, or scroll all
            // nine entries together when the list moves under the cursor.
            if old.page != plan.page {
                self.slide = 0.;
                self.scroll = 6.;
            } else if let (Some(a), Some(b)) = (old.rows, self.last.rows) {
                if a.thumb != b.thumb {
                    self.slide = 0.;
                    self.scroll = if a.thumb < b.thumb { 6. } else { -4. };
                } else if a.focus != b.focus {
                    self.scroll = 0.;
                    self.slide = if a.focus < b.focus { -2.5 } else { 2.5 };
                }
            }
            for part in &mut plan.parts {
                let [_, y, w, h] = part.source;
                if part.lower && w == 305. && h == 18. {
                    part.dest[1] += self.scroll;
                    if self
                        .last
                        .rows
                        .is_some_and(|row| y == 25. + 18. * f32::from(row.focus))
                    {
                        part.dest[1] += self.slide;
                    }
                }
            }
            self.slide = settle(self.slide);
            self.scroll = settle(self.scroll);
        } else {
            self.slide = 0.;
            self.scroll = 0.;
        }
        same && plan.painted.is_none()
            && plan
                .parts
                .iter()
                .any(|p| p.lower && !p.order && p.rim.is_none())
    }
}

fn settle(x: f32) -> f32 {
    if x.abs() < 0.75 {
        0.
    } else {
        x * 0.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mission_cut_holds_only_the_intermediate_picture_and_drops_old_hits() {
        let mut m = Motion::default();
        m.advance(&mut Layout::empty("mission-transition"), 5, false);
        let make = || {
            let mut p = Layout::empty("mission-log");
            p.add(true, [0., 25., 305., 18.], 0., 75., 1.);
            p
        };
        let mut between = make();
        assert!(!m.advance(&mut between, 6, true));
        assert!(between.hold_menu());
        let mut shown = make();
        assert!(!m.advance(&mut shown, 7, false));
        assert_eq!(shown.parts[0].dest[1], 81.);
        let mut next = make();
        assert!(m.advance(&mut next, 8, false));
        assert_eq!(next.parts[0].dest[1], 78.);
        let mut seek = make();
        assert!(!m.advance(&mut seek, 16, true));
        assert_eq!(seek.parts[0].dest[1], 75.);
    }
}
