//! Redux prints queued actions on the enemy target sheet or the selected ally row.
//! Retain its original lettering until the corresponding command is undone.
//! The game still owns the turn, actor order and confirmation.
use super::*;

#[derive(Clone)]
struct Order {
    source: Screen,
    // Ally targets highlight the cards in place, without an enemy sheet.
    row: Option<(usize, usize)>,
}

struct Pending {
    actor: usize,
    order: Order,
    targeted: bool,
}

#[derive(Default)]
pub(super) struct Orders {
    entries: [Option<Order>; 4],
    pending: Option<Pending>,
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
    // A green recipient can coexist with the acting unit's yellow cursor.
    // Until it clears the raised row is a pending order, not a list item.
    pub(super) fn choosing_ally(&self) -> bool {
        (0..4).any(|n| {
            let [r, green, b] = self.rgb(80 * n + 6, 14);
            green > 180 && green > r && b < 90 && self.occupied(n)
        })
    }
    // The raised action has a cyan outline around a black 20px band.
    // Skills have a portrait before the icon. Items start with the icon.
    fn raised_order(&self) -> Option<(usize, usize)> {
        for y in (94..=166).step_by(18) {
            if ![176, 232].into_iter().all(|x| {
                self.rgb(x, y - 1)[1] > 160
                    && self.rgb(x, y + 20)[1] > 160
                    && self.rgb(x, y) == [0; 3]
                    && self.rgb(x, y + 19) == [0; 3]
            }) {
                continue;
            }
            for x in [40, 14] {
                if [x, x + 13]
                    .into_iter()
                    .all(|i| [y + 5, y + 14].into_iter().all(|j| self.bright(i, j)))
                {
                    return Some((x - 2, y));
                }
            }
        }
        None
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
            self.pending = None;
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
        // The actor's yellow focus can disappear under a green recipient
        // and return while moving to another. Use the last clean card and
        // wait for its STANDBY stamp to change before displaying the row.
        if let Some(mut pending) = self.pending.take() {
            let i = pending.actor;
            // Revival replaces the list with stock. Profile / Skill are
            // already active during the slide, before the stats panel opens.
            let stock =
                plan.reserve_picker || g.strip_keys() == [true, true, false, false, true, true];
            let targeting = if stock {
                g.standby(i) && g.same_member(&Grid(&pending.order.source), i * 80)
            } else {
                pending.order.row == g.raised_order() && g.choosing_ally()
            };
            if plan.page == "battle" && (focus.is_none() || focus == Some(i)) && targeting {
                pending.targeted = true;
                self.pending = Some(pending);
                return;
            }
            if pending.targeted && !g.standby(i) && (decision || focus != Some(i)) {
                self.entries[i] = Some(pending.order);
            }
        }
        if !decision {
            if let Some(actor) = focus {
                self.entries[actor + 1..].fill(None);
                if plan.page == "target" {
                    self.entries[actor] = Some(Order {
                        source: g.0.clone(),
                        row: None,
                    });
                } else if g.standby(actor) {
                    self.entries[actor] = None;
                    self.pending = g.raised_order().map(|row| Pending {
                        actor,
                        order: Order {
                            source: g.0.clone(),
                            row: Some(row),
                        },
                        targeted: false,
                    });
                }
            }
        }
        // Leave a tall opponent's head clear. Keep the queue in one
        // position from targeting through the final Yes/No, above speech.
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
            if let Some(src) = entry.as_ref().filter(|s| s.source.1 == g.0 .1) {
                plan.order(src, i, row);
                row += 1;
            } else {
                // On a mid-turn resume there is no historical label. Keep
                // the live action icon and name instead of guessing a skill.
                let x = 80. * i as f32;
                let y = 106. + row as f32 * 16.;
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
    fn order(&mut self, order: &Order, actor: usize, row: usize) {
        let src = &order.source;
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
        if let Some((x, y)) = order.row {
            copy(x, y, 124, 2, 164, 20);
        } else {
            copy(55, 100, 124, 0, 164, 24);
        }
        let len = if self.page == "target" {
            let g = Grid(src);
            let (u, v) = order.row.unwrap_or((55, 102));
            let last = (u + 107..u + 164)
                .rev()
                .find(|&x| (v + 1..v + 18).any(|y| g.bright(x, y)));
            last.map_or(234., |x| (x + 130 - u).min(288) as f32)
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
            106. + row as f32 * 16.,
            scale,
        );
        self.parts.last_mut().unwrap().order = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lcd() -> Screen {
        (Arc::new(vec![0; 320 * 240 * 4]), 320, 240)
    }
    fn pixel(image: &mut Screen, x: usize, y: usize, c: [u8; 3]) {
        Arc::make_mut(&mut image.0)[4 * (320 * y + x)..][..3].copy_from_slice(&c);
    }
    fn list(x: usize, y: usize) -> Screen {
        let mut screen = lcd();
        for i in [176, 232] {
            for j in [y - 1, y + 20] {
                pixel(&mut screen, i, j, [145, 255, 255]);
            }
        }
        for i in [x, x + 13] {
            for j in [y + 5, y + 14] {
                pixel(&mut screen, i, j, [255; 3]);
            }
        }
        pixel(&mut screen, 6, 14, [255, 255, 0]);
        screen
    }

    #[test]
    fn selected_ally_label_uses_the_skill_or_item_icon() {
        for x in [14, 40] {
            for y in (94..=166).step_by(18) {
                let mut s = list(x, y);
                assert_eq!(Grid(&s).raised_order(), Some((x - 2, y)));
                pixel(&mut s, x, y + 5, [0; 3]);
                assert_eq!(Grid(&s).raised_order(), None);
            }
        }
    }

    #[test]
    fn ally_order_waits_for_commit_and_drops_on_cancel_or_gap() {
        let mut hud = Hud::default();
        hud.search = true;
        let selected = list(14, 130);
        let mut recipient = selected.clone();
        pixel(&mut recipient, 6, 14, [151, 253, 29]);
        let mut next = selected.clone();
        pixel(&mut next, 86, 14, [151, 253, 29]);
        let mut issued = lcd();
        for y in 0..13 {
            for x in 14..68 {
                pixel(&mut issued, x, y, [255; 3]);
            }
        }
        pixel(&mut issued, 86, 14, [255, 255, 0]);
        for reserve in [false, true] {
            // The stock picker replaces the list as the cursor moves
            // from the party to a fallen reserve, then returns on cancel.
            let mut party = lcd();
            pixel(&mut party, 6, 14, [151, 253, 29]);
            for x in [0, 53, 212, 265] {
                pixel(&mut party, x + 15, 222, [255; 3]);
            }
            let mut stock = lcd();
            pixel(&mut stock, 6, 14, [255, 255, 0]);
            let (first, second) = if reserve {
                (&party, &stock)
            } else {
                (&recipient, &next)
            };
            for (cancel, gap) in [(false, false), (true, false), (false, true)] {
                let mut orders = Orders::default();
                let mut plan = Layout::new(&selected, false, false, hud, false);
                plan.page = "battle";
                for (t, s) in [(1, &selected), (2, first), (3, second)] {
                    plan.reserve_picker = reserve && t == 3;
                    orders.advance(&mut plan, &Grid(s), t, hud);
                    assert!(orders.entries[0].is_none());
                }
                plan.reserve_picker = false;
                if cancel {
                    orders.advance(&mut plan, &Grid(&selected), 4, hud);
                }
                orders.advance(&mut plan, &Grid(&issued), 4 + u64::from(cancel || gap), hud);
                if cancel || gap {
                    assert!(orders.entries[0].is_none());
                } else {
                    let queued = orders.entries[0].as_ref().unwrap();
                    assert_eq!(queued.row, Some((12, 130)));
                    assert!(Arc::ptr_eq(&queued.source.0, &selected.0));
                }
            }
        }
    }
}
