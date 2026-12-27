//! Redux prints queued actions on the enemy target sheet or the selected ally row.
//! Retain its original lettering until the corresponding command is undone.
//! The game still owns the turn, actor order and confirmation.
use super::*;

#[derive(Clone)]
struct Order {
    source: Screen,
    letters: Arc<[crate::field::ink::Letter]>,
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
    targeting: bool,
    menu: Option<Order>,
    roster: Option<Order>,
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
            self.targeting = false;
            self.menu = None;
            self.roster = None;
        }
        self.last = frame;
        if !hud.search {
            return;
        }
        // A confirmation overlays the first cards with the SELECT ring and
        // a white flash. Keep the last unobscured roster for queued stamps
        // when a replay starts after the earlier actors have already moved.
        if matches!(plan.page, "battle" | "target")
            && !plan.reserve_picker
            && !hud.dialogue
            && g.roster()
        {
            self.roster = Some(Order {
                source: g.0.clone(),
                letters: plan.order_text.live.clone(),
                row: None,
            });
        }
        // The guest erases one command sheet before sliding in the next.
        // Only bridge this while the same nameplates are on the battlefield.
        // Copy the visual layers alone, so old actions cannot receive a click.
        if plan.page == "battle"
            && !plan.reserve_picker
            && (plan.commands.is_some() || plan.row_list.is_some() || plan.targets.is_some())
        {
            self.menu = Some(Order {
                source: g.0.clone(),
                letters: plan.order_text.live.clone(),
                row: None,
            });
        } else if let Some(previous) = self.menu.take() {
            let old = Grid(&previous.source);
            if plan.page == "scene"
                && !hud.dialogue
                && !hud.stats
                && !hud.party
                && !hud.tutorial
                && !g.talking()
                && g.0 .1 == previous.source.1
                && g.roster()
                && (0..4).all(|i| {
                    g.occupied(i) == old.occupied(i)
                        && (!g.occupied(i) || g.same_member(&old, i * 80))
                })
            {
                let mut outgoing = Layout::empty("scene");
                outgoing.battle(&old, false, [0; 2]);
                for part in &mut outgoing.parts {
                    part.active = false;
                }
                plan.parts = outgoing.parts;
                plan.groups = outgoing.groups;
                plan.painted = Some(previous.source.clone());
                plan.order_text.held = Some(previous.letters.clone());
                self.menu = Some(previous);
            }
        }
        let decision = plan.page == "choice"
            && plan.choices.is_some()
            // A dialogue/negotiation underline is almost black here;
            // its dimmed TALK column may also resemble an issued order.
            && (7..20).contains(&g.rgb(19, 18)[2])
            && !g.talking()
            && g.rgb(5, 14)[1] > 65
            && !g.standby(0);
        // The target list disappears before the last STANDBY stamp changes.
        // Keep earlier orders while the combat nameplates are still present.
        // A choice returning to commands and an executed turn both end this
        // handoff. Never extend it to a dialogue, empty battlefield or gap.
        let handoff = self.targeting
            && matches!(plan.page, "scene" | "message" | "choice")
            && (7..=20).contains(&g.rgb(19, 18)[2])
            && g.rgb(5, 14)[1] > 65
            && !g.talking();
        self.targeting = plan.page == "target" || (handoff && !decision);
        if handoff && !decision {
            plan.parts.truncate(1);
            plan.groups.clear();
            if !hud.dialogue
                && g.actor()
                    .is_some_and(|i| ((i + 1)..4).any(|j| g.occupied(j) && g.standby(j)))
            {
                plan.party_cards(g, false);
            }
            self.draw(plan, g, true);
            return;
        }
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
                        letters: plan.order_text.live.clone(),
                        row: None,
                    });
                } else if g.standby(actor) {
                    self.entries[actor] = None;
                    self.pending = g.raised_order().map(|row| Pending {
                        actor,
                        order: Order {
                            source: g.0.clone(),
                            letters: plan.order_text.live.clone(),
                            row: Some(row),
                        },
                        targeted: false,
                    });
                }
            }
        }
        if plan.page != "battle" {
            self.draw(plan, g, decision);
        }
    }
    fn draw(&mut self, plan: &mut Layout, g: &Grid<'_>, decision: bool) {
        let focus = g.actor();
        let first = plan.parts.len();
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
                continue;
            }
            // The confirmation sheet whitens the live portraits. Its own
            // roster is already locked until the decision is undone.
            let recorded = entry.as_ref().filter(|s| {
                s.source.1 == g.0 .1 && (decision || g.same_member(&Grid(&s.source), i * 80))
            });
            let fallback = self
                .roster
                .as_ref()
                .filter(|s| s.source.1 == g.0 .1 && Grid(&s.source).occupied(i));
            if recorded.is_none() && fallback.is_none() && decision {
                continue;
            }
            plan.order(recorded, fallback, g.0, i, row);
            row += 1;
        }
        if row > 0 {
            plan.surround(
                first,
                [253.7, 103., 144.3, 16. * row as f32 + 4.],
                Tone::Dark,
            );
        }
    }
}
impl Layout {
    pub(super) fn badge(&mut self, source: Rect, x: f32, y: f32, k: f32) {
        self.add(true, source, x, y, k);
        self.parts.last_mut().unwrap().active = false;
    }
    fn order(
        &mut self,
        order: Option<&Order>,
        fallback: Option<&Order>,
        live: &Screen,
        actor: usize,
        row: usize,
    ) {
        let snapshot = order.or(fallback);
        let src = snapshot.map_or(live, |o| &o.source);
        let letters = snapshot.map_or_else(|| self.order_text.live.clone(), |s| s.letters.clone());
        self.order_text.member(&letters, actor, row);
        let label = order.and_then(|o| o.row);
        let (u, v) = label.unwrap_or((55, 102));
        let text_end = order.and_then(|_| self.order_text.command(&letters, row, [u, v]));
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

        if order.is_none() {
            // A mid-turn resume can lack the original spell name. Keep
            // the same columns and show the guest's actual command stamp.
            copy(x + 1, 0, 124, 5, 78, 13);
        } else if let Some((x, y)) = label {
            copy(x, y, 124, 2, 164, 20);
        } else {
            copy(55, 100, 124, 0, 164, 24);
        }
        // Only the move column scales to fit. The first two cells never
        // change width as more allies commit or the prompt opens.
        let g = Grid(src);
        if let Some((x, y)) = label.filter(|_| text_end.is_some()) {
            // The raised skill list has a black selector and larger cyan
            // text. Committed orders all use the navy target ribbon.
            for j in 0..24 * k {
                let color = match j / k {
                    0 | 23 => [5, 21, 45, 255],
                    1 | 22 => [47, 132, 215, 255],
                    _ => [10, 39, 77, 255],
                };
                let start = 4 * ((24 * row * k + j) * w + 124 * k);
                for px in out[start..start + 4 * 164 * k].chunks_exact_mut(4) {
                    px.copy_from_slice(&color)
                }
            }
            for j in 0..14 * k {
                let a = 4 * ((y * k + 3 * k + j) * src.1 as usize + (x + 2) * k);
                let b = 4 * ((24 * row * k + 5 * k + j) * w + 128 * k);
                out[b..b + 56 * k].copy_from_slice(&src.0[a..a + 56 * k]);
            }
        }
        let len = if let Some(end) = text_end {
            (end + 4.).clamp(119., 164.)
        } else if order.is_none() {
            78.
        } else {
            (u + 94..u + 164)
                .rev()
                .find(|&x| (v + 1..v + 18).any(|y| g.bright(x, y)))
                .map_or(119., |x| (x + 6 - u).clamp(119, 164) as f32)
        };
        let y = 106. + row as f32 * 16.;
        for (sx, w, x, dw) in [
            (4., 38., 257., 22.3),
            (46., 78., 279.3, 45.7),
            (124., len, 325., if order.is_none() { 45.7 } else { 70. }),
        ] {
            self.badge([sx, 24. * row as f32, w, 24.], x, y, 1.);
            let p = self.parts.last_mut().unwrap();
            p.dest = [x, y, dw, 14.];
            p.order = true;
        }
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
