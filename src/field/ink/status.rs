//! The left column uses two number sheets and a status atlas. Match whole
//! source cells, including their extents. In particular the segmented gauges
//! also sample the number sheet, but use a constant UV.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Plate {
    Plain,
    Tab,
    Outlined,
    Console,
    Title,
    Neon,
    Flash,
    Registration,
    Arrow(bool),
    Level,
    Attribute,
    Combat,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Label {
    pub text: &'static str,
    pub plate: Plate,
    pub width: f32,
    pub height: f32,
    pub shift: f32,
}

pub(super) fn label([u, v, w, h]: [usize; 4]) -> Option<Label> {
    use Plate::*;
    // Ink width, cap height and horizontal offset from the cell centre,
    // measured in the original LCD coordinate system.
    let (text, plate, width, height, shift) = match (u, v, w, h) {
        (86, 35, 24, 9) => ("LEVEL", Level, 19., 5.1, 0.),
        (0, 65, 50, 12) => ("NEXT Lv", Plain, 34., 8., -2.),
        (54, 33, 16, 11) => ("HP", Plain, 15., 8.5, 0.),
        (54, 44, 18, 11) => ("MP", Plain, 17., 8.5, 0.),
        (151..=241, 99, 15, 15) if (u - 151) % 15 == 0 => {
            let name = ["Nu", "Rf", "Dr", "St", "Wk", "−", "?"][(u - 151) / 15];
            (
                name,
                Plain,
                match name {
                    "?" => 9.,
                    "Wk" => 13.5,
                    _ => 11.6,
                },
                9.5,
                0.,
            )
        }
        (221, 1..=65, 34, 16) if v % 16 == 1 => {
            let name = ["ST", "MA", "VI", "AG", "LU"][v / 16];
            (name, Attribute, 14., 9., 2.)
        }
        (140, 35 | 49 | 63, 79, 14) => {
            let (name, width) =
                [("Sword ATK", 58.), ("Gun ATK", 48.), ("Defense", 45.)][(v - 35) / 14];
            (name, Combat, width, 8.4, -0.5)
        }
        (0, 77, 76, 12) => ("ANALYZE LEVEL", Plain, 71., 8., 1.),
        (3, 89, 71, 12) => ("DEMON SOURCE", Plain, 69., 8., 0.),
        (86, 45, 20, 10) => ("MAX", Outlined, 17., 5.6, 0.),
        (81, 81, 38, 14) => ("USED", Plain, 30., 9., 0.),
        (81, 95, 38, 14) => ("OWN", Plain, 27., 9., 0.),
        (81, 109, 38, 14) => ("???", Plain, 28., 10., 0.),
        _ => return None,
    };
    Some(Label {
        text,
        plate,
        width: width / w as f32,
        height: height / h as f32,
        shift: shift / w as f32,
    })
}

pub(super) fn digit([u, v, w, h]: [usize; 4], step: usize) -> Option<char> {
    if step == 5 && [u, v, w, h] == [15, 8, 5, 8] {
        return Some('/');
    }
    if step == 5 && v == 0 && w == 5 && h == 8 && u % 5 == 0 {
        return char::from_digit((u / 5) as u32, 10);
    }
    if w != step || h != 12 || u % step != 0 || !matches!(v, 0 | 12) {
        return None;
    }
    match (u / step, v) {
        (i @ 0..=4, _) => char::from_digit((i + v / 12 * 5) as u32, 10),
        (6, 0) => Some('?'),
        (6, 12) if step == 7 => Some('/'),
        (7, 0) if step == 7 => Some('+'),
        (7, 12) if step == 7 => Some('−'),
        _ => None,
    }
}

