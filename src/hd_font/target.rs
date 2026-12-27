//! Small battle masks, in the source atlas' texel coordinates. Fit the
//! centre lines to the two copies of each affinity together, then stroke
//! once with and once without the dark rim. The registration tabs use
//! inverse ink, the four counters have a heavier, tapered face.
use super::{Sheet, S};

type Point = (f32, f32);

fn line((x, y): Point, (a, b): Point, (c, d): Point, r: f32) -> f32 {
    let (dx, dy) = (c - a, d - b);
    let t = (((x - a) * dx + (y - b) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
    (x - a - t * dx).hypot(y - b - t * dy) - r
}
fn oval((x, y): Point, (a, b): Point, w: f32, h: f32) -> f32 {
    let (u, v) = ((x - a) / w, (y - b) / h);
    let k = u.hypot(v);
    if k == 0. {
        return -w.min(h);
    }
    k * (k - 1.) / (u / w).hypot(v / h)
}

struct Pen {
    strokes: Vec<(Point, Point, f32)>,
    radius: f32,
}
impl Pen {
    fn new(width: f32) -> Self {
        Self {
            strokes: Vec::new(),
            radius: width / 2.,
        }
    }
    fn path(&mut self, p: &[Point]) {
        for pair in p.windows(2) {
            if pair[0] != pair[1] {
                self.strokes.push((pair[0], pair[1], self.radius));
            }
        }
    }
    // Chained quadratic arcs. Endpoints share the same nib as the stems.
    fn curve(&mut self, mut start: Point, arcs: &[(Point, Point)]) {
        for &(ctrl, end) in arcs {
            let mut prev = start;
            for i in 1..=8 {
                let t = i as f32 / 8.;
                let blend = |a: f32, b: f32, c: f32| {
                    (1. - t) * (1. - t) * a + 2. * (1. - t) * t * b + t * t * c
                };
                let point = (blend(start.0, ctrl.0, end.0), blend(start.1, ctrl.1, end.1));
                self.path(&[prev, point]);
                prev = point;
            }
            start = end;
        }
    }
    fn distance(&self, p: Point) -> f32 {
        self.strokes
            .iter()
            .fold(f32::INFINITY, |d, &(a, b, r)| d.min(line(p, a, b, r)))
    }
    fn r(&mut self, x: f32, y: f32, k: f32) {
        let p = |u: f32, v: f32| (x + u * k, y + v * k);
        self.path(&[p(0., 0.), p(0., 8.6)]);
        self.curve(
            p(0., 0.),
            &[(p(4.6, -0.7), p(4.6, 2.2)), (p(4.6, 4.55), p(0., 4.45))],
        );
        self.curve(
            p(2., 4.45),
            &[(p(3.9, 4.2), p(4.2, 6.4)), (p(4.5, 8.), p(4.7, 8.6))],
        );
    }
}

fn affinity(n: usize) -> Pen {
    let mut pen = Pen::new(1.14);
    match n {
        0 => {
            pen.path(&[(3., 12.35), (3., 3.95), (7.25, 12.35), (7.25, 3.95)]);
            pen.path(&[(12.7, 6.35), (12.7, 12.35)]);
            pen.curve(
                (9.5, 6.35),
                &[((9.5, 8.), (9.5, 10.9)), ((9.5, 13.9), (12.7, 11.6))],
            );
        }
        1 => {
            pen.r(4.73, 3.85, 0.995);
            pen.path(&[(11.88, 12.35), (11.88, 5.2)]);
            pen.curve((11.88, 5.2), &[((11.88, 3.25), (13.63, 3.6))]);
            pen.path(&[(10.89, 6.48), (13.5, 6.48)]);
        }
        2 => {
            pen.path(&[(4., 3.9), (4., 12.3)]);
            pen.curve(
                (4., 3.9),
                &[((8.55, 3.05), (8.55, 8.1)), ((8.55, 12.95), (4., 12.3))],
            );
            pen.path(&[(10.3, 6.3), (10.3, 12.35)]);
            pen.curve((10.3, 8.5), &[((10.8, 6.2), (12.5, 6.3))]);
        }
        3 => {
            pen.curve(
                (7.45, 4.2),
                &[
                    ((4.2, 2.9), (4.2, 5.95)),
                    ((4.2, 7.2), (6.17, 8.04)),
                    ((8.04, 8.91), (7.93, 10.4)),
                    ((7.78, 13.52), (3.8, 11.98)),
                ],
            );
            pen.path(&[(10.65, 4.), (10.65, 11.)]);
            pen.curve((10.65, 11.), &[((10.65, 12.75), (12.48, 12.49))]);
            pen.path(&[(9.15, 6.45), (12., 6.45)]);
        }
        4 => {
            pen.path(&[
                (2.65, 3.95),
                (3.96, 12.37),
                (5.59, 3.95),
                (6.95, 12.37),
                (8.16, 3.95),
            ]);
            pen.path(&[(9.96, 3.95), (9.96, 12.37)]);
            pen.path(&[(9.96, 9.9), (12.79, 6.3)]);
            pen.path(&[(11., 8.46), (13.18, 12.37)]);
        }
        5 => {
            pen.radius = 0.67;
            pen.path(&[(3.23, 7.68), (12.39, 7.68)]);
        }
        _ => {
            pen.radius = 0.78;
            pen.curve(
                (5.03, 3.66),
                &[
                    ((9.83, 1.28), (9.83, 5.28)),
                    ((9.83, 7.18), (7.63, 8.04)),
                    ((6.69, 8.36), (6.69, 9.08)),
                ],
            );
        }
    }
    pen
}

fn name(stock: bool) -> Pen {
    let mut p = Pen::new(0.98);
    let y = if stock { 4.55 } else { 3.67 };
    let mut t = |x: f32| {
        p.path(&[(x, y + 0.45), (x, y + 5.2)]);
        p.curve((x, y + 5.2), &[((x, y + 6.6), (x + 1.17, y + 6.23))]);
        p.path(&[(x - 1., y + 1.87), (x + 1.15, y + 1.87)]);
    };
    t(if stock { 26.84 } else { 21.94 });
    if stock {
        p.path(&[(11.37, 4.65), (11.37, 10.81)]);
        p.path(&[(13.55, 6.33), (13.55, 10.81)]);
        p.curve((13.55, 7.27), &[((16.61, 5.06), (16.61, 7.68))]);
        p.path(&[(16.61, 7.68), (16.61, 10.81)]);
        p.curve(
            (23.59, 4.98),
            &[
                ((20.58, 3.8), (20.58, 5.99)),
                ((20.58, 6.87), (22.18, 7.55)),
                ((23.79, 8.11), (23.79, 9.42)),
                ((23.79, 11.75), (20.33, 10.4)),
            ],
        );
        p.curve(
            (36.82, 6.64),
            &[
                ((33.86, 5.82), (33.86, 8.63)),
                ((33.86, 11.49), (36.82, 10.54)),
            ],
        );
        p.path(&[(38.36, 4.6), (38.36, 10.81)]);
        p.path(&[(38.36, 9.06), (40.77, 6.41)]);
        p.path(&[(39.34, 8.08), (41.1, 10.78)]);
    } else {
        p.path(&[(11.65, 9.81), (11.65, 3.77), (14.96, 9.81), (14.96, 3.77)]);
        p.r(26.77, 3.8, 0.706);
        p.curve(
            (32.6, 7.53),
            &[
                ((32.6, 5.34), (34.19, 5.34)),
                ((35.71, 5.34), (35.71, 7.53)),
            ],
        );
        p.path(&[(35.71, 7.53), (32.6, 7.53)]);
        p.curve((32.6, 7.53), &[((32.6, 10.42), (35.38, 9.54))]);
        p.path(&[(40.03, 5.44), (40.03, 9.62)]);
        p.curve((40.03, 9.62), &[((40.03, 11.61), (37.3, 10.91))]);
    }
    p
}

fn digits() -> Pen {
    let mut p = Pen::new(1.94);
    p.path(&[(13.35, 1.98), (13.35, 9.25)]);
    p.radius = 0.53;
    p.path(&[(11.48, 2.13), (13.82, 1.5)]);
    p.path(&[(12.92, 9.78), (13.79, 9.78)]);
    p.radius = 0.92;
    p.curve(
        (18.97, 2.61),
        &[((23.1, 0.46), (23.1, 3.67)), ((23.1, 5.08), (21.3, 6.7))],
    );
    p.path(&[(21.3, 6.7), (18.7, 9.36), (23.23, 9.36)]);
    p.curve(
        (26.85, 2.46),
        &[
            ((30.64, 0.74), (30.64, 3.25)),
            ((30.64, 4.77), (28.4, 5.35)),
            ((31.28, 5.16), (31.28, 7.17)),
            ((31.28, 9.05), (26.66, 10.04)),
        ],
    );
    p
}

// Return signed distances to the light ink and to the whole silhouette,
// respectively. The game colours these two LA8 channels at draw time.
fn question(p: Point, wide: bool) -> f32 {
    let (x, y) = p;
    let sx = if wide { 1.16 } else { 1. };
    let q = ((x - 1.2) / sx, y);
    let ring = oval(q, (10.67, 10.33), 4.7, 2.8)
        .max(-oval(q, (10.31, 10.35), 2.37, 1.43))
        .max((10.1 - q.0).min(y - 10.43));
    ring.min(oval(q, (10.45, 15.97), 1.14, 1.09))
        .min(line(q, (10.51, 12.5), (10.51, 13.57), 0.78))
}

fn bang(p: Point) -> f32 {
    let (x, y) = p;
    let k = ((x - 8.) * 0.49 - (y - 15.5) * 0.87).clamp(0., 11.95);
    let (dx, dy) = (x - 8. - k * 0.49, y - 15.5 + k * 0.87);
    (dx.hypot(dy) - 1.05 - k * 0.135).min(oval(p, (5.47, 20.24), 2.3, 2.3))
}

impl Sheet {
    fn stamp(&mut self, [x, y, w, h]: [usize; 4], draw: impl Fn(Point) -> (f32, f32)) {
        let coverage = |d: f32| ((0.5 - d * S as f32).clamp(0., 1.) * 255.).round() as u8;
        for dy in 0..h * S {
            for dx in 0..w * S {
                let (ink, shape) =
                    draw(((dx as f32 + 0.5) / S as f32, (dy as f32 + 0.5) / S as f32));
                let l = coverage(ink);
                self.pixels[(y * S + dy) * self.pitch + x * S + dx] = [l, l, l, coverage(shape)];
            }
        }
    }

    pub(super) fn affinities(&mut self, x: usize, y: usize, rim: f32) {
        for n in 0..7 {
            let pen = affinity(n);
            self.stamp([x + 15 * n, y, 15, 15], |p| {
                let mut d = pen.distance(p);
                if n == 6 {
                    d = d.min(oval(p, (6.7, 12.02), 1.16, 0.99));
                }
                (if rim > 0. { d } else { -1. }, d - rim)
            });
        }
    }

    pub(super) fn plain_affinities(&mut self, x: usize, y: usize) {
        let pitch = 105 * S;
        for (r, row) in super::affinity_strip().chunks_exact(pitch).enumerate() {
            let start = (y * S + r) * self.pitch + x * S;
            self.pixels[start..start + pitch].copy_from_slice(row);
        }
    }
    pub(super) fn target(&mut self) {
        self.plain_affinities(27, 0);
        self.affinities(151, 76, 1.);
        let mut k = Pen::new(1.14);
        k.path(&[(8.99, 1.8), (8.99, 10.39)]);
        k.path(&[(8.99, 6.91), (13.78, 1.8)]);
        k.path(&[(10.56, 5.25), (14., 10.41)]);
        self.stamp([103, 31, 16, 12], |p| {
            (
                -1.,
                k.distance(p)
                    .min(oval(p, (4.15, 6.1), 2.38, 4.3).abs() - 0.61),
            )
        });
        let figures = digits();
        self.stamp([95, 43, 33, 12], |p| {
            let zero = oval(p, (5., 5.6), 3.49, 4.9).max(-oval(p, (5., 5.6), 1.57, 3.93));
            (-1., zero.min(figures.distance(p)))
        });
        for stock in [false, true] {
            let ink = name(stock);
            self.stamp([0, if stock { 106 } else { 92 }, 52, 14], |p @ (x, y)| {
                let (u, v) = ((x - 26.).abs(), (y - 7.).abs());
                let edge = (v - 6.).max((u + v - 25.5) * std::f32::consts::FRAC_1_SQRT_2);
                let mut d = ink.distance(p);
                if stock {
                    d = d.min(oval(p, (30.73, 8.57), 1.6, 2.26).abs() - 0.48)
                } else {
                    d = d
                        .min(oval(p, (18.12, 7.56), 1.54, 2.24).abs() - 0.47)
                        .min(oval(p, (38.54, 7.45), 1.49, 2.04).abs() - 0.47)
                }
                ((edge + 1.).max(-d), edge)
            });
        }
        self.stamp([128, 70, 20, 26], |p| {
            let d = bang(p);
            (d, d - 1.65)
        });
        for (cell, k) in [([67, 99, 26, 26], 0.72), ([99, 97, 26, 30], 1.)] {
            let cy = cell[3] as f32 * 0.5;
            self.stamp(cell, |p| {
                let disc = oval(p, (13., cy), 12., 12.);
                let mark = bang(((p.0 - 13.) / k + 10., (p.1 - cy) / k + 13.)) * k;
                (
                    mark.min((disc + 2.).max(1.46 - mark)),
                    disc.min(mark - 1.46),
                )
            });
        }
        // Both cross marks next to the diamonds have a stepped silhouette.
        for (x, y, r) in [(194, 99, 14), (224, 96, 16)] {
            self.stamp([x, y, 2 * r, 2 * r], |(a, b)| {
                let (u, v) = ((a - r as f32).abs(), (b - r as f32).abs());
                let d = ((u - v).abs() - 0.39 * r as f32).max(u + v - 1.27 * r as f32)
                    * std::f32::consts::FRAC_1_SQRT_2;
                (d, d - 1.7)
            });
        }
        for (cell, wide) in [([132, 100, 24, 24], false), ([162, 98, 28, 28], true)] {
            let r = cell[2] as f32 * 0.5;
            self.stamp(cell, |(x, y)| {
                let d = ((x - r).abs() + (y - r).abs() - r) * std::f32::consts::FRAC_1_SQRT_2;
                let glyph = question((x, (y - r) / (if wide { 1.2 } else { 1. }) + 12.), wide);
                let edge = d.max((x - r).abs().max((y - r).abs()) - r + 1.);
                ((edge + 1.8).max(-glyph), edge)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_two_affinity_rows_share_ink_and_only_one_has_a_rim() {
        let pitch = 256 * S;
        let mut sheet = Sheet {
            pitch,
            pixels: vec![[0; 4]; pitch * 128 * S],
            key: 0,
        };
        sheet.target();
        for cell in 0..7 {
            let mut white = 0;
            let mut black = 0;
            for y in 0..15 * S {
                for x in cell * 15 * S..(cell + 1) * 15 * S {
                    let a = sheet.pixels[y * pitch + x + 27 * S][3];
                    let [l, _, _, b] = sheet.pixels[(y + 76 * S) * pitch + x + 151 * S];
                    assert_eq!(a, l);
                    assert!(b >= l);
                    white += usize::from(a == 255);
                    black += usize::from(b == 255 && l == 0);
                }
            }
            assert!(white > 80 && black > 80);
        }
    }

    #[test]
    fn no_spill_into_neighbouring_sprites_or_notices() {
        let pitch = 256 * S;
        let sentinel = [3, 5, 7, 11];
        let mut sheet = Sheet {
            pitch,
            pixels: vec![sentinel; pitch * 128 * S],
            key: 0,
        };
        sheet.target();
        for y in 0..128 * S {
            for x in 0..pitch {
                let touched = matches!(
                    (x / S, y / S),
                    (27..132, 0..15)
                        | (103..119, 31..43)
                        | (95..128, 43..55)
                        | (0..52, 92..120)
                        | (128..148, 70..96)
                        | (151..256, 76..91)
                        | (67..93, 99..125)
                        | (99..125, 97..127)
                        | (132..156, 100..124)
                        | (162..190, 98..126)
                        | (194..222, 99..127)
                        | (224..256, 96..128)
                );
                assert_eq!(sheet.pixels[y * pitch + x] != sentinel, touched);
            }
        }
    }
}
