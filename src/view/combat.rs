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

    pub fn impacts(&mut self, glyphs: &[crate::field::hits::Glyph], ram: &[u8]) {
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
        let mut sheet = vec![0u8; 320 * 96 * 4];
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
            g.paint(ram, &mut sheet[((v * 320 + u) * 4) as usize..], 320);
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
        self.orders = Some((Arc::new(sheet), 320, 96));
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
        let (width, k) = if fourth {
            (312., 2. / 3.)
        } else {
            (234., 8. / 9.)
        };
        let bottom = if fourth { 212. } else { 220.5 };
        self.add(true, [4., 103., width, 42.], 192., bottom - 42. * k, k);
        let x = if commander {
            self.add(true, [4., 145., 78., 42.], 192., bottom, k);
            244.
        } else {
            192.
        };
        // Use the rest of the row for the action's description. Defend
        // and Change need more room than the short Skill and Item hints.
        let width = 400. - x;
        let height = 240. - bottom;
        let end = (160..316)
            .rev()
            .find(|&u| (189..217).any(|v| g.bright(u, v)));
        let scale = (height / 30.).min(width / end.map_or(168., |u| (u + 5) as f32));
        self.fill([x, bottom, width, height]);
        self.badge(
            [0., 188., width / scale, 30.],
            x,
            bottom + (height - 30. * scale) * 0.5,
            scale,
        );
        true
    }
    pub(super) fn battle(&mut self, g: &Grid<'_>, dialogue: bool) {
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
            // The active actor stays with the selected move and cost. The
            // right side is reserved for queued orders; there is no EMPTY.
            if let Some(n) = g.actor() {
                self.add(true, [80. * n as f32, 0., 80., 96.], 3., 41., 0.57);
            }
            // Keep the centre free all the way up to the moon. A rider or
            // a flying enemy can occupy the full height of the arena.
            let name = (154..222)
                .rev()
                .find(|&x| (105..119).any(|y| g.bright(x, y)))
                .map_or(154., |x| (x + 4).min(222) as f32);
            let scale = (88. / (name - 51. + 46.)).min(0.60);
            self.badge([51., 102., name - 51., 20.], 49., 41., scale);
            self.badge(
                [222., 102., 46., 20.],
                49. + (name - 51.) * scale,
                41.,
                scale,
            );
            let end = (148..316)
                .rev()
                .find(|&u| (190..216).any(|v| g.bright(u, v)))
                .map_or(148., |u| (u + 5) as f32);
            let desc = 41. + 20. * scale;
            if end > 196. {
                self.badge([0., 188., end, 30.], 3., 96., (134. / end).min(0.59));
            } else {
                self.badge([0., 188., end, 30.], 49., desc, (88. / end).min(0.59));
            }
            let multi = (0..134).chain(186..319).any(|x| {
                (138..179).any(|y| {
                    let [r, g, _] = g.rgb(x, y);
                    r > 85 || g > 119
                })
            });
            if multi {
                // Select a symmetrical crop including the full outer glow.
                let margin = (0..133)
                    .find(|&x| {
                        (138..179).any(|y| {
                            [x, 319 - x].into_iter().any(|i| {
                                let [r, g, _] = g.rgb(i, y);
                                r > 85 || g > 119
                            })
                        })
                    })
                    .unwrap_or(0)
                    .saturating_sub(5) as f32;
                let width = 320. - margin * 2.;
                let k = (88. / width).min(0.55);
                let y = if end > 196. { desc } else { desc + 18. };
                self.add(true, [margin, 132., width, 55.], 49., y, k);
            }
        } else {
            // The roster can remain for several refreshes after a command
            // closes. Its help text is stale until the next table arrives.
            if g.count(2..318, 98..187) == 0 {
                // The command grid fades between steps while Redux still
                // draws the same portraits. Keep them visible and inert.
                if !dialogue && g.actor().is_some() {
                    for i in 0..4 {
                        if g.occupied(i) {
                            self.badge([80. * i as f32, 0., 80., 96.], 48. * i as f32, 182.4, 0.6);
                        }
                    }
                }
                return;
            }
            self.page = "battle";
            // A raised first skill can extend to row 92. The last four
            // portrait rows then contain live skill pixels, not a card edge.
            let raised = (14..300)
                .filter(|&x| {
                    let [_, g, b] = g.rgb(x, 93);
                    g > 165 && b > 160
                })
                .count()
                > 254;
            let h = if raised { 91. } else { 96. };
            let card = if raised { 82. } else { 96. };
            for i in 0..4 {
                if g.occupied(i) {
                    let x = 80. * i as f32;
                    self.add(true, [x, 0., 80., card], x * 0.6, 182.4, 0.6);
                }
            }
            if !raised && self.battle_commands(g) {
                return;
            }
            let recipient = g.choosing_ally();
            if g.actor().is_some() && !recipient {
                self.row_list = g.row_list(&[ListColumn::Battle]);
            }
            let last = if g.count(0..320, 155..186) > 10 || (6..90).any(|x| g.rgb(x, 163)[1] > 165)
            {
                188.
            } else {
                151.
            };
            self.add(
                true,
                [0., h, 320., last - h],
                192.,
                220.5 - (last - h) * 0.65,
                0.65,
            );
            if recipient {
                self.parts.last_mut().unwrap().active = false;
            }
            // The old NEXT position now lies on read-only help.
            self.badge([0., 188., 320., 30.], 192., 220.5, 0.65);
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
        assert_eq!(pick(218., 184.), None);
        assert_eq!(pick(218., 211.), Some(0));
        assert_eq!(pick(218., 212.), Some(4));
        assert_eq!(pick(218., 239.5), Some(4));
        assert_eq!(pick(270., 198.), Some(1));
        assert_eq!(pick(270., 230.), None);
        assert_eq!(pick(374., 198.), Some(3));
    }
}