// Some labels have a baked-in backing. Recreate the original
// bevels at the final pixel grid. All bars and elemental art stay on the LCD.
impl Plate {
    pub fn draw(self, data: &mut [u8], stride: u32, [x, y, w, h]: [f32; 4], tint: [u8; 4]) {
        let (sw, sh) = match self {
            Self::Registration => (52., 14.),
            Self::Arrow(_) => (10., 14.),
            Self::Plain
            | Self::Outlined
            | Self::Console
            | Self::Neon
            | Self::Title
            | Self::Flash => return,
            Self::Tab => (36., 12.),
            Self::Level => (24., 9.),
            Self::Attribute => (34., 16.),
            Self::Combat => (79., 14.),
        };
        let scale = (w / sw).min(h / sh);
        let edge = |d: f32| (0.5 + d * scale).clamp(0., 1.);
        let rows = data.len() / (stride as usize * 4);
        for j in y.floor() as usize..((y + h).ceil() as usize).min(rows) {
            let v = (j as f32 + 0.5 - y) * sh / h;
            for i in x.floor() as usize..((x + w).ceil() as usize).min(stride as usize) {
                let u = (i as f32 + 0.5 - x) * sw / w;
                let (rgb, a) = match self {
                    Self::Tab => ([192. + (v - 6.).abs() * 6., 233. - v * 3., 255.], 1.),
                    Self::Level => (
                        [0.; 3],
                        edge((10.5 - (u - 12.).abs()).min(3.5 - (v - 4.5).abs())),
                    ),
                    Self::Attribute => {
                        let dy = (v - 8.).abs();
                        let d = (7. - dy).min((u + v - 14.).min(33.5 - dy - u) * 0.707);
                        let t = ((u - 4.) / 28.).clamp(0., 1.);
                        ([24. * t, 255. - 145. * t, 255. - 35. * t], edge(d))
                    }
                    Self::Combat => {
                        let dy = (v - 7.).abs();
                        let outline = edge((6. - dy).min((u - 0.5 - dy) * 0.707));
                        let t = edge((5. - dy).min((u - 2. - dy).min(77. - dy - u) * 0.707));
                        ([9. + 15. * t, 42. + 68. * t, 85. + 135. * t], outline)
                    }
                    Self::Registration => {
                        let dy = (v - 7.).abs();
                        let d = (6.6 - dy).min((25.8 - (u - 26.).abs() - dy) * 0.707);
                        ([255. * edge(d - 1.); 3], edge(d))
                    }
                    Self::Arrow(right) => {
                        let u = if right { 10. - u } else { u };
                        let distance = (v - 7.).abs();
                        let d = (6.4 - distance).min((u * 1.3 + 0.6 - distance).min(9.8 - u));
                        ([255.; 3], edge(d))
                    }
                    _ => unreachable!(),
                };
                if a > 0. {
                    let off = (j * stride as usize + i) * 4;
                    for c in 0..3 {
                        data[off + c] = if self == Self::Tab {
                            rgb[c] as u8
                        } else {
                            (rgb[c] * tint[c] as f32 / 255.).round() as u8
                        };
                    }
                    data[off + 3] = (a * tint[3] as f32).round() as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_numbers_use_the_bound_pitch_and_leave_gauges_alone() {
        for pitch in [7, 8] {
            for i in 0..10 {
                assert_eq!(
                    digit([i % 5 * pitch, i / 5 * 12, pitch, 12], pitch),
                    char::from_digit(i as u32, 10)
                );
            }
            assert_eq!(digit([pitch * 6, 0, pitch, 12], pitch), Some('?'));
            assert_eq!(digit([0, 0, 0, 0], pitch), None);
        }
        assert_eq!(digit([42, 12, 7, 12], 7), Some('/'));
        assert_eq!(digit([49, 0, 7, 12], 7), Some('+'));
        assert_eq!(digit([49, 12, 7, 12], 7), Some('−'));
        assert_eq!(digit([0, 0, 8, 12], 7), None);
        assert_eq!(digit([1, 0, 7, 12], 7), None);
    }

    #[test]
    fn only_the_affinity_captions_are_replaced() {
        for (i, expected) in ["Nu", "Rf", "Dr", "St", "Wk", "−", "?"].iter().enumerate() {
            assert_eq!(label([151 + i * 15, 99, 15, 15]).unwrap().text, *expected);
        }
        assert!(label([75, 1, 145, 33]).is_none());
        assert!(label([0, 146, 168, 14]).is_none());
        assert!(label([140, 49, 78, 14]).is_none());
    }
}
