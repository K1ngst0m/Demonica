//! Redux draws its selection cursor, badges, glyphs and glints on a single
//! light sheet. Keep their pixels (including the moving focus) at guest scale.
//! The only replacement is the paper behind the inactive ink.
use super::*;

struct Menu {
    center: i32,
    first: i32,
    last: i32,
    width: i32,
}
impl Grid<'_> {
    pub(super) fn panel(&self) -> bool {
        let paper = [44, 55, 70, 88, 110, 125, 140]
            .into_iter()
            .map(|y| {
                [40, 108, 178, 272, 307]
                    .into_iter()
                    .filter(|&x| {
                        let [r, g, b] = self.rgb(x, y);
                        r.min(g).min(b) > 190 && r.max(g).max(b) - r.min(g).min(b) < 34
                    })
                    .count()
            })
            .sum::<usize>();
        paper >= 17
    }
    pub(super) fn paper_edge(&self) -> bool {
        // During a page change the sheet first expands behind the cursor,
        // or fades to the live menu. Never show that strip as a new list.
        [52, 66, 80, 92, 104, 120, 134].into_iter().any(|y| {
            [1, 65, 147, 228, 317].into_iter().all(|x| {
                let [r, g, b] = self.rgb(x, y);
                r >= 94 && r.abs_diff(g) < 40 && b.abs_diff(r) < 75
            })
        }) && self.rgb(5, 10) != [45, 95, 159]
    }
    fn menu(&self) -> Option<Menu> {
        // Probe the gap between cursor and type. Even and odd menus are
        // centred on the same baseline, half a row apart.
        let center = (53..=133).step_by(10).min_by_key(|&y| {
            (y - 8..y + 8)
                .map(|j| self.rgb(48, j)[0] as usize)
                .sum::<usize>()
        })?;
        if self.rgb(48, center)[0] > 24 {
            return None;
        }
        let mut first = center;
        let mut last = center;
        let mut end = 98;
        for y in (50 + (center - 50) % 20..=136).step_by(20) {
            let right = (49..317).rev().find(|&x| {
                (y - 8..y + 8).any(|j| {
                    let [r, g, b] = self.rgb(x, j);
                    if center == y {
                        r > 96 && g > 85
                    } else {
                        r < 157 && g < 189 && b < 210
                    }
                })
            });
            if let Some(x) = right {
                first = first.min(y);
                last = last.max(y);
                end = end.max(x);
            }
        }

        Some(Menu {
            center: center as i32,
            first: first as i32,
            last: last as i32,
            width: (((end + 40) / 16) * 16).clamp(144, 320) as i32,
        })
    }
}
impl Layout {
    pub(super) fn choices(&mut self, g: &Grid<'_>, hud: Hud) {
        let Some(m) = g.menu() else { return };
        self.choices = Some(ChoiceRows {
            first: m.first,
            focus: m.center,
            last: m.last,
        });
        let (original, _, height) = g.0;
        let k = (*height / 240) as i32;
        let mut layer = g.0.clone();
        let pixels = Arc::make_mut(&mut layer.0);
        let w = m.width;
        let low = m.first - 19;
        let high = m.last + 19;
        for y in low * k..high * k {
            let j = y / k;
            let off = (y * 320 * k) as usize;
            for x in 0..w * k {
                let i = x / k;
                let d = (j - m.center).abs();
                let idx = 4 * (off + x as usize);
                let [r, green, blue, _] = pixels[idx..idx + 4] else {
                    unreachable!()
                };
                let mut rgba = [r, green, blue, 255];
                let band = (m.center - 10..m.center + 11).contains(&j);
                let radius =
                    (x as f32 / k as f32 - 22.).hypot(y as f32 / k as f32 - m.center as f32);
                let badge = i < 49 && r > 100 && (r as i16 - blue as i16) > 58;
                if band {
                    if i >= w - 23 && r < 90 {
                        let p = idx + 4 * ((320 - w) * k) as usize;
                        rgba.copy_from_slice(&original[p..p + 4]);
                    }
                } else if (radius < 18.6 && r < 157) || badge {
                    // Keep the entire SELECT ring and NEW flags.
                } else if (m.first - 10..m.last + 10).contains(&j)
                    && i >= 14
                    && i < w - ((j - m.first + 10) % 20 - 10).abs() / 2
                {
                    let ink = if i >= 49 {
                        (202i32 - r as i32).clamp(0, 175)
                    } else {
                        0
                    };
                    let edge = if i == 14 || (j - m.first + 10) % 20 == 0 {
                        22
                    } else {
                        0
                    };
                    let base = [3, 18 + edge, 38 + edge * 2];
                    for z in 0..3 {
                        rgba[z] = (base[z] + ([223, 242, 253][z] - base[z]) * ink / 175) as u8;
                    }
                    rgba[3] = (185 + ink * 70 / 175) as u8;
                } else {
                    rgba = [0; 4];
                }
                if d > 18 && (j < m.first - 10 || j >= m.last + 10) {
                    rgba = [0; 4]
                }
                pixels[idx..idx + 4].copy_from_slice(&rgba);
            }
        }
        let dim_header = g.rgb(5, 10) == [23, 48, 80] && self.page != "field-choice";
        let slot =
            dim_header && g.rgb(5, 14)[2] == 128 && g.rgb(5, 14)[1] >= 90 && g.rgb(5, 15)[0] < 92;
        let has_trade = g.count(186..320, 0..18) > 4 && g.count(0..70, 0..15) < 5;
        // Test for the gold HP lettering. Ordinary command cards have the
        // same blue frame here but contain the top of a portrait instead.
        let meter = |x: usize| {
            (23..35).any(|j| {
                (x + 3..x + 21)
                    .filter(|&i| {
                        let [r, g, b] = g.rgb(i, j);
                        r > 79 && g > 65 && b < 48
                    })
                    .count()
                    >= 4
            })
        };
        let grant = !has_trade
            && !dim_header
            && m.last == m.first + 20
            && g.rgb(5, 10) == [0; 3]
            && meter(0);
        let meters = if grant && meter(80) {
            160
        } else if grant {
            80
        } else {
            0
        };
        let header = slot && g.rgb(5, 15)[1] > 77;
        if header || grant {
            let (lines, width) = if header { (14, 302) } else { (23, meters) };
            for row in 14 * k..(14 + lines) * k {
                let start = (row * 320 * k * 4) as usize;
                for v in pixels[start..start + (width * k * 4) as usize]
                    .as_chunks_mut::<4>()
                    .0
                {
                    for c in &mut v[..3] {
                        *c = c.saturating_mul(2);
                    }
                }
            }
        }
        self.painted = Some(layer);
        let difficulty = !hud.search
            && (190..218).any(|y| {
                (110..285)
                    .step_by(2)
                    .filter(|&x| {
                        let [r, g, b] = g.rgb(x, y);
                        r > 165 && (73..200).contains(&g) && b < 100
                    })
                    .count()
                    > 4
            });
        let keyboard = dim_header && g.count(24..295, 185..202) > 150;
        let dense = slot
            || hud.stats
            || (dim_header && !keyboard && g.rgb(5, 14)[0] > 42 && g.rgb(5, 14)[2] < 80);
        let help = g.count(10..285, 188..217) > 15
            && g.count(10..285, 188..217) < 580
            && g.rgb(8, 205)[0] < 40
            && g.rgb(8, 205)[2] < 115;
        let scale = (214. / w as f32).min(1.);
        let (x, cy, k) = if difficulty {
            self.page = "difficulty";
            // Free the bottom of the explanation for the actual options.
            self.parts.clear();
            self.console_back();
            self.add(false, [0., 0., 400., 186.], 0., 0., 1.);
            (142., 211., (56. / (high - low) as f32).min(0.72))
        } else if keyboard {
            (10., 143., 0.86)
        } else if slot {
            self.page = "file-confirm";
            if header {
                self.add(true, [3., 14., 298., 14.], 51., 49., 1.);
                self.parts.last_mut().unwrap().active = false;
            }
            (112., 107., scale)
        } else if hud.skill_panel {
            (257., 183., (135. / w as f32).min(0.78))
        } else if dense {
            // The plate and the question stay on the same canvas. Place
            // the response on the portrait side, below the face.
            let k = (176. / w as f32).min(0.94).min(88. / (high - low) as f32);
            (390. - w as f32 * k, 119., k)
        } else if self.page == "field-choice" {
            (6., 98., scale)
        } else if hud.dialogue && !hud.search && high - low <= 80 {
            // Keep the crew visible above the options on the bridge
            // and in the laboratory. The speaker rail starts at y=158.
            (6., 122., scale.min(66. / (high - low) as f32))
        } else {
            (
                6.,
                if g.rgb(5, 10) == [0; 3] && high - low >= 98 {
                    73.
                } else {
                    80.
                },
                scale,
            )
        };
        let height = (high - low) as f32;
        self.add(
            true,
            [0., low as f32, w as f32, height],
            x,
            cy - height * k / 2.,
            k,
        );
        if !difficulty && !keyboard && !dense && self.page != "field-choice" {
            if grant {
                self.add(true, [0., 14., meters as f32, 23.], 6., 113., 0.8);
                self.parts.last_mut().unwrap().active = false;
            }
            if has_trade {
                if g.rgb(161, 3)[0] > 90 || g.rgb(161, 3)[1] > 110 {
                    self.add(true, [151., 0., 169., 18.], 225., 35., 1.);
                } else {
                    self.add(true, [183., 0., 137., 32.], 257., 35., 1.);
                }
                self.parts.last_mut().unwrap().active = false;
            }
            if help && !grant && (!hud.search && !hud.dialogue || hud.search && withdrawal(g)) {
                // Keep the whole speech box (including the name and third
                // line) intact. The description follows the floating rows.
                let y = (cy + height * k * 0.5 + 1.).min(139.);
                if hud.search {
                    self.add(true, [0., 202., 158., 16.], 6., y, 0.9);
                } else {
                    self.add(true, [0., 188., 320., 30.], 6., y, 0.68);
                }
                self.parts.last_mut().unwrap().active = false;
            }
        }
    }
}

// Orange percentage on the second line of a withdrawal confirmation.
// The rest of the battle questions inherit text from the previous command.
fn withdrawal(g: &Grid<'_>) -> bool {
    (203..216).any(|y| {
        (45..220)
            .filter(|&x| {
                let [r, g, b] = g.rgb(x, y);
                r > 126 && g > 55 && g < 188 && b < 75
            })
            .count()
            >= 3
    })
}
