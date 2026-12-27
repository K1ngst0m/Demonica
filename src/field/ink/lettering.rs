//! Monoline display lettering. Keep the wide capitals, black keyline,
//! fine headings and luminous captions separate from the dialogue face.
use super::{
    status::{Label, Plate},
    Letter,
};

// Polylines on an 8x8 grid. Spaces separate strokes of the same glyph.
fn paths(c: u8) -> &'static str {
    match c {
        b'A' => "084088 2464",
        b'C' => "8160200107286887",
        b'D' => "08006081876808",
        b'K' => "0008 8005 3488",
        b'E' => "80000888 0474",
        b'F' => "800008 0474",
        b'G' => "81602001072868878454",
        b'H' => "0008 0484 8088",
        b'I' => "4048",
        b'L' => "000888",
        b'M' => "0800458088",
        b'N' => "08008880",
        b'O' | b'0' => "206081876828070120",
        b'P' => "08006081836404",
        b'R' => "08006081836404 4488",
        b'S' => "816020010324648587682807",
        b'T' => "0080 4048",
        b'U' => "000728688780",
        b'V' => "004880",
        b'W' => "0028446880",
        b'X' => "0088 0880",
        b'Y' => "004480 4448",
        b'Z' => "00800888",
        b'v' => "034883",
        b'!' => "4045 4748",
        b'/' => "0880",
        b'1' => "214048",
        b'2' => "012060818364040888",
        b'3' => "006081836424 6485876808",
        b'4' => "300585 6068",
        b'5' => "8000046485876808",
        b'6' => "8160200107286887856404",
        b'7' => "008028",
        b'8' => "206081836424030120 2405072868878564",
        b'9' => "0728688781602001032484",
        _ => "",
    }
}

pub(super) fn paint(
    data: &mut [u8],
    pitch: u32,
    g: &Letter,
    left: f32,
    top: f32,
    label: Label,
) -> bool {
    let [x, y, w, h] = g.rect;
    let (weight, outline, neon) = match label.plate {
        Plate::Title => (
            if label.text == "RESULT" { 0.09 } else { 0.128 },
            false,
            false,
        ),
        Plate::Neon => (0.158, label.text == "SELECT", label.text != "SELECT"),
        Plate::Flash => (0.21, false, false),
        Plate::Console => (0.188, true, false),
        _ => return false,
    };
    let (height, width) = (h * label.height, w * label.width);
    let diameter = (height * weight).max(1.);
    let rows = data.len() / 4 / pitch as usize;
    let advance = |c| match c {
        b'I' | b'!' => 0.49,
        b' ' => 0.62,
        _ => 1.,
    };
    let step = width / label.text.bytes().map(advance).sum::<f32>();
    let dy = y - top + (h - height + diameter) * 0.5;
    let mut dx = x - left + (w - width) * 0.5 + w * label.shift;
    let radius = (diameter * 0.5).min(step * 0.17);
    if label.text == "ENEMY" {
        // The magenta ink must remain on the guest LCD until the
        // compositor has tested for this row. Cover only the text cell.
        for j in (y - top).floor() as usize..((y + h - top).ceil() as usize).min(rows) {
            for i in
                (x - left).floor() as usize..((x + w - left).ceil() as usize).min(pitch as usize)
            {
                let k = (j * pitch as usize + i) * 4;
                data[k..k + 4].copy_from_slice(&[0, 0, 0, g.tint[3]]);
            }
        }
    }
    let mut lines = Vec::with_capacity(50);
    for c in label.text.bytes() {
        let adv = step * advance(c);
        for path in paths(c).split_ascii_whitespace() {
            let mut prev = None;
            for p in path.as_bytes().chunks_exact(2) {
                let px = dx
                    + adv * 0.5
                    + (p[0] as f32 - b'4' as f32) * ((adv * 0.86 - diameter).max(0.) / 8.);
                let py = dy + (p[1] - b'0') as f32 * ((height - diameter) / 8.);
                if let Some((ax, ay)) = prev {
                    lines.push((ax, ay, px, py));
                }
                prev = Some((px, py));
            }
        }
        dx += adv;
    }
    let edge = if outline {
        (height * 0.14).max(0.78)
    } else if neon {
        height * 0.24
    } else {
        0.
    };
    for back in [true, false] {
        if back && edge == 0. {
            continue;
        }
        let r = radius + 0.5 + if back { edge } else { 0. };
        for &(ax, ay, bx, by) in &lines {
            let (vx, vy) = (bx - ax, by - ay);
            let l2 = (vx * vx + vy * vy).max(0.001);
            for j in (ay.min(by) - r) as usize..((ay.max(by) + r).ceil() as usize).min(rows) {
                for i in (ax.min(bx) - r) as usize
                    ..((ax.max(bx) + r).ceil() as usize).min(pitch as usize)
                {
                    let (u, v) = (i as f32 + 0.5 - ax, j as f32 + 0.5 - ay);
                    let f = ((u * vx + v * vy) / l2).clamp(0., 1.);
                    let d = ((u - f * vx).powi(2) + (v - f * vy).powi(2)).sqrt();
                    let a = if back && neon {
                        ((r - d) / (edge + 0.5)).clamp(0., 1.).powi(2) * 0.70
                    } else {
                        (r - d).clamp(0., 1.)
                    };
                    if a == 0. {
                        continue;
                    }
                    let k = (j * pitch as usize + i) * 4;
                    let pixel = &mut data[k..k + 4];
                    if back && outline {
                        if label.text == "SELECT" {
                            pixel[..3].copy_from_slice(&[0, 38, 98]);
                        } else {
                            pixel[..3].fill(0);
                        }
                    } else {
                        for (dest, src) in pixel.iter_mut().zip(g.tint).take(3) {
                            *dest = if outline {
                                (*dest).max((src as f32 * a).round() as u8)
                            } else {
                                src
                            };
                        }
                    }
                    pixel[3] = pixel[3].max((a * g.tint[3] as f32).round() as u8);
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complete_display_alphabet() {
        for c in b"ACDEFGHIKLMNOPRSTUVWXYZv!/0123456789" {
            let strokes = paths(*c);
            assert!(!strokes.is_empty(), "missing {}", *c as char);
            for line in strokes.split_ascii_whitespace() {
                assert!(line.len() >= 4 && line.len() % 2 == 0);
                assert!(line.bytes().all(|x| (b'0'..=b'8').contains(&x)));
            }
        }
    }
}
