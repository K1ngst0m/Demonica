//! The opt-in Noto sheet shares the guest's cells but not its advances.
//! Position only independent status labels and two-line help fields. The
//! game still owns word wrapping, prompts, text animation and the cursor.
use super::Vertex;
use ab_glyph::{Font, FontRef, ScaleFont};
use std::sync::OnceLock;

// Only for previously exported Noto packs. Native masks use guest layout.
const FACE: &[u8] = include_bytes!("../../assets/NotoSans-SemiBold.ttf");
const CAP: f32 = 8.4;
const MARGIN: f32 = 0.1;
const LETTERS: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const FIRST: usize = 305;
const PERIOD: usize = 162;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Pen {
    line: f32,
    next: f32,
    last: f32,
}

#[derive(Clone, Copy, Default)]
struct Metrics {
    left: f32,
    width: f32,
    advance: f32,
}

fn metrics(cell: usize) -> Option<Metrics> {
    static TABLE: OnceLock<[Metrics; LETTERS.len()]> = OnceLock::new();
    let index = cell.checked_sub(FIRST).filter(|i| *i < LETTERS.len())?;
    let table = TABLE.get_or_init(|| {
        let face = FontRef::try_from_slice(FACE).unwrap();
        let f = face.as_scaled(1000.);
        let scale = CAP
            / f.outline_glyph(f.scaled_glyph('H'))
                .unwrap()
                .px_bounds()
                .height();
        std::array::from_fn(|i| {
            let c = LETTERS.as_bytes()[i] as char;
            let glyph = f.scaled_glyph(c);
            let advance = f.h_advance(glyph.id);
            let bounds = f.outline_glyph(glyph).unwrap().px_bounds();
            Metrics {
                left: bounds.min.x * scale,
                width: bounds.width() * scale,
                advance: advance * scale,
            }
        })
    });
    Some(table[index])
}

impl Pen {
    pub(super) fn label(&mut self, v: &mut [Vertex], anchor: f32, limit: f32) {
        let [x, y, ..] = v[0][0];
        let [r, b, ..] = v[3][0];
        let u = (v[0][2][0] * 1024.).round() as usize;
        let t = (v[0][2][1] * 256.).round() as usize;
        if b - y != 14. || u % 14 != 1 || t % 15 != 1 || x < anchor {
            return;
        }
        let cell = t / 15 * 73 + u / 14;
        if self.line != y || x <= self.last || x - self.last > 16. {
            self.next = if x == anchor && anchor == 244. {
                x + 1.65
            } else {
                x
            };
        }
        self.line = y;
        // The space is a zero-width draw at the NEXT character's origin.
        if cell == 158 && r == x {
            self.next += 3.15;
            return;
        }
        self.last = x;
        let (left, width, advance) = if let Some(m) = metrics(cell) {
            // The unscaled atlas leaves an equal tenth on each side.
            let quad = m.width / (1. - 2. * MARGIN);
            (m.left - quad * MARGIN, quad, m.advance)
        } else if cell == PERIOD {
            (0.1, 2., 3.2)
        } else if (matches!(cell, 161 | 164 | 188 | 196) || (cell == 218 && anchor == 16.)) && r > x
        {
            // Keep the game's comma, colon, slash, apostrophe and hyphen
            // at native width, but don't switch back to its cursor mid-word.
            (0.35, r - x, r - x + 0.8)
        } else {
            self.line = -1.;
            return;
        };
        // Leave room for the end of the line even with a translation or
        // a new item name. Never spill into the adjacent icon or column.
        let at = self.next.min(x + (limit - r).max(0.) * 0.25);
        self.next = at + advance;
        if r > x && at + left + width <= limit {
            for p in v {
                p[0][0] = at + left + (p[0][0] - x) * width / (r - x);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_space_and_pen_reset_follow_the_drawn_line() {
        let mut pen = Pen::default();
        let mut draw = |cell: usize, x, y, width| {
            let mut v = [[[0.; 4]; 16]; 4];
            v[0][0] = [x, y, 0., 1.];
            v[3][0] = [x + width, y + 14., 0., 1.];
            v[0][2][0] = (cell % 73 * 14 + 1) as f32 / 1024.;
            v[0][2][1] = (cell / 73 * 15 + 1) as f32 / 256.;
            pen.label(&mut v, 244., 385.);
            (v[0][0][0], v[3][0][0])
        };
        let s = FIRST + LETTERS.find('S').unwrap();
        let first = draw(s, 244., 137., 7.);
        assert!(first.0 > 244.);
        let next = draw(s, 252., 137., 7.);
        assert_eq!(first, draw(s, 244., 155., 7.));
        draw(158, 256., 155., 0.);
        let spaced = draw(s, 256., 155., 7.);
        assert!((spaced.0 - next.0 - 3.15).abs() < 0.01);
        assert_eq!(first, draw(s, 244., 155., 7.));
        // An apostrophe must follow the reflowed word, even if its
        // original position is several pixels to the right.
        let mark = draw(196, 256., 155., 2.);
        let after = draw(s, 259., 155., 7.);
        assert!(mark.0 < 255. && mark.0 > first.1);
        assert!((after.0 - next.0 - 2.8).abs() < 0.01);
        assert_eq!(draw(s, 379., 173., 6.), (379., 385.));
    }
}
