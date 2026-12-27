//! The three visor captions use a wide, single-stroke face. Bearings
//! below are in the original 84 x 12 cells. Keep the frame, coloured glow,
//! shutters and reticle on their own animated quads.
use super::{target::Pen, Sheet};

fn scan_cap(p: &mut Pen, ch: u8, x: f32, w: f32) {
    let at = |u: f32, v: f32| (x + u * w / 8., 2.5 + v);
    let a = at(0., 0.);
    let b = at(8., 0.);
    let c = at(8., 7.);
    let d = at(0., 7.);
    match ch {
        b'C' | b'G' | b'O' | b'D' => {
            if ch == b'D' {
                p.path(&[at(5.65, 0.), a, d, at(5.65, 7.)]);
            } else {
                p.path(&[at(5.65, 0.), at(2.35, 0.)]);
                p.curve(at(2.35, 0.), &[(a, at(0., 2.35))]);
                p.path(&[at(0., 2.35), at(0., 4.65)]);
                p.curve(at(0., 4.65), &[(d, at(2.35, 7.))]);
                p.path(&[at(2.35, 7.), at(5.65, 7.)]);
            }
            p.curve(at(5.65, 0.), &[(b, at(8., 2.35))]);
            p.curve(at(5.65, 7.), &[(c, at(8., 4.65))]);
            if ch == b'G' {
                p.path(&[at(8., 4.65), at(8., 4.), at(4.6, 4.)]);
            } else if ch != b'C' {
                p.path(&[at(8., 2.35), at(8., 4.65)]);
            }
        }
        b'E' | b'L' => {
            p.flat(at(0., -0.5), at(0., 7.5));
            p.flat(d, at(8.45, 7.));
            if ch == b'E' {
                p.flat(a, at(8.35, 0.));
                p.flat(at(0., 3.28), at(7.65, 3.28));
            }
        }
        b'P' | b'R' => {
            p.path(&[d, a, at(6., 0.)]);
            p.curve(
                at(6., 0.),
                &[(b, at(8., 1.9)), (at(8., 3.82), at(6., 3.82))],
            );
            p.path(&[at(6., 3.82), at(0., 3.82)]);
            if ch == b'R' {
                p.curve(at(5.65, 3.82), &[(at(7.95, 3.82), at(7.95, 5.8))]);
                p.path(&[at(7.95, 5.8), c]);
            }
        }
        b'S' => p.curve(
            at(7.9, 1.95),
            &[
                (b, at(5.9, 0.)),
                (at(4., -0.15), at(2.1, 0.)),
                (a, at(0., 1.7)),
                (at(0., 3.4), at(2.1, 3.4)),
                (at(4., 3.47), at(5.95, 3.55)),
                (at(8., 3.55), at(8., 5.25)),
                (c, at(5.8, 7.)),
                (at(4., 7.12), at(2.1, 7.)),
                (d, at(0., 5.15)),
            ],
        ),
        b'V' => p.path(&[a, at(4., 7.), b]),
        b'Y' => {
            p.path(&[a, at(4., 4.25), b]);
            p.flat(at(4., 4.25), at(4., 7.5));
        }
        b'I' => p.flat(at(0., -0.5), at(0., 7.5)),
        b'M' => p.path(&[d, a, at(4., 7.), b, c]),
        b'N' => p.path(&[d, a, c, b]),
        b'A' => {
            p.path(&[d, at(4., 0.), c]);
            p.flat(at(1.25, 4.95), at(6.75, 4.95));
        }
        b'T' => {
            p.flat(at(-0.45, 0.), at(8.45, 0.));
            p.flat(at(4., 0.), at(4., 7.5));
        }
        _ => unreachable!(),
    }
}

