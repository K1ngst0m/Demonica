//! Two-tone LA8 masks. Keep the hit quads in the game renderer: they
//! animate independently in position, scale and alpha. In particular, the
//! HP suffix and a second hit cannot be baked into a single run of text.
use super::{Sheet, S};

// Signed distance to the nearest polygon, in guest texels. The black rim
// surrounds the union, so there are no seams between intersecting strokes.
fn distance(paths: &[&[(f32, f32)]], x: f32, y: f32) -> f32 {
    let mut best = f32::INFINITY;
    for &path in paths {
        let mut inside = false;
        let mut near = f32::INFINITY;
        let &(mut a, mut b) = path.last().unwrap();
        for &(c, d) in path {
            let (dx, dy) = (c - a, d - b);
            if (b > y) != (d > y) && x < a + dx * (y - b) / dy {
                inside = !inside
            }
            let t = (((x - a) * dx + (y - b) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
            near = near.min((x - a - t * dx).powi(2) + (y - b - t * dy).powi(2));
            (a, b) = (c, d);
        }
        best = best.min(if inside { -near.sqrt() } else { near.sqrt() });
    }
    best
}

impl Sheet {
    fn outline(&mut self, [x, y, w, h]: [usize; 4], paths: &[&[(f32, f32)]], slant: f32, rim: f32) {
        for j in 0..h * S {
            let v = (j as f32 + 0.5) / S as f32;
            for i in 0..w * S {
                let u = (i as f32 + 0.5) / S as f32 + slant * (v - h as f32 * 0.5);
                let d = distance(paths, u, v);
                let coverage = |r: f32| ((r - d) * S as f32 + 0.5).clamp(0., 1.) * 255.;
                let light = coverage(0.).round() as u8;
                self.pixels[(y * S + j) * self.pitch + x * S + i] =
                    [light, light, light, coverage(rim).round() as u8];
            }
        }
    }

    pub(super) fn weak(&mut self) {
        self.outline(
            [176, 19, 80, 18],
            &[
                &[
                    (13.6, 4.8),
                    (17.9, 4.),
                    (18.1, 9.6),
                    (22.7, 5.),
                    (24.1, 5.),
                    (25., 10.),
                    (29.9, 3.6),
                    (31., 4.1),
                    (24.9, 14.8),
                    (23.5, 15.),
                    (21.8, 8.9),
                    (16.7, 15.1),
                    (15.6, 15.),
                ],
                &[
                    (32.1, 4.4),
                    (41., 3.7),
                    (40.2, 6.2),
                    (35., 6.4),
                    (34.6, 8.1),
                    (39.7, 8.),
                    (39., 9.9),
                    (34.1, 10.2),
                    (33.6, 12.5),
                    (39.3, 12.),
                    (38.5, 14.6),
                    (29.7, 15.),
                ],
                &[
                    (39., 14.8),
                    (47., 4.),
                    (49.2, 3.4),
                    (52.7, 14.5),
                    (49., 15.),
                    (46.9, 6.9),
                    (40.7, 15.1),
                ],
                &[(42.8, 10.2), (49.6, 9.8), (49.9, 12.), (42., 12.1)],
                &[
                    (55.2, 4.4),
                    (59., 4.),
                    (57.9, 8.3),
                    (63., 4.),
                    (65.5, 4.2),
                    (59.6, 9.1),
                    (64.1, 15.1),
                    (62.7, 15.),
                    (57.4, 10.7),
                    (56.5, 14.3),
                    (52.9, 15.),
                ],
            ],
            0.,
            1.33,
        );
    }

    pub(super) fn damage(&mut self) {
        // Narrow, forward-leaning display numerals with fine horizontals.
        let top = &[(3., 1.9), (11., 1.9), (11., 3.05), (3., 3.05)][..];
        let mid = &[(3., 8.1), (11., 8.1), (11., 9.25), (3., 9.25)][..];
        let foot = &[(3., 14.1), (11., 14.1), (11., 15.25), (3., 15.25)][..];
        let ul = &[(3., 1.9), (5.1, 1.9), (5.1, 9.25), (3., 9.25)][..];
        let ur = &[(8.9, 1.9), (11., 1.9), (11., 9.25), (8.9, 9.25)][..];
        let ll = &[(3., 8.1), (5.1, 8.1), (5.1, 15.25), (3., 15.25)][..];
        let lr = &[(8.9, 8.1), (11., 8.1), (11., 15.25), (8.9, 15.25)][..];
        for (n, strokes) in [
            (0, "tulrsb"),
            (5, "tumsb"),
            (6, "tumlsb"),
            (8, "tumlrsb"),
            (9, "tumrsb"),
        ] {
            let path = strokes
                .bytes()
                .map(|s| match s {
                    b't' => top,
                    b'u' => ul,
                    b'l' => ll,
                    b'r' => ur,
                    b's' => lr,
                    b'm' => mid,
                    _ => foot,
                })
                .collect::<Vec<_>>();
            self.outline([1 + n % 5 * 16, 1 + n / 5 * 22, 14, 18], &path, 0.1, 1.35);
        }
        self.outline(
            [17, 1, 14, 18],
            &[&[
                (4., 1.9),
                (8.7, 1.9),
                (8.7, 15.4),
                (6.4, 15.4),
                (6.4, 3.),
                (4., 3.),
            ]],
            0.1,
            1.35,
        );
        self.outline(
            [33, 1, 14, 18],
            &[
                top,
                foot,
                &[(3., 2.), (5., 2.), (5., 7.), (3., 7.)],
                &[
                    (8.9, 2.),
                    (11., 2.),
                    (11., 7.),
                    (5.4, 14.3),
                    (3., 14.3),
                    (8.9, 6.6),
                ],
            ],
            0.1,
            1.35,
        );
        self.outline(
            [49, 1, 14, 18],
            &[
                top,
                ur,
                lr,
                foot,
                &[(4.1, 8.1), (10., 8.1), (10., 9.25), (4.1, 9.25)],
            ],
            0.1,
            1.35,
        );
        self.outline(
            [65, 1, 14, 18],
            &[
                &[(6.6, 1.9), (9., 1.9), (4.3, 12.), (2., 12.)],
                &[(2., 11.8), (12., 11.8), (12., 13.2), (2., 13.2)],
                &[(8., 1.9), (10.15, 1.9), (10.15, 15.5), (8., 15.5)],
            ],
            0.1,
            1.3,
        );
        self.outline(
            [33, 23, 14, 18],
            &[top, &[(8.6, 2.8), (11., 2.8), (5.9, 15.5), (3.4, 15.5)]],
            0.1,
            1.35,
        );
        for (i, sign) in [true, false].into_iter().enumerate() {
            let mut paths = vec![&[(3., 9.), (11., 9.), (11., 10.3), (3., 10.3)][..]];
            if sign {
                paths.push(&[(6.25, 5.), (7.75, 5.), (7.75, 14.), (6.25, 14.)]);
            }
            self.outline([81 + 16 * i, 1, 14, 18], &paths, 0.04, 1.35);
        }
        for (i, left) in [
            &[
                (1.8, 2.),
                (3.6, 2.),
                (3.6, 5.),
                (6.2, 5.),
                (6.2, 2.),
                (8., 2.),
                (8., 9.),
                (6.2, 9.),
                (6.2, 6.1),
                (3.6, 6.1),
                (3.6, 9.),
                (1.8, 9.),
            ][..],
            &[
                (1.7, 2.),
                (3.6, 2.),
                (5., 5.),
                (6.5, 2.),
                (8.3, 2.),
                (8.3, 9.),
                (6.6, 9.),
                (6.6, 4.7),
                (5.5, 7.),
                (4.6, 7.),
                (3.4, 4.7),
                (3.4, 9.),
                (1.7, 9.),
            ],
        ]
        .into_iter()
        .enumerate()
        {
            self.outline(
                [81 + 20 * i, 29, 18, 12],
                &[
                    left,
                    &[(9.4, 2.), (11.2, 2.), (11.2, 9.), (9.4, 9.)],
                    &[
                        (10.6, 2.),
                        (15.5, 2.),
                        (15.5, 6.2),
                        (10.6, 6.2),
                        (10.6, 5.1),
                        (13.8, 5.1),
                        (13.8, 3.1),
                        (10.6, 3.1),
                    ],
                ],
                0.11,
                1.18,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn masks_leave_the_atlas_gutters_and_status_art_untouched() {
        let sentinel = [91, 92, 93, 94];
        let mut sheet = Sheet {
            key: 0,
            pixels: vec![sentinel; 256 * 128 * S * S],
            pitch: 256 * S,
        };
        sheet.weak();
        for (i, &p) in sheet.pixels.iter().enumerate() {
            let (u, v) = (i % sheet.pitch / S, i / sheet.pitch / S);
            if !(176..256).contains(&u) || !(19..37).contains(&v) {
                assert_eq!(p, sentinel);
            }
        }
        sheet.pixels.fill(sentinel);
        sheet.damage();
        for (i, &p) in sheet.pixels.iter().enumerate() {
            let (u, v) = (i % sheet.pitch / S, i / sheet.pitch / S);
            if u < 80 && v < 44 && (u % 16 == 0 || v % 22 == 0) {
                assert_eq!(p, sentinel);
            }
        }
        for n in 0..10 {
            let start = (1 + n / 5 * 22) * S * sheet.pitch + (1 + n % 5 * 16) * S;
            let ink = sheet.pixels[start..]
                .chunks(sheet.pitch)
                .take(18 * S)
                .flat_map(|line| &line[..14 * S]);
            assert!(ink.clone().any(|p| *p == [255; 4]));
            assert!(ink.clone().any(|p| *p == [0, 0, 0, 255]));
            assert!(ink.clone().any(|p| p[3] == 0));
        }
    }
}
