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

pub(super) struct Pen {
    strokes: Vec<(Point, Point, f32)>,
    radius: f32,
    bars: Vec<(Point, Point)>,
}
impl Pen {
    pub(super) fn new(width: f32) -> Self {
        Self {
            strokes: Vec::new(),
            bars: Vec::new(),
            radius: width / 2.,
        }
    }
    pub(super) fn flat(&mut self, a: Point, b: Point) {
        self.bars.push((a, b))
    }
    pub(super) fn path(&mut self, p: &[Point]) {
        for pair in p.windows(2) {
            if pair[0] != pair[1] {
                self.strokes.push((pair[0], pair[1], self.radius));
            }
        }
    }
    // Chained quadratic arcs. Endpoints share the same nib as the stems.
    pub(super) fn curve(&mut self, start: Point, arcs: &[(Point, Point)]) {
        self.path(&super::impact::curve(start, arcs));
    }
    pub(super) fn distance(&self, p: Point) -> f32 {
        let mut d = f32::INFINITY;
        for &((x, y), (a, b)) in &self.bars {
            let (u, v) = (a - x, b - y);
            let len = u.hypot(v);
            let (i, j) = (p.0 - x, p.1 - y);
            let along = (i * u + j * v) / len;
            let across = (i * v - j * u).abs() / len;
            d = d.min((across - self.radius).max(-along).max(along - len));
        }
        self.strokes
            .iter()
            .fold(d, |d, &(a, b, r)| d.min(line(p, a, b, r)))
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
    let mut pen = Pen::new(1.04);
    match n {
        0 => {
            pen.path(&[(3., 12.35), (3., 3.95), (7.25, 12.35), (7.25, 3.95)]);
            pen.path(&[(12.7, 6.15), (12.7, 12.35)]);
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
            pen.radius = 0.65;
            pen.flat((3.25, 7.67), (12.19, 7.67));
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

// The two inverse captions share the same o, t and baseline metrics.
// Fit separate advances to the source, including the short descender on
// the g. Stems and the crossbars have flat cuts, not round caps.
fn registration(stock: bool) -> Pen {
    let mut p = Pen::new(0.84);
    let (t, y) = if stock { (26.29, 4.39) } else { (21.99, 3.39) };
    p.flat((t, y + 0.17), (t, y + 5.36));
    p.flat((t - 1.17, y + 1.92), (t + 1.38, y + 1.92));
    p.curve((t, y + 5.28), &[((t, y + 6.48), (t + 1.16, y + 6.03))]);
    if stock {
        p.flat((11.88, 4.39), (11.88, 10.6));
        p.flat((13.53, 5.87), (13.53, 10.6));
        p.curve(
            (13.58, 7.26),
            &[
                ((13.96, 6.02), (15.19, 6.02)),
                ((16.48, 6.02), (16.48, 7.56)),
            ],
        );
        p.flat((16.48, 7.43), (16.48, 10.60));
        p.curve(
            (23.49, 4.97),
            &[
                ((20.58, 3.94), (20.58, 6.03)),
                ((20.58, 6.92), (22.19, 7.49)),
                ((23.85, 8.15), (23.85, 9.19)),
                ((23.85, 11.23), (20.49, 10.04)),
            ],
        );
        p.curve(
            (36.46, 6.22),
            &[
                ((33.52, 5.40), (33.52, 8.30)),
                ((33.52, 10.96), (36.46, 10.22)),
            ],
        );
        p.flat((37.91, 4.33), (37.91, 10.63));
        p.flat((38.03, 8.69), (40.78, 5.84));
        p.flat((39.14, 7.48), (41.15, 10.61));
    } else {
        p.flat((11.52, 3.44), (11.52, 9.57));
        p.flat((11.51, 3.62), (15.36, 9.34));
        p.flat((15.36, 3.44), (15.36, 9.57));
        p.flat((27.12, 3.39), (27.12, 9.57));
        p.curve(
            (27.12, 3.92),
            &[
                ((30.65, 3.34), (30.65, 5.04)),
                ((30.65, 6.53), (27.12, 6.46)),
            ],
        );
        p.curve(
            (28.65, 6.43),
            &[
                ((30.23, 6.42), (30.51, 8.05)),
                ((30.63, 8.86), (30.96, 9.26)),
            ],
        );
        p.curve(
            (32.22, 7.33),
            &[((32.22, 5.00), (33.87, 5.00)), ((35.48, 5.), (35.48, 7.22))],
        );
        p.flat((32.21, 7.29), (35.88, 7.29));
        p.curve((32.22, 7.22), &[((32.22, 10.43), (35.37, 9.07))]);
        p.flat((39.76, 4.85), (39.76, 9.03));
        p.curve((39.76, 8.89), &[((39.76, 11.26), (36.98, 10.36))]);
    }
    p
}

// The analysis counters have pronounced thick and thin strokes. The
// top of 1 is angled, 2 has a flat foot and 3 sweeps below the baseline.
fn counters() -> Vec<Vec<Point>> {
    use super::impact::curve;
    let mut two = curve(
        (18.03, 3.16),
        &[
            ((18.20, 0.76), (21.14, 0.76)),
            ((23.98, 0.76), (23.98, 3.39)),
            ((23.98, 5.18), (22.08, 6.83)),
        ],
    );
    two.extend([
        (20.10, 8.75),
        (24.18, 8.75),
        (24.18, 10.27),
        (17.69, 10.27),
        (17.69, 9.31),
        (20.47, 6.53),
    ]);
    two.extend(curve(
        (20.47, 6.53),
        &[
            ((21.98, 4.98), (21.98, 3.34)),
            ((21.98, 1.83), (20.66, 1.83)),
            ((19.35, 1.83), (18.73, 3.51)),
        ],
    ));
    let mut three = curve(
        (26.13, 2.64),
        &[
            ((26.8, 0.78), (29.07, 0.78)),
            ((31.72, 0.78), (31.72, 2.98)),
            ((31.72, 4.39), (29.72, 5.05)),
            ((32.24, 5.08), (32.24, 7.13)),
            ((32.24, 10.3), (25.53, 11.11)),
        ],
    );
    three.extend(curve(
        (25.46, 10.43),
        &[((30.2, 9.51), (30.2, 7.25)), ((30.2, 5.55), (27.59, 5.91))],
    ));
    three.extend(curve(
        (27.59, 5.01),
        &[
            ((29.63, 4.31), (29.63, 3.03)),
            ((29.63, 1.92), (28.62, 1.92)),
            ((27.42, 1.92), (26.78, 2.94)),
        ],
    ));
    vec![
        vec![
            (11.07, 1.89),
            (14.26, 0.83),
            (14.26, 10.25),
            (12.29, 10.25),
            (12.29, 2.53),
            (11.07, 2.84),
        ],
        two,
        three,
    ]
}

// Return signed distances to the light ink and to the whole silhouette,
// respectively. The game colours these two LA8 channels at draw time.
fn question(p: Point, wide: bool) -> f32 {
    let (x, y) = p;
    let sx = if wide { 1.21 } else { 1. };
    let q = ((x - if wide { 1.08 } else { 1.25 }) / sx, y);
    let ring = oval(q, (10.67, 10.33), 4.7, 2.8)
        .max(-oval(q, (10.31, 10.35), 2.37, 1.43))
        .max((10.1 - q.0).min(y - 10.43));
    ring.min(oval(q, (10.49, 16.13), 1.14, 1.09))
        .min(line(q, (10.51, 12.5), (10.51, 13.57), 0.78))
}

fn bang(p: Point) -> f32 {
    let cut = super::impact::distance(
        &[&[(12.39, 3.11), (16.94, 5.77), (8.54, 17.51), (6.62, 16.55)]],
        p,
    );
    cut.min(oval(p, (5.49, 20.47), 2.11, 2.19))
}

// RESULT has a curved leg on R and a hairline S. LEVEL UP uses a
// separate extended face, with a second quad for the green bloom.
fn result_title() -> Pen {
    let mut p = Pen::new(1.51);
    p.flat((2.25, 2.), (2.25, 16.2));
    p.flat((2.25, 2.73), (9.3, 2.73));
    p.curve(
        (9.23, 2.73),
        &[
            ((12.75, 2.73), (12.75, 5.95)),
            ((12.75, 9.04), (9.12, 9.04)),
        ],
    );
    p.flat((2.28, 9.04), (9.3, 9.04));
    p.curve(
        (8.25, 9.04),
        &[
            ((11.12, 9.04), (11.86, 11.75)),
            ((12.24, 13.78), (13.23, 15.62)),
        ],
    );
    p.flat((17.25, 2.), (17.25, 16.25));
    for (y, end) in [(2.75, 27.7), (8.75, 26.72), (15.5, 27.97)] {
        p.flat((17.62, y), (end, y));
    }
    p.curve(
        (40.13, 5.45),
        &[
            ((40.13, 2.61), (35.03, 2.61)),
            ((29.81, 2.61), (29.81, 5.43)),
            ((29.81, 8.34), (35.15, 8.56)),
            ((40.68, 8.98), (40.68, 12.23)),
            ((40.68, 15.62), (35.13, 15.62)),
            ((29.57, 15.62), (29.57, 12.12)),
        ],
    );
    p.flat((44.19, 1.9), (44.19, 11.95));
    p.curve(
        (44.19, 11.89),
        &[
            ((44.19, 15.62), (49.95, 15.62)),
            ((55.76, 15.62), (55.76, 11.89)),
        ],
    );
    p.flat((55.76, 11.92), (55.76, 1.9));
    p.flat((59.76, 2.), (59.76, 16.25));
    p.flat((60., 15.5), (70.19, 15.5));
    p.flat((68.01, 2.75), (81.52, 2.75));
    p.flat((74.76, 2.8), (74.76, 16.2));
    p
}

// This is a wide display face. The source has lighter horizontals,
// a single flat foot on the V, and short flat spans on the U and P.
// Use closed contours so the diagonals cannot introduce angled end caps.
fn level_up() -> Vec<Vec<Point>> {
    let l = |x, stem, end| {
        vec![
            (x, 4.),
            (stem, 4.),
            (stem, 11.),
            (end, 11.),
            (end, 12.73),
            (x, 12.73),
        ]
    };
    let e = |x, stem, end, middle| {
        vec![
            (x, 4.),
            (end, 4.),
            (end, 5.73),
            (stem, 5.73),
            (stem, 7.27),
            (middle, 7.27),
            (middle, 9.),
            (stem, 9.),
            (stem, 11.),
            (end, 11.),
            (end, 12.73),
            (x, 12.73),
        ]
    };
    let v = vec![
        (21.75, 4.),
        (23.84, 4.),
        (26.78, 10.32),
        (29.78, 4.),
        (32., 4.),
        (28.13, 12.48),
        (25.55, 12.48),
    ];
    let mut u = vec![(54.75, 4.), (57., 4.)];
    u.extend(super::impact::curve(
        (57., 9.91),
        &[((57., 11.), (58.31, 11.))],
    ));
    u.extend(super::impact::curve(
        (60.44, 11.),
        &[((61.74, 11.), (61.74, 9.91))],
    ));
    u.extend([(61.74, 4.), (64., 4.)]);
    u.extend(super::impact::curve(
        (64., 9.57),
        &[((64., 12.73), (60.75, 12.73))],
    ));
    u.extend(super::impact::curve(
        (58., 12.73),
        &[((54.75, 12.73), (54.75, 9.57))],
    ));
    let mut p = vec![(65., 4.)];
    p.extend(super::impact::curve(
        (71.42, 4.),
        &[((74., 4.), (74., 6.79)), ((74., 9.73), (71.42, 9.73))],
    ));
    p.extend([(67.27, 9.73), (67.27, 12.73), (65., 12.73)]);
    let mut counter = vec![(67.27, 5.73)];
    counter.extend(super::impact::curve(
        (70.91, 5.73),
        &[((71.74, 5.73), (71.74, 6.85)), ((71.74, 8.), (70.91, 8.))],
    ));
    counter.push((67.27, 8.));
    vec![
        l(4., 6.27, 12.2),
        e(13., 15.27, 21.25, 20.63),
        v,
        e(32.73, 35., 40.92, 40.45),
        l(41.73, 44., 49.93),
        u,
        p,
        counter,
    ]
}

impl Sheet {
    pub(super) fn result_labels(&mut self) {
        let title = result_title();
        self.stamp([172, 10, 84, 18], |p| (-1., title.distance(p)));
        let word = level_up();
        let paths = word.iter().map(Vec::as_slice).collect::<Vec<_>>();
        self.stamp([177, 46, 78, 18], |p| {
            (-1., super::impact::distance(&paths, p))
        });
        // The analysis counters on result001 are monoline. They do not
        // use the tapered, descending figures from battle_up001.
        let mut one = Pen::new(1.5);
        one.flat((5.74, 3.29), (5.74, 11.));
        one.flat((3.11, 5.45), (5.94, 3.58));
        let mut two = Pen::new(1.34);
        two.curve(
            (3.46, 5.38),
            &[
                ((3.46, 3.69), (5.62, 3.69)),
                ((7.67, 3.69), (7.67, 5.53)),
                ((7.67, 6.32), (5.62, 7.59)),
                ((3.49, 8.82), (3.49, 10.36)),
            ],
        );
        two.flat((3.47, 10.24), (8.3, 10.24));
        let mut three = Pen::new(1.34);
        three.curve(
            (3.56, 5.03),
            &[
                ((3.86, 3.69), (5.59, 3.69)),
                ((7.21, 3.69), (7.21, 5.29)),
                ((7.21, 6.84), (4.94, 6.84)),
            ],
        );
        three.curve(
            (4.94, 6.84),
            &[
                ((7.68, 6.84), (7.68, 8.58)),
                ((7.68, 10.39), (5.58, 10.39)),
                ((3.73, 10.39), (3.44, 9.37)),
            ],
        );
        for (i, pen) in [None, Some(one), Some(two), Some(three)].iter().enumerate() {
            self.stamp([84 + i * 11, 114, 11, 14], |p| {
                let d = match pen {
                    None => oval(p, (5.5, 7.), 2.25, 3.41).abs() - 0.69,
                    Some(pen) => pen.distance(p),
                };
                (d, d - 1.46)
            });
        }
    }

    pub(super) fn stamp(&mut self, [x, y, w, h]: [usize; 4], draw: impl Fn(Point) -> (f32, f32)) {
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
        let mut k = Pen::new(1.12);
        k.flat((9.05, 1.42), (9.05, 10.9));
        k.flat((9.12, 6.44), (13.9, 1.33));
        k.flat((10.8, 4.94), (14.26, 10.76));
        self.stamp([103, 31, 16, 12], |p| {
            (
                -1.,
                k.distance(p)
                    .min(oval(p, (4.26, 6.11), 2.53, 4.48).abs() - 0.57),
            )
        });
        let figures = counters();
        let contours = figures.iter().map(Vec::as_slice).collect::<Vec<_>>();
        self.stamp([95, 43, 33, 12], |p| {
            let q = (p.0, (p.1 - 5.6).abs().max(0.91) - 0.91);
            let zero = oval(q, (5., 0.), 3.5, 3.96).max(-oval(q, (5., 0.), 1.5, 2.87));
            (-1., zero.min(super::impact::distance(&contours, p)))
        });
        for stock in [false, true] {
            let ink = registration(stock);
            self.stamp([0, if stock { 106 } else { 92 }, 52, 14], |p @ (x, y)| {
                let (u, v) = ((x - 26.).abs(), (y - 7.).abs());
                let edge = (v - 6.).max((u + v - 25.5) * std::f32::consts::FRAC_1_SQRT_2);
                let mut d = ink.distance(p);
                if stock {
                    d = d.min(oval(p, (30.04, 8.24), 1.61, 2.27).abs() - 0.42)
                } else {
                    d = d
                        .min(oval(p, (18.26, 7.24), 1.56, 2.26).abs() - 0.42)
                        .min(oval(p, (38.34, 6.99), 1.48, 1.95).abs() - 0.42)
                }
                ((edge + 1.).max(-d), edge)
            });
        }
        self.stamp([128, 70, 20, 26], |p| {
            let d = bang(p);
            (d, d - 1.65)
        });
        for (cell, k, dx, dy) in [
            ([67, 99, 26, 26], 0.74, 6., 2.86),
            ([99, 97, 26, 30], 1., 4.12, 0.),
        ] {
            let cy = cell[3] as f32 * 0.5;
            self.stamp(cell, |p| {
                let disc = oval(p, (13., cy), 12., 12.);
                let mark = bang(((p.0 - dx) / k, (p.1 - dy) / k)) * k;
                (
                    mark.min((disc + 2.).max(1.65 - mark)),
                    disc.min(mark - 1.46),
                )
            });
        }
        // Both cross marks next to the diamonds have a stepped silhouette.
        for (x, y, r) in [(194, 99, 14), (224, 96, 16)] {
            self.stamp([x, y, 2 * r, 2 * r], |(a, b)| {
                let (u, v) = (
                    (a - r as f32).abs(),
                    (b - r as f32 + if r == 14 { 1. } else { 0. }).abs(),
                );
                let (bar, span) = if r == 14 { (4.76, 17.5) } else { (5.86, 21.5) };
                let d = ((u - v).abs() - bar).max(u + v - span) * std::f32::consts::FRAC_1_SQRT_2;
                (d, d - 1.7)
            });
        }
        for (cell, wide) in [([132, 100, 24, 24], false), ([162, 99, 28, 28], true)] {
            let r = cell[2] as f32 * 0.5;
            self.stamp(cell, |(x, y)| {
                // The larger diamond is one row higher within its tile.
                let y = if wide { y + 1. } else { y };
                let d = ((x - r).abs() + (y - r).abs() - r) * std::f32::consts::FRAC_1_SQRT_2;
                let glyph = question((x, (y - r) / (if wide { 1.2 } else { 1. }) + 12.), wide);
                let edge = d.max((x - r).abs().max((y - r).abs()) - r + 1.);
                ((edge + if wide { 1.42 } else { 2.15 }).max(-glyph), edge)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn level_up_has_two_flat_shoulders_and_one_unbroken_foot_on_the_v() {
        let pitch = 256 * S;
        let mut sheet = Sheet {
            pitch,
            pixels: vec![[0; 4]; pitch * 128 * S],
            key: 0,
        };
        sheet.result_labels();
        // At export resolution the V lies between two E glyphs. Check
        // its silhouette independently of the separately animated halo.
        let row = |y: usize| {
            let start = (46 * S + y) * pitch + 177 * S;
            &sheet.pixels[start..start + 78 * S]
        };
        let strokes = |y| {
            row(y)[21 * S + 1..32 * S + 1]
                .windows(2)
                .filter(|w| w[0][3] < 128 && w[1][3] >= 128)
                .count()
        };
        assert_eq!(strokes(4 * S), 2);
        assert_eq!(strokes(10 * S + 2), 1);
        assert_eq!(strokes(12 * S + 1), 1);
        // The final antialiased row has uniform coverage across the foot.
        let edge = &row(12 * S + 1)[26 * S..28 * S];
        assert!(edge[0][3] >= 230 && edge.iter().all(|p| p[3] == edge[0][3]));
        assert!(row(12 * S)[26 * S..28 * S].iter().all(|p| p[3] == 255));
        for y in 0..18 * S {
            let band = row(y);
            assert!(band[21 * S + 1..21 * S + 3]
                .iter()
                .chain(&band[32 * S..32 * S + 2])
                .all(|p| p[3] == 0));
            if !(4 * S..12 * S + 2).contains(&y) {
                assert!(band[21 * S + 2..32 * S].iter().all(|p| p[3] == 0));
            }
        }
    }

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
                        | (162..190, 99..127)
                        | (194..222, 99..127)
                        | (224..256, 96..128)
                );
                assert_eq!(sheet.pixels[y * pitch + x] != sentinel, touched);
            }
        }
    }
}
