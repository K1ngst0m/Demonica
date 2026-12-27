//! Battle phases keep the enemy's native name, markers and status rail.
//! Do not reuse a command hit target during playback or negotiation.
use super::*;
impl Grid<'_> {
    pub(super) fn tag(&self, y: usize) -> bool {
        (y..y + 9).any(|j| {
            (12..50)
                .filter(|&x| {
                    let [r, g, b] = self.rgb(x, j);
                    r > 145 && b > 145 && g < 132
                })
                .count()
                > 4
        })
    }
    pub(super) fn playback(&self) -> bool {
        self.count(90..310, 178..218) > 1480 && self.count(90..310, 6..40) < 600
    }
    pub(super) fn talking(&self) -> bool {
        // Speech bubble on the protagonist's TALK command. It persists
        // between the answer closing and the next line appearing.
        // The TALK stamp has a dark background. A white hit flash can
        // otherwise turn the first skill icon into a speech bubble.
        if !(2..13).any(|y| {
            (17..48)
                .filter(|&x| self.rgb(x, y).into_iter().max().unwrap() < 85)
                .count()
                >= 16
        }) {
            return false;
        }
        (1..13)
            .map(|y| {
                (2..14)
                    .filter(|&x| {
                        let [r, g, b] = self.rgb(x, y);
                        let low = r.min(g).min(b);
                        low > 100 && r.max(g).max(b) - low < 46
                    })
                    .count()
            })
            .sum::<usize>()
            >= 28
    }
}
impl Layout {
    pub(super) fn vitals(&mut self, members: u8) {
        // Party sprites can span multiple columns. Keep only the native
        // name, active border and HP/MP gauges, below the move banner.
        let slots = (0..4).filter(|i| members & (1 << i) != 0);
        let left = 200. - slots.clone().count() as f32 * 36.;
        for (n, i) in slots.enumerate() {
            self.badge(
                [2. + 79. * i as f32, 14., 79., 25.],
                left + 72. * n as f32,
                217.5,
                0.9,
            );
        }
    }

    pub fn impacts(&mut self, glyphs: &[crate::field::hits::Glyph], ram: &[u8], hd: bool) {
        if self.page != "action" || glyphs.is_empty() {
            return;
        }
        // Pack the game's glyphs once, preserving their animated sizes,
        // transparency and colours. Never sample pixels behind the text.
        // A weakness or critical label belongs to its own hit. Leave room
        // above that amount before stacking the next one on the same ally.
        let mut notices = [[false; 9]; 4];
        for g in glyphs.iter().filter(|g| g.notice()) {
            notices[g.anchor().0][g.hit] = true;
        }
        let scale = if hd { crate::hd_font::pack::S } else { 1 };
        let stride = 320 * scale;
        let mut sheet = Vec::new();
        let (mut u, mut v) = (1, 1);
        for g in glyphs {
            let (slot, x, y) = g.anchor();
            let Some(card) = self
                .parts
                .iter()
                .find(|p| p.lower && !p.order && p.source[0] == (2 + slot * 79) as f32)
            else {
                continue;
            };
            let center = card.dest[0] + 36.;
            if u + g.w + 1 > 320 {
                u = 1;
                v += 22;
            }
            if v + g.h > 96 {
                break;
            }
            let offset = (v as usize * stride + u as usize) * scale * 4;
            sheet.resize(sheet.len().max((v + 23) as usize * scale * stride * 4), 0);
            g.paint(ram, &mut sheet[offset..], stride, scale);
            let k = 0.78;
            let extra = notices[slot][..g.hit].iter().filter(|&&n| n).count();
            let dx = center + x * k;
            let baseline = if g.notice() { 218. } else { 214. };
            let dy = baseline + y * k - 16. * g.hit as f32 - 20. * extra as f32;
            self.badge([u as f32, v as f32, g.w as f32, g.h as f32], dx, dy, k);
            let part = self.parts.last_mut().unwrap();
            part.order = true;
            part.dest[2] = g.rect[2] * k;
            part.dest[3] = g.rect[3] * k;
            u += g.w + 2;
        }
        let height = sheet.len() / (stride * 4);
        if height > 0 {
            self.orders = Some((Arc::new(sheet), stride as u32, height as u32));
        }
    }
    // Cmdr Skill stays under Skill. Its selected art is dark ink on cyan,
    // so counting white text in the second row loses the selected command.
    fn battle_commands(&mut self, g: &Grid<'_>) -> bool {
        let Some(grid) = g.commands() else {
            return false;
        };
        let frame = |i: u8| {
            let x = 5 + usize::from(i % 4) * 78;
            let y = 102 + usize::from(i / 4) * 42;
            // An unavailable tile has a grey frame. Keep it visible but
            // leave its bit clear. The rows slide in before they accept input.
            [(8, 2), (63, 2), (1, 14)].into_iter().all(|(u, v)| {
                let [r, _, b] = g.rgb(x + u, y + v);
                b > 232 || (r > 58 && b > 100)
            })
        };
        if grid.enabled & !0x1f != 0 || !(0..3).all(frame) {
            return false;
        }
        let fourth = frame(3);
        let commander = frame(4);
        if !fourth && (commander || grid.enabled & 8 != 0) || !commander && grid.enabled & 16 != 0 {
            return false;
        }
        self.commands = Some(grid);
        let width = if fourth { 312. } else { 234. };
        let k = Self::PANEL_W / width;
        let y = Self::BASE
            - if commander {
                84. * k
            } else {
                42. * k + if fourth { 23. } else { 18.6 }
            };
        let x = Self::PANEL_X;
        let line = y + 42. * k;
        self.surround(
            self.parts.len(),
            [x - 3.3, y - 3., Self::PANEL_W + 7.5, Self::BASE - y + 6.3],
            Tone::Grid,
        );
        self.add(true, [4., 103., width, 42.], x, y, k);
        let left = if commander {
            self.add(true, [4., 145., 78., 42.], x, line, k);
            x + 78. * k
        } else {
            x
        };
        self.battle_help(g, left, line, Self::BASE - line);
        true
    }