impl Sheet {
    pub(super) fn visor(&mut self) {
        let mut row = |y, text: &str, bounds: &[(f32, f32)]| {
            let mut pen = Pen::new(1.095);
            assert_eq!(text.len(), bounds.len());
            for (ch, &(x, w)) in text.bytes().zip(bounds) {
                scan_cap(&mut pen, ch, x, w);
            }
            self.stamp([44, y, 84, 12], |p| (-1., pen.distance(p)));
        };
        row(
            92,
            "DISCOVERY",
            &[
                (4.5, 8.),
                (14.5, 0.),
                (17.5, 7.),
                (26.5, 8.),
                (36.5, 8.),
                (46.5, 8.),
                (57.5, 7.),
                (66.5, 7.1),
                (75.5, 6.9),
            ],
        );
        row(
            104,
            "SCANNING",
            &[
                (7.5, 7.),
                (16.5, 8.),
                (26., 8.),
                (36.5, 7.),
                (46.5, 7.),
                (56.5, 0.),
                (59.5, 7.),
                (68.5, 8.),
            ],
        );
        row(
            116,
            "COMPLETE",
            &[
                (3.5, 8.),
                (13.5, 8.),
                (24.5, 9.),
                (36.5, 7.),
                (46.5, 7.),
                (55.5, 7.),
                (64.5, 8.),
                (74.5, 7.),
            ],
        );
    }

    // UNREG uses a narrow U and the curved leg of the R on both screens.
    // The lower mask has a light outer stroke instead of the solid badge.
    pub(super) fn unregistered(&mut self, badge: bool) {
        let mut p = Pen::new(if badge { 0.79 } else { 0.93 });
        let (u, n, r, e, g) = if badge {
            (16.32, 21.64, 27.68, 33.7, 38.64)
        } else {
            (3.61, 9.57, 16.55, 22.55, 27.9)
        };
        let right = if badge { 19.84 } else { 7.59 };
        let middle = (u + right) * 0.5;
        p.path(&[(u, 3.87), (u, 8.64)]);
        p.curve(
            (u, 8.64),
            &[
                ((u, 10.45), (middle, 10.45)),
                ((right, 10.45), (right, 8.64)),
            ],
        );
        p.path(&[(right, 8.64), (right, 3.87)]);
        let end = if badge { 25.9 } else { 14.22 };
        p.path(&[(n, 10.45), (n, 3.85), (end, 10.45), (end, 3.85)]);
        p.path(&[(r, 10.45), (r, 3.81), (r + 2.12, 3.81)]);
        p.curve(
            (r + 2.12, 3.81),
            &[
                ((r + 3.94, 3.81), (r + 3.94, 5.43)),
                ((r + 3.94, 7.04), (r + 2.12, 7.04)),
            ],
        );
        p.path(&[(r + 2.12, 7.04), (r, 7.04)]);
        p.curve(
            (r + 2.12, 7.04),
            &[
                ((r + 3.61, 7.04), (r + 3.78, 8.67)),
                ((r + 3.88, 10.), (r + 4., 10.45)),
            ],
        );
        let w = if badge { 3.47 } else { 4.08 };
        p.path(&[(e + w, 3.83), (e, 3.83), (e, 10.43), (e + w, 10.43)]);
        p.path(&[(e, 7.03), (e + w - 0.15, 7.03)]);
        let end = if badge { 43.38 } else { 33.55 };
        let middle = (g + end) * 0.5;
        p.curve(
            (end - 0.3, 4.14),
            &[
                ((end - 0.86, 3.68), (middle, 3.68)),
                ((g, 3.68), (g, 7.2)),
                ((g, 10.54), (middle, 10.54)),
                ((end - 0.7, 10.54), (end, 10.09)),
            ],
        );
        p.path(&[(end, 10.09), (end, 7.30), (middle, 7.30)]);
        if badge {
            self.stamp([0, 130, 60, 14], |pt @ (x, y)| {
                let edge = ((y - 7.).abs() - 6.).max(
                    ((x - 30.).abs() + (y - 7.).abs() - 29.5) * std::f32::consts::FRAC_1_SQRT_2,
                );
                ((edge + 1.).max(-p.distance(pt)), edge)
            });
        } else {
            self.stamp([0, 41, 36, 14], |(x, y)| {
                let d = p.distance((x, y - 1.));
                (-d, d - 1.06)
            });
        }
    }
}
