//! The target sheet is the last place Redux prints a queued skill's name.
//! Retain its original lettering until the corresponding command is undone.
//! The game still owns the turn, actor order and confirmation.
use super::*;

#[derive(Default)]
pub(super) struct Orders {
    entries: [Option<Screen>; 4],
    roster: Option<Screen>,
    last: u64,
}

impl Grid<'_> {
    pub(super) fn actor(&self) -> Option<usize> {
        (0..4).find(|&n| {
            let [r, g, b] = self.rgb(80 * n + 6, 14);
            r > 115 && g > 115 && b < 22 && r.abs_diff(g) < 8 && self.occupied(n)
        })
    }
    // A filled-in action displaces the long STANDBY label. Only match
    // the command stamp, never its animated cyan/yellow background.
    fn standby(&self, i: usize) -> bool {
        let x = 80 * i;
        let dark = (0..13)
            .map(|y| {
                (14..68)
                    .filter(|&u| self.rgb(x + u, y).into_iter().max().unwrap() < 6)
                    .count()
            })
            .sum::<usize>();
        dark > 142
    }
    fn same_member(&self, other: &Grid<'_>, x: usize) -> bool {
        // The animated focus tint moves a few antialiased edge pixels
        // across the ink threshold. Match both the name and the face.
        let differences = |cols: std::ops::Range<usize>, rows: std::ops::Range<usize>| {
            rows.map(|j| {
                cols.clone()
                    .filter(|&i| self.bright(x + i, j) != other.bright(x + i, j))
                    .count()
            })
            .sum::<usize>()
        };
        differences(5..75, 17..25) <= 12 && differences(10..70, 30..65) <= 100
    }
}

impl Orders {
    pub(super) fn advance(&mut self, plan: &mut Layout, g: &Grid<'_>, frame: u64, hud: Hud) {
        if frame > self.last + 1
            || !hud.search
            || matches!(plan.page, "action" | "negotiation" | "analysis")
        {
            self.entries.fill(None);
            self.roster = None;
        }
        self.last = frame;
        if !hud.search {
            return;
        }
        if plan.page == "battle" {
            self.complete_cards(plan, g);
        }
        let decision = plan.page == "choice"
            && plan.choices.is_some()
            // A dialogue/negotiation underline is almost black here;
            // its dimmed TALK column may also resemble an issued order.
            && (7..20).contains(&g.rgb(19, 18)[2])
            && !g.talking()
            && g.rgb(5, 14)[1] > 65
            && !g.standby(0);
        if !decision && !matches!(plan.page, "battle" | "target") {
            return;
        }
        let focus = g.actor();
        if !decision {
            if let Some(actor) = focus {
                self.entries[actor + 1..].fill(None);
                if plan.page == "target" {
                    self.entries[actor] = Some(g.0.clone());
                } else if g.standby(actor) {
                    self.entries[actor] = None;
                }
            }
        }
        let mut row = 0;
        for (i, entry) in self.entries.iter_mut().enumerate() {
            if !g.occupied(i) {
                *entry = None;
                continue;
            }
            if !decision && Some(i) == focus {
                continue;
            }
            if g.standby(i) {
                *entry = None;
                continue;
            }
            if plan.page == "battle" {
                continue;
            }
            if let Some(src) = entry.as_ref().filter(|s| s.1 == g.0 .1) {
                plan.order(src, i, row);
                row += 1;
            } else {
                // On a mid-turn resume there is no historical label. Keep
                // the live action icon and name instead of guessing a skill.
                let x = 80. * i as f32;
                let y = 41. + row as f32 * 16.;
                if !decision {
                    plan.badge([x + 18., 36., 44., 22.], 310., y, 0.68);
                }
                plan.badge([x, 0., 80., 26.], 340., y, 0.58);
                row += 1;
            }
        }
    }
    // The guest draws the selected Medicine row on top of the race and
    // level baseline. Retain that band from the same member's clean card.
    // HP, MP, focus and the command stamp always use the current frame.
    fn complete_cards(&mut self, plan: &mut Layout, g: &Grid<'_>) {
        if !plan.parts.iter().any(|p| p.lower && p.source[3] == 82.) {
            self.roster = Some(g.0.clone());
            return;
        }
        let old = self
            .roster
            .as_ref()
            .filter(|s| s.1 == g.0 .1 && s.2 == g.0 .2);
        let mut matched = Vec::new();
        for p in plan
            .parts
            .iter_mut()
            .filter(|p| p.lower && p.source[3] == 82.)
        {
            let x = p.source[0] as usize;
            if let Some(before) = old.map(Grid) {
                if before.same_member(g, x) {
                    matched.push(p.source[0]);
                    continue;
                }
            }
            p.dest[1] = 240. - p.dest[3];
        }
        if let Some(src) = old.filter(|_| !matched.is_empty()) {
            plan.orders = Some(src.clone());
            for x in matched {
                plan.badge([x, 82., 80., 14.], x * 0.6, 231.6, 0.6);
                plan.parts.last_mut().unwrap().order = true;
            }
        }
    }
}
impl Layout {
    pub(super) fn badge(&mut self, source: Rect, x: f32, y: f32, k: f32) {
        self.add(true, source, x, y, k);
        self.parts.last_mut().unwrap().active = false;
    }
    fn order(&mut self, src: &Screen, actor: usize, row: usize) {
        // Use one small read-only texture for all four strips. Keep original
        // resolution through both draws, including the native element icons.
        let k = (src.2 / 240) as usize;
        let w = 320 * k;
        let sheet = self
            .orders
            .get_or_insert_with(|| (Arc::new(vec![0; 4 * w * 96 * k]), w as u32, (96 * k) as u32));
        let out = Arc::make_mut(&mut sheet.0);
        let mut copy = |x: usize, y: usize, dx: usize, dy: usize, width: usize, height: usize| {
            for j in 0..height * k {
                let a = 4 * ((y * k + j) * src.1 as usize + x * k);
                let b = 4 * (((24 * row + dy) * k + j) * w + dx * k);
                out[b..b + 4 * width * k].copy_from_slice(&src.0[a..a + 4 * width * k]);
            }
        };
        let x = 80 * actor;
        copy(x + 17, 36, 0, 0, 46, 24);
        copy(x + 1, 14, 46, 0, 78, 12);
        copy(x + 1, 69, 46, 12, 78, 12);
        copy(55, 100, 124, 0, 164, 24);
        let len = if self.page == "target" {
            let g = Grid(src);
            let last = (162..219)
                .rev()
                .find(|&x| (103..120).any(|y| g.bright(x, y)));
            last.map_or(234., |x| (x + 75).min(288) as f32)
        } else {
            288.
        };
        let scale = if self.page == "target" {
            (138. / len).min(0.60)
        } else {
            0.6
        };
        self.badge(
            [0., (24 * row) as f32, len, 24.],
            395. - len * scale,
            41. + row as f32 * 16.,
            scale,
        );
        self.parts.last_mut().unwrap().order = true;
    }
}