    const PANEL_X: f32 = 192.6;
    const PANEL_W: f32 = 198.4;
    const BASE: f32 = 231.7;

    fn battle_help(&mut self, g: &Grid<'_>, left: f32, y: f32, h: f32) {
        let w = Self::PANEL_X + Self::PANEL_W - left;
        let end = (120..317)
            .rev()
            .find(|&x| (189..217).any(|y| g.bright(x, y)))
            .unwrap_or(144);
        let k = (h / 30.).min(w / (end + 3) as f32);
        let strip = (w / k).min(320.);
        // Exclude the two saturated vertical rails of the old LCD caption.
        self.fill([left, y, w, h]);
        self.badge(
            [5., 188., strip.min(315.) - 5., 30.],
            left + 5. * k,
            y + (h - 30. * k) * 0.5,
            k,
        );
    }

    fn narrow_card(&mut self, slot: usize, x: f32, y: f32, k: f32, active: bool) {
        for (v, h, dy) in [
            (0., 15., 0.),
            (35., 23., 15.),
            (15., 12., 38.),
            (70., 13., 50.),
        ] {
            self.add(true, [slot as f32 * 80., v, 80., h], x, y + dy * k, k);
            self.parts.last_mut().unwrap().active = active;
        }
    }

    pub(super) fn party_cards(&mut self, g: &Grid<'_>, live: bool) {
        let slots = (0..4).filter(|&i| g.occupied(i));
        let n = slots.clone().count();
        if n == 0 {
            return;
        }
        let k = if n == 4 { 0.53 } else { 0.613 };
        let y = 232.3 - 63. * k;
        self.surround(
            self.parts.len(),
            [3.4, y - 2.8, 80. * k * n as f32 + 5.6, 63. * k + 5.8],
            Tone::Team,
        );
        for (j, i) in slots.enumerate() {
            self.narrow_card(i, 6. + 80. * k * j as f32, y, k, live)
        }
    }

    fn focus_panel(&mut self, g: &Grid<'_>, edges: [u16; 2]) {
        let slot = g.actor();
        let name = (154..222)
            .rev()
            .find(|&x| (105..119).any(|y| g.bright(x, y)))
            .map_or(154., |x| (x + 4).min(222) as f32);
        let end = (148..316)
            .rev()
            .find(|&u| (190..216).any(|v| g.bright(u, v)))
            .map_or(148., |u| (u + 5).min(315) as f32);
        // The LCD has no text pixels where the window draws HD type.
        let name = name.max((f32::from(edges[0]) + 4.).min(222.));
        let end = end.max((f32::from(edges[1]) + 5.).min(315.));
        let width = if slot.is_some() { 90.7 } else { 138. };
        let left = 145. - width;
        let y = 57.7;
        let k = width / (name - 51. + 46.);
        let desc = (width / (end - 5.)).min(0.604);
        let margin = (0..134).find(|&x| {
            (138..179).any(|y| {
                [x, 319 - x].into_iter().any(|i| {
                    let [r, b, _] = g.rgb(i, y);
                    r > 85 || b > 119
                })
            })
        });
        let mut h = 36.;
        let first = self.parts.len();
        if let Some(n) = slot {
            self.narrow_card(n, 6.7, y, 0.57, false);
        }
        self.badge([51., 102., name - 51., 20.], left, y, k);
        self.badge([222., 102., 46., 20.], left + (name - 51.) * k, y, k);
        self.badge(
            [5., 188., end - 5., 30.],
            left,
            y + 20. * k + (36. - 20. * k - 30. * desc).max(0.) * 0.5,
            desc,
        );
        if let Some(i) = margin {
            let m = i.saturating_sub(5) as f32;
            let w = 320. - 2. * m;
            let scale = (138. / w).min(0.55);
            self.add(
                true,
                [m, 132., w, 55.],
                76. - w * scale * 0.5,
                y + 37.,
                scale,
            );
            h = 37. + 55. * scale;
        }
        self.surround(first, [3.3, y - 3., 144.7, h + 6.], Tone::Dark);
    }

