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
    fn animate(&mut self, g: &Grid<'_>) {
        // Redux places each moving sprite on a separate, vertically lit
        // blue column. The lighting varies by member and by scanline. Use
        // that column's margins to remove its grid, keeping the flash, HP
        // changes and damage numbers in the same space as the actor.
        let mut layer = g.0.clone();
        let k = layer.2 as usize / 240;
        let data = Arc::make_mut(&mut layer.0);
        let occupied = |i: usize| g.count(i * 80 + 5..i * 80 + 74, 14..43) >= 3;
        let count = (0..4).filter(|&i| occupied(i)).count();
        for (j, i) in (0..4).filter(|&i| occupied(i)).enumerate() {
            let left = if j < count.div_ceil(2) {
                2. + j as f32 * 47.
            } else {
                398. - (count - j) as f32 * 47.
            };
            let x = i * 80;
            for y in 52 * k..215 * k {
                let line = &mut data[(y * 320 + x) * 4 * k..][..320 * k];
                let sample =
                    |u: usize| -> [u8; 3] { line[(u * k + k / 2) * 4..][..3].try_into().unwrap() };
                let a = sample(6);
                let b = sample(73);
                for p in line[4 * 4 * k..76 * 4 * k].as_chunks_mut::<4>().0 {
                    let delta = |i: usize| p[i].abs_diff(a[i]).min(p[i].abs_diff(b[i]));
                    let d = (i16::from(delta(0)) * 4)
                        .max(i16::from(delta(1)))
                        .max(i16::from(delta(2)) * 3 / 4);
                    p[3] = ((d - 50) * 14).clamp(0, 255) as u8;
                }
            }
            self.badge([x as f32 + 4., 52., 72., 163.], left + 1.4, 126., 0.6);
            self.badge([x as f32, 14., 80., 24.], left, 224., 0.575);
        }
        self.painted = Some(layer);
    }
    pub(super) fn battle_reserves(&mut self, g: &Grid<'_>, style: Style) {
        self.page = "battle";
        self.console_back();
        let keys = g.strip_keys();
        self.key_strip = Some(keys);
        let party = (0..4).filter(|&i| g.occupied(i));
        let count = party.clone().count();
        if style == Style::Immersive {
            // The stock grid fits below skill six and to the right of Luck,
            // Analyze and Source (or the commander's equipment ratings).
            self.add(false, TOP, 0., 2., 0.875);
            let mut y = (4 - count) as f32 * 30.;
            for i in party {
                self.add(true, [80. * i as f32, 0., 80., 96.], 350., y, 0.625);
                y += 60.;
            }
            self.add(true, [0., 96., 320., 92.], 150., 139.75, 0.625);
            self.badge([0., 188., 320., 30.], 150., 197.25, 0.625);
        } else {
            // Navigation and Visor retain the tall skill list. Move the
            // entire grid below it and put the party in two columns.
            self.add(false, TOP, 0., 0., 2. / 3.);
            for (slot, i) in party.enumerate() {
                let mut x = 800. / 3. + (slot % 2) as f32 * 200. / 3.;
                if count % 2 == 1 && slot + 1 == count {
                    x = 300.;
                }
                self.add(
                    true,
                    [80. * i as f32, 0., 80., 96.],
                    x,
                    (slot / 2) as f32 * 80.,
                    5. / 6.,
                );
            }
            self.add(true, [0., 96., 320., 92.], 0., 160., 80. / 122.);
            self.badge(
                [0., 188., 320., 30.],
                0.,
                240. - 30. * 80. / 122.,
                80. / 122.,
            );
        }
        for (i, &enabled) in keys.iter().enumerate() {
            if enabled {
                let u = i as f32 * 53.;
                let w = if i == 5 { 55. } else { 53. };
                let (x, y) = if style == Style::Immersive {
                    (u * 350. / 320., 216.)
                } else {
                    (217. + (i % 3) as f32 * 60., 172. + (i / 3) as f32 * 31.)
                };
                self.add(true, [u, 218., w, 22.], x, y, 24. / 22.);
            }
        }
    }

    pub(super) fn battle(&mut self, g: &Grid<'_>, dialogue: bool) {
        self.add(false, TOP, 0., 0., 1.);
        if g.playback() {
            self.page = "action";
            self.animate(g);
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
            let last = if g.count(0..320, 155..186) > 10 {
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
            // The old NEXT position now lies on read-only help.
            self.badge([0., 188., 320., 30.], 192., 220.5, 0.65);
        }
    }
    pub(super) fn results(&mut self, g: &Grid<'_>, dialogue: bool) {
        self.page = "analysis";
        if dialogue {
            self.add(false, TOP, 0., 0., 1.);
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
