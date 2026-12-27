//! The status ribbon uses extended single-stroke capitals on a ten-unit
//! grid. Keep their round joins, proportions and cyan tint at display scale.
use super::{Face, Letter};

pub(super) fn paint(data: &mut [u8], pitch: u32, g: &Letter, left: f32, top: f32) {
    let [x, y, w, h] = g.rect;
    let k = w / 80.;
    let ky = h / 10.;
    let thickness = k.min(ky) * 0.66;
    let rows = data.len() / 4 / pitch as usize;
    let mut stroke = |points: &[(f32, f32)]| {
        for edge in points.windows(2) {
            let (ax, ay) = (x - left + edge[0].0 * k, y - top + edge[0].1 * ky);
            let (bx, by) = (x - left + edge[1].0 * k, y - top + edge[1].1 * ky);
            let (dx, dy) = (bx - ax, by - ay);
            let d2 = dx * dx + dy * dy;
            let r = thickness + 0.5;
            for j in (ay.min(by) - r) as usize..rows.min((ay.max(by) + r).ceil() as usize) {
                for i in (ax.min(bx) - r) as usize
                    ..(pitch as usize).min((ax.max(bx) + r).ceil() as usize)
                {
                    let (px, py) = (i as f32 + 0.5 - ax, j as f32 + 0.5 - ay);
                    let a = ((px * dx + py * dy) / d2).clamp(0., 1.);
                    let cover = (r - (px - a * dx).hypot(py - a * dy)).clamp(0., 1.);
                    let index = 4 * (j * pitch as usize + i);
                    let alpha = (cover * g.tint[3] as f32).round() as u8;
                    if alpha > data[index + 3] {
                        data[index..index + 3].copy_from_slice(&g.tint[..3]);
                        data[index + 3] = alpha;
                    }
                }
            }
        }
    };
    if g.face == Face::Skills {
        stroke(&[
            (11.1, 2.9),
            (10.5, 2.),
            (9.4, 1.6),
            (3.7, 1.6),
            (2.5, 2.),
            (2., 2.9),
            (2., 3.8),
            (2.6, 4.5),
            (3.7, 4.8),
            (9.4, 5.1),
            (10.6, 5.5),
            (11.1, 6.2),
            (11.1, 7.1),
            (10.5, 8.),
            (9.4, 8.4),
            (3.7, 8.4),
            (2.5, 8.),
            (2., 7.1),
        ]);
        stroke(&[(14.5, 1.6), (14.5, 8.4)]);
        stroke(&[(22.5, 1.6), (15.2, 5.), (22.5, 8.4)]);
        stroke(&[(25.7, 1.6), (25.7, 8.4)]);
        for x in [29.6, 40.5] {
            stroke(&[(x, 1.6), (x, 8.4), (x + 8., 8.4)])
        }
    } else {
        for x in [2.6, 56.] {
            stroke(&[(x + 6.6, 1.6), (x, 1.6), (x, 8.4), (x + 6.6, 8.4)]);
            stroke(&[(x, 4.7), (x + 5.9, 4.7)]);
        }
        stroke(&[
            (13.9, 1.6),
            (17.5, 1.6),
            (18.8, 2.),
            (19.4, 3.3),
            (19.4, 6.7),
            (18.8, 8.),
            (17.5, 8.4),
            (13.9, 8.4),
            (12.4, 8.),
            (11.7, 6.7),
            (11.7, 3.3),
            (12.4, 2.),
            (13.9, 1.6),
        ]);
        stroke(&[(16., 6.7), (19.2, 9.3)]);
        stroke(&[
            (22.5, 1.6),
            (22.5, 6.7),
            (23.1, 8.),
            (24.5, 8.4),
            (27.8, 8.4),
            (29., 8.),
            (29.7, 6.7),
            (29.7, 1.6),
        ]);
        stroke(&[(32.8, 1.6), (32.8, 8.4)]);
        stroke(&[
            (35.9, 8.4),
            (35.9, 1.6),
            (41.4, 1.6),
            (42.7, 2.),
            (43.2, 3.1),
            (43.2, 4.2),
            (42.6, 5.2),
            (41.4, 5.6),
            (35.9, 5.6),
        ]);
        stroke(&[
            (45.8, 8.4),
            (45.8, 1.6),
            (49.8, 8.4),
            (53.7, 1.6),
            (53.7, 8.4),
        ]);
        stroke(&[(64.8, 8.4), (64.8, 1.6), (71., 8.4), (71., 1.6)]);
        stroke(&[(72.9, 1.6), (79.3, 1.6)]);
        stroke(&[(76.1, 1.6), (76.1, 8.4)]);
    }
}