    fn battle_list(&mut self, g: &Grid<'_>) {
        let recipient = g.choosing_ally();
        if g.actor().is_some() && !recipient {
            self.row_list = g.row_list(&[ListColumn::Battle]);
        }
        let raised = (14..300)
            .filter(|&x| {
                let [_, green, b] = g.rgb(x, 93);
                green > 165 && b > 160
            })
            .count()
            > 254;
        let n = (0..5)
            .rev()
            .find(|i| {
                let y = 103 + 18 * i;
                self.row_list.is_some_and(|l| usize::from(l.focus) == *i)
                    || g.count(18..300, y..y + 6) > 30
                    || g.count(30..290, y + 5..y + 10) > 30
            })
            .map_or(0, |i| i + 1);
        if n == 0 {
            return;
        }
        let end = if n == 5 {
            188.
        } else {
            98. + n.max(2) as f32 * 18.
        };
        let k = Self::PANEL_W / 320.;
        let left = Self::PANEL_X;
        let top = Self::BASE - (30. + end - 93.) * k;
        self.surround(
            self.parts.len(),
            [
                left - 3.3,
                top - 3.,
                Self::PANEL_W + 7.5,
                Self::BASE - top + 6.3,
            ],
            Tone::Caption,
        );
        if raised {
            // The first three pixels extend into the actor row. Keep the
            // highlight and its angled tip, never the old thumbnail corners.
            for dy in 0..3 {
                let u = 12. - dy as f32;
                self.add(
                    true,
                    [u, 93. + dy as f32, 304. - u, 1.],
                    left + u * k,
                    top + dy as f32 * k,
                    k,
                );
                self.parts.last_mut().unwrap().active = !recipient;
            }
        }
        self.add(true, [0., 96., 320., end - 96.], left, top + 3. * k, k);
        self.parts.last_mut().unwrap().active = !recipient;
        self.battle_help(g, left, Self::BASE - 30. * k, 30. * k);
    }
    pub(super) fn battle(&mut self, g: &Grid<'_>, dialogue: bool, edges: [u16; 2]) {
        self.add(false, TOP, 0., 0., 1.);
        if g.playback() {
            self.page = "action";
            let mut members = 0;
            for i in 0..4 {
                if g.count(i * 80 + 5..i * 80 + 74, 14..43) >= 3 {
                    members |= 1 << i;
                }
            }
            self.vitals(members);
        } else if self.menu_message(g, dialogue) {
            // A tutorial can leave a full command grid behind a notice.
            return;
        } else if g.tag(120) {
            self.page = "target";
            self.focus_panel(g, edges);
        } else if g.count(2..318, 98..187) == 0 {
            // There is no live target between command screens. Keep only
            // actual cards, and never resurrect the last help message.
            if !dialogue && g.actor().is_some() {
                self.party_cards(g, false);
            }
        } else {
            self.page = "battle";
            self.party_cards(g, true);
            if !self.battle_commands(g) {
                self.battle_list(g)
            }
        }
    }
    pub(super) fn results(&mut self, g: &Grid<'_>, hud: Hud) {
        self.page = "analysis";
        // The lower analysis strip can outlive the upper results by a
        // few swaps. Never shrink the returning battle scene to retain it.
        if hud.dialogue || hud.style == Style::Immersive {
            self.add(false, TOP, 0., 0., 1.);
            if !hud.dialogue && g.tag(167) {
                if let Some(layout) = hud.rewards.layout() {
                    // The stock XP row can still be updating on the last
                    // swap. An enemy strip alone outlives the RESULT panel.
                    if !hud.rewards.showing && layout.reserves == 0 {
                        return;
                    }
                    let e = layout.enemy;
                    if layout.enemies != 0 {
                        self.badge(
                            [10., 168., 100. * layout.enemies as f32, 50.],
                            e.x,
                            e.y,
                            e.scale,
                        );
                    }
                    let r = layout.reserve;
                    for i in 0..layout.reserves {
                        let x = (i % 6) as f32 * 50.;
                        let y = (i / 6) as f32 * 56.;
                        self.badge(
                            [10. + x, y, 50., 56.],
                            r.x + (i % layout.columns) as f32 * 50. * r.scale,
                            r.y + (i / layout.columns) as f32 * 56. * r.scale,
                            r.scale,
                        );
                    }
                }
            }
            return;
        }
        self.add(false, TOP, 32., 0., 0.84);
        // Preserve the loot rows at the bottom. The EX and KO strips are
        // independent; a fallen member can still be present after victory.
        let right = (12..317)
            .rev()
            .find(|&x| g.count(x..x + 1, 178..216) > 0)
            .unwrap_or(15);
        let width = if right < 115 {
            111.
        } else if right < 217 {
            211.
        } else {
            320.
        };
        let ko = g.count(7..313, 0..58) > 4;
        let left = if ko { 48. } else { 0. };
        let k = 0.72;
        let x = 200. - (width * k + left) / 2.;
        self.add(true, [0., 168., width, 50.], x + left, 203., k);
        if ko {
            self.add(true, [0., 0., 70., 58.], x, 202., 0.65);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn party_flash_cannot_open_name_entry_or_add_an_empty_member() {
        let mut pixels = vec![255; 320 * 240 * 4];
        for x in 12..26 {
            pixels[(167 * 320 + x) * 4..][..3].copy_from_slice(&[255, 0, 255]);
        }
        let screen = (Arc::new(pixels), 320, 240);
        assert!(Grid(&screen).entry() && Grid(&screen).tag(167));
        let mut hud = Hud::default();
        hud.search = true;
        hud.action_members = 0b1011;
        let plan = Layout::new(&screen, false, false, hud, false);
        assert_eq!(plan.page, "action");
        assert_eq!(plan.parts[0].dest, TOP);
        let bars = &plan.parts[1..];
        assert_eq!(bars.len(), 3);
        for (bar, x) in bars.iter().zip([2., 81., 239.]) {
            assert_eq!(bar.source[0], x);
            assert!(!bar.active);
            assert_eq!(bar.dest[1] + bar.dest[3], 240.);
        }
        assert_eq!(bars[2].dest[0] - bars[1].dest[0], 72.);
        assert!(plan.touch(201., 230.).is_none());
    }

    #[test]
    fn enemy_strip_cannot_keep_a_dismissed_result_alive() {
        let mut pixels = vec![0; 320 * 240 * 4];
        for x in 12..20 {
            pixels[(167 * 320 + x) * 4..][..3].copy_from_slice(&[255, 0, 255]);
        }
        let screen = (Arc::new(pixels), 320, 240);
        for (stock, showing, badges) in [(false, true, 1), (false, false, 0), (true, false, 2)] {
            let mut hud = Hud::default();
            let mut quad = [Default::default(); 4];
            hud.rewards
                .upper(0x1000080, [-8., -8., 408., 171.], &mut quad);
            quad[0][1][0] = 1.;
            hud.rewards
                .upper(0x1000080, [18., 37., 97., 149.], &mut quad);
            hud.rewards.lower([12., 177., 108., 217.]);
            if stock {
                hud.rewards.lower([12., 2., 58., 54.]);
            }
            hud.rewards = hud.rewards.next();
            hud.rewards.showing = showing;
            let mut plan = Layout::new(&screen, false, false, hud, false);
            plan.parts.clear();
            plan.results(&Grid(&screen), hud);
            assert_eq!(plan.parts.iter().filter(|p| p.lower).count(), badges);
            assert_eq!(plan.parts[0].dest, TOP);
        }
    }

    #[test]
    fn commander_has_its_own_row_even_without_white_lettering() {
        let mut pixels = vec![0; 320 * 240 * 4];
        for (x, y) in [(6, 104), (84, 104), (162, 104), (240, 104), (6, 146)] {
            let color = if y == 146 {
                [75, 255, 255]
            } else {
                [33, 158, 255]
            };
            for v in y..y + 40 {
                for u in x..x + 74 {
                    pixels[(v * 320 + u) * 4..][..3].copy_from_slice(&color);
                }
            }
        }
        let screen = (Arc::new(pixels), 320, 240);
        let mut plan = Layout::new(&screen, false, false, Hud::default(), false);
        plan.parts.clear();
        assert!(plan.battle_commands(&Grid(&screen)));
        let grid = plan.commands.unwrap();
        assert_eq!(grid.focus, 4);
        let pick = |x, y| plan.touch(x, y).and_then(|(u, v)| grid.at(u, v));
        // The frame is inert. The fifth tile shares only a visual
        // edge with the first and never owns a click on the description.
        assert_eq!(pick(218., 177.), None);
        assert_eq!(pick(218., 199.), Some(0));
        assert_eq!(pick(218., 206.), Some(4));
        assert_eq!(pick(218., 231.), Some(4));
        assert_eq!(pick(218., 233.), None);
        assert_eq!(pick(270., 198.), Some(1));
        assert_eq!(pick(270., 230.), None);
        assert_eq!(pick(374., 198.), Some(3));
    }
}
