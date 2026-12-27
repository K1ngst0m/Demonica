//! Keep the small Gothic runs out of the low-resolution LCD pass. The title
//! still chooses each glyph, its origin, colour and clip. Draw each run
//! immediately above its LCD slice, below the next window in the stack.
mod heading;
use super::Vertex;
use crate::view::{Layout, Part};
use std::{cell::RefCell, sync::Arc};
use zakuro_common::memory_map::FCRAM_PADDR;
use zakuro_core::Screen;
use zakuro_gpu::{pack::texture_id, registers::*};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Letter {
    lower: bool,
    rect: [f32; 4],
    tint: [u8; 4],
    face: Face,
    c: char,
}
impl Letter {
    // Use the LCD motion limits for a sliding journal. Never interpolate
    // across a change of text, a palette switch or a different screen.
    fn between(mut self, old: Self) -> Self {
        let limit = if self.face == Face::Large || self.lower {
            144.
        } else {
            48.
        };
        if self.face == old.face
            && self.lower == old.lower
            && self.c == old.c
            && self.rect[2..] == old.rect[2..]
            && (self.rect[0] - old.rect[0]).abs() <= limit
            && (self.rect[1] - old.rect[1]).abs() <= 48.
            && self
                .tint
                .iter()
                .zip(old.tint)
                .all(|(c, v)| c.abs_diff(v) <= 102)
        {
            for i in 0..2 {
                self.rect[i] = (self.rect[i] + old.rect[i]) * 0.5
            }
            for i in 0..4 {
                self.tint[i] = self.tint[i].midpoint(old.tint[i])
            }
        }
        self
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Face {
    Small,
    Large,
    Tiny,
    Dialogue,
    Speaker,
    Equipment,
    Skills,
    Active,
    Done,
}

#[derive(Clone, Copy)]
enum Page {
    Cells(usize),
    Status,
    Journal,
    Other,
}
#[derive(Default)]
struct Batch {
    letters: Vec<Letter>,
    pages: Vec<(u32, usize, Option<Page>)>,
}
thread_local! {static BATCH: RefCell<Batch> = RefCell::default();}

fn code(id: usize) -> Option<char> {
    match id {
        305..=366 => Some(
            b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"[id - 305] as char,
        ),
        161 => Some(','),
        162 => Some('.'),
        164 => Some(':'),
        165 => Some(';'),
        166 => Some('?'),
        167 => Some('!'),
        188 => Some('/'),
        199 => Some('('),
        200 => Some(')'),
        203 => Some('['),
        204 => Some(']'),
        217 => Some('+'),
        196 => Some('\''),
        218 => Some('-'),
        _ => None,
    }
}

pub(super) fn record(lower: bool, r: &[u32], v: &mut [Vertex]) {
    let [x, y, ..] = v[0][0];
    let [right, bottom, ..] = v[3][0];
    let tint = v[0][1];
    if x >= right || y >= bottom || tint[3] <= 0. {
        return;
    }
    let dim = r[REG_TEXTURE0_DIMENSIONS];
    let (w, h) = (dim >> 16, dim & 65535);
    let (u, t) = (
        (v[0][2][0] * w as f32).round() as usize,
        (v[0][2][1] * h as f32).round() as usize,
    );
    let (face, cw, ch) = match (w, h, r[REG_TEXTURE0_FORMAT]) {
        (1024, 256, 11) => (Face::Small, 14, 15),
        (256, 64, 11) => (Face::Large, 17, 21),
        (128, 1024, 11) => (Face::Tiny, 11, 12),
        (256, 512, 11) => (Face::Dialogue, 17, 22),
        (128, 256, 11) => (Face::Speaker, 14, 17),
        (256, 256, 0) if !lower && u == 0 && matches!(t, 102 | 113) => (
            if t == 102 {
                Face::Equipment
            } else {
                Face::Skills
            },
            1,
            1,
        ),
        (256, 256, 5) if lower && u == 0 && matches!(t, 198 | 214) => {
            (if t == 198 { Face::Done } else { Face::Active }, 1, 1)
        }
        _ => return,
    };
    // Journal badges shade the two edges of a single textured quad.
    let tint = if matches!(face, Face::Active | Face::Done) && v.iter().all(|p| p[1][3] == tint[3])
    {
        std::array::from_fn(|i| v.iter().map(|p| p[1][i]).sum::<f32>() / v.len() as f32)
    } else if v.iter().all(|p| p[1] == tint) {
        tint
    } else {
        return;
    };
    if cw > 1 && (u % cw != 1 || t % ch != 1) {
        return;
    }
    BATCH.with_borrow_mut(|draw| {
        let addr = r[REG_TEXTURE0_ADDRESS];
        let n = match r[REG_TEXTURE0_FORMAT] {
            0 => w * h * 4,
            5 => w * h * 2,
            _ => w * h / 2,
        } as usize;
        let page = match draw.pages.iter().find(|p| p.0 == addr && p.1 == n) {
            Some((_, _, Some(page))) => *page,
            Some(_) => return,
            None => {
                draw.pages.push((addr, n, None));
                return;
            }
        };
        let c = match (face, page) {
            (Face::Equipment | Face::Skills, Page::Status)
            | (Face::Done | Face::Active, Page::Journal) => ' ',
            (_, Page::Cells(base)) if cw > 1 => {
                let Some(c) = code(base + (t / ch) * (w as usize / cw) + u / cw) else {
                    return;
                };
                c
            }
            _ => return,
        };
        draw.letters.push(Letter {
            lower,
            rect: [x, y, right - x, bottom - y],
            tint: tint.map(|v| (255. * v).round() as u8),
            face,
            c,
        });
        for p in v {
            p[1][3] = 0.;
        }
    });
}

#[derive(Default)]
pub struct Ink {
    previous: Vec<Letter>,
    latched: bool,
    visible: Vec<Letter>,
    pending: Vec<Letter>,
    cache: Vec<(Vec<Letter>, Screen)>,
}
impl Ink {
    pub fn clear_pages() {
        BATCH.with_borrow_mut(|b| b.pages.clear())
    }
    pub fn begin(&mut self) {
        self.latched = false;
        BATCH.with_borrow_mut(|b| b.letters.clear())
    }
    pub fn submit(&mut self) {
        BATCH.with_borrow_mut(|b| std::mem::swap(&mut b.letters, &mut self.pending))
    }
    // Mido's readback presenter latches a picture for one refresh. The
    // shared device presents the flip immediately. A held picture must
    // catch up on the next refresh even without another guest draw.
    fn picture(&self) -> &[Letter] {
        if self.latched {
            &self.previous
        } else {
            &self.visible
        }
    }
    pub fn has_text(&self) -> bool {
        !self.picture().is_empty()
    }
    pub fn present(&mut self, readback: bool) {
        self.latched = readback;
        std::mem::swap(&mut self.previous, &mut self.visible);
        std::mem::swap(&mut self.visible, &mut self.pending)
    }
    // New sheets draw through the ordinary pack on first use. Identify
    // them by their actual binding, not by the address of a particular save.
    pub fn identify(&self, ram: &[u8]) {
        BATCH.with_borrow_mut(|b| {
            for (address, n, page) in &mut b.pages {
                if page.is_some() {
                    continue;
                }
                let Some(off) = address
                    .checked_mul(8)
                    .and_then(|a| a.checked_sub(FCRAM_PADDR))
                else {
                    continue;
                };
                let Some(data) = ram.get(off as usize..off as usize + *n) else {
                    continue;
                };
                *page = match texture_id(data) {
                    0x54AF1F0A387E6068 => Some(Page::Cells(0)),
                    0xDC69EE9298C7318A => Some(Page::Cells(3 * 45)),
                    0x71B8A0E7F15B6D55 => Some(Page::Cells(4 * 45)),
                    0x3A99A0200212C414 => Some(Page::Cells(6 * 45)),
                    0x1833A7D1B87DB370 => Some(Page::Cells(7 * 45)),
                    0x712DE8DCFF3ACC1F => Some(Page::Cells(8 * 45)),
                    0x8CA527BB1B88AB0B | 0x7DE0C87E1E891D14 => Some(Page::Cells(0)),
                    0x08B99B6BFE46009D => Some(Page::Cells(345)),
                    0x5D4D8EA8E7DC1FE3 => Some(Page::Cells(135)),
                    0x93EF549D7D19D6A6 => Some(Page::Cells(270)),
                    0xD88C7798B5EFA774 => Some(Page::Status),
                    0x914685CC680087B5 => Some(Page::Journal),
                    _ => Some(Page::Other),
                }
            }
        });
    }
    pub fn compose(&mut self, plan: &mut Layout, (ox, oy, k): (f32, f32, f32), between: [bool; 2]) {
        if !self.has_text() || k <= 0. || plan.hold_menu() {
            return;
        }
        let mut n = 0;
        for i in (0..plan.parts.len()).rev() {
            let p = plan.parts[i];
            if p.rim.is_some() || p.order || p.alpha == 0 {
                continue;
            }
            let [sx, sy, sw, sh] = p.source;
            let [dx, dy, dw, dh] = p.dest;
            let (kx, ky) = (dw * k / sw, dh * k / sh);
            let mut run = Vec::new();
            let (mut left, mut top, mut right, mut bottom) =
                (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for (j, mut g) in self.picture().iter().copied().enumerate() {
                if p.lower != g.lower {
                    continue;
                }
                if between[usize::from(p.lower)] && self.previous.len() == self.visible.len() {
                    g = g.between(self.previous[j]);
                }
                let [x, y, w, h] = g.rect;
                if !(sx..sx + sw).contains(&(x + w * 0.5))
                    || !(sy..sy + sh).contains(&(y + h * 0.5))
                {
                    continue;
                }
                let (a, b) = (ox + dx * k + (x - sx) * kx, oy + dy * k + (y - sy) * ky);
                left = left.min(a);
                top = top.min(b);
                right = right.max(a + w * kx);
                bottom = bottom.max(b + h * ky);
                g.rect = [a, b, w * kx, h * ky];
                run.push(g);
            }
            if run.is_empty() {
                continue;
            }
            // Shadows are separate draws at an offset of one or two units.
            // Keep each layer in guest order, including typewriter advances.
            if run.iter().any(|g| {
                g.face == Face::Dialogue || g.face == Face::Speaker || g.face == Face::Large
            }) {
                run.sort_by_key(|g| (g.tint[0] != 0, g.rect[1].to_bits()));
            }
            let l = left.floor().max((ox + dx * k).floor());
            let t = top.floor().max((oy + dy * k).floor());
            let w = (right.ceil().min((ox + (dx + dw) * k).ceil()) - l) as u32;
            let h = (bottom.ceil().min((oy + (dy + dh) * k).ceil()) - t) as u32;
            if w == 0 || h == 0 {
                continue;
            }
            if self.cache.len() == n {
                self.cache.push(Default::default())
            }
            let (prev, screen) = &mut self.cache[n];
            if *prev != run || (screen.1, screen.2) != (w, h) {
                let mut data = vec![0; w as usize * h as usize * 4];
                paint(&mut data, w, h, &run, l, t);
                *screen = (Arc::new(data), w, h);
                *prev = run;
            }
            let index = plan.rims.len();
            plan.rims.push(screen.clone());
            plan.parts.insert(
                i + 1,
                Part {
                    rim: Some(index),
                    lower: p.lower,
                    order: false,
                    source: [0., 0., w as f32, h as f32],
                    dest: [(l - ox) / k, (t - oy) / k, w as f32 / k, h as f32 / k],
                    active: false,
                    alpha: p.alpha,
                },
            );
            n += 1;
        }
        self.cache.truncate(n);
    }
}

use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};

fn face() -> &'static FontRef<'static> {
    use std::sync::OnceLock;
    static FACE: OnceLock<FontRef<'static>> = OnceLock::new();
    FACE.get_or_init(|| {
        FontRef::try_from_slice(include_bytes!("../../assets/NotoSans-SemiBold.ttf")).unwrap()
    })
}

// The native font snaps every origin to an integer. Match each word's
// footprint, but distribute that rounding across the run. Never shift a
// following word, icon, colour change or independent animated glyph.
fn words(mut line: &[Letter], mut render: impl FnMut(&[Letter])) {
    while let Some(first) = line.first() {
        let mut end = 1;
        while let Some(g) = line.get(end) {
            let [x, y, w, h] = line[end - 1].rect;
            let gap = g.rect[0] - x - w;
            if matches!(first.face, Face::Speaker | Face::Dialogue)
                || first.face != g.face
                || first.tint != g.tint
                || g.rect[1] != y
                || g.rect[3] != h
                || gap < -0.01
                || gap > h * 0.135
            {
                break;
            }
            end += 1;
        }
        render(&line[..end]);
        line = &line[end..];
    }
}

fn paint(data: &mut [u8], w: u32, h: u32, run: &[Letter], left: f32, top: f32) {
    let f = face();
    let scaled = f.as_scaled(1000.);
    let cap = scaled
        .outline_glyph(scaled.scaled_glyph('H'))
        .unwrap()
        .px_bounds()
        .height();
    words(run, |word| {
        let first = word[0];
        if matches!(first.face, Face::Equipment | Face::Skills) {
            heading::paint(data, w, &first, left, top);
            return;
        }
        let [x, y, _, height] = first.rect;
        let [x2, _, last, _] = word.last().unwrap().rect;
        let span = x2 + last - x;
        let (ratio, base) = match first.face {
            Face::Small => (8.95 / 14., 11.5 / 14.),
            Face::Large => (10.7 / 20., 14. / 20.),
            Face::Tiny => (6.6 / 11., 8.9 / 11.),
            Face::Dialogue => (11.6 / 21., 15.6 / 21.),
            Face::Speaker => (9.0 / 16., 12. / 16.),
            Face::Done | Face::Active => (9. / 16., 12.5 / 16.),
            _ => unreachable!(),
        };
        let sy = (height * ratio).round().max(1.) / cap;
        let baseline = (y + base * height).round() - top;
        let mut caption = [first; 6];
        let word = match first.face {
            Face::Done | Face::Active => {
                let name = if first.face == Face::Active {
                    "ACTIVE"
                } else {
                    "DONE"
                };
                for (g, ch) in caption.iter_mut().zip(name.chars()) {
                    g.c = ch
                }
                &caption[..name.len()]
            }
            _ => word,
        };
        let advance = |g: &Letter| scaled.h_advance(f.glyph_id(g.c));
        let total = word.iter().map(advance).sum::<f32>();
        let badge = matches!(first.face, Face::Done | Face::Active);
        let (sx, mut cursor) = if matches!(first.face, Face::Dialogue | Face::Speaker) {
            // These cells contain only ink. Fitting the extra bearings
            // would turn i and l into hairlines as dialogue is revealed.
            let Some(outline) = scaled.outline_glyph(scaled.scaled_glyph(first.c)) else {
                return;
            };
            let bounds = outline.px_bounds();
            let fit = (span * 0.90 / bounds.width()).min(sy * 1.1);
            (
                fit,
                x - left + (span - fit * bounds.width()) * 0.5 - fit * bounds.min.x,
            )
        } else {
            let fit = if badge {
                (span * 0.82 / total).min(sy * 0.96)
            } else {
                (span / total).min(sy * 1.13)
            };
            (fit, x - left + (span - fit * total) * 0.5)
        };
        let mut fill = Vec::new();
        for letter in word {
            let at = point(cursor, baseline);
            cursor += advance(letter) * sx;
            let Some(g) = f.outline_glyph(f.glyph_id(letter.c).with_scale_and_position(
                PxScale {
                    x: sx * 1000.,
                    y: sy * 1000.,
                },
                at,
            )) else {
                continue;
            };
            let min = g.px_bounds().min;
            g.draw(|i, j, cov| {
                let x = i as i32 + min.x as i32;
                let y = j as i32 + min.y as i32;
                if x >= 0 && y >= 0 && x < w as i32 && y < h as i32 && cov > 0. {
                    let start = (y as usize * w as usize + x as usize) * 4;
                    if badge {
                        let radius = (height * 0.052).round().max(1.) as i32;
                        for b in (y - radius).max(0)..=(y + radius).min(h as i32 - 1) {
                            for a in (x - radius).max(0)..=(x + radius).min(w as i32 - 1) {
                                let at = (b as usize * w as usize + a as usize) * 4;
                                data[at + 3] =
                                    data[at + 3].max((cov * letter.tint[3] as f32).round() as u8);
                            }
                        }
                        fill.push((start, cov));
                        return;
                    }
                    let mut color = letter.tint;
                    color[3] = (cov * color[3] as f32).round() as u8;
                    data[start..start + 4].copy_from_slice(&color);
                }
            })
        }
        // Composite the fill against the complete dark outline, so the
        // next stem cannot erase the softened edge of the previous one.
        for (start, cov) in fill {
            let weight = cov * first.tint[3] as f32 / data[start + 3].max(1) as f32;
            for c in 0..3 {
                data[start + c] =
                    data[start + c].max((first.tint[c] as f32 * weight).round() as u8);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letter(c: char, x: f32) -> Letter {
        Letter {
            lower: false,
            rect: [x, 10., 8., 14.],
            tint: [11, 56, 90, 255],
            face: Face::Small,
            c,
        }
    }

    #[test]
    fn only_identified_pages_can_hide_guest_letters() {
        let mut r = [0u32; 1024];
        r[REG_TEXTURE0_DIMENSIONS] = (1024 << 16) | 256;
        r[REG_TEXTURE0_FORMAT] = 11;
        let mut quad = [[[0.; 4]; 16]; 4];
        quad[3][0] = [8., 14., 0., 0.];
        for vertex in &mut quad {
            vertex[1] = [1.; 4]
        }
        // First Latin capital on the small Gothic page.
        quad[0][2] = [
            ((315 % 73 * 14 + 1) as f32) / 1024.,
            ((315 / 73 * 15 + 1) as f32) / 256.,
            0.,
            0.,
        ];
        Ink::clear_pages();
        let mut ink = Ink::default();
        ink.begin();
        let original = quad;
        record(false, &r, &mut quad);
        ink.identify(&vec![0; 131072]);
        assert_eq!(quad, original);
        BATCH.with_borrow_mut(|b| b.pages[0].2 = Some(Page::Other));
        record(false, &r, &mut quad);
        assert_eq!(quad, original);
        BATCH.with_borrow_mut(|b| b.pages[0].2 = Some(Page::Cells(0)));
        record(false, &r, &mut quad);
        assert!(quad.iter().all(|p| p[1][3] == 0.));
        ink.submit();
        assert!(!ink.has_text());
        ink.present(false);
        assert_eq!(ink.visible.len(), 1);
        assert_eq!(ink.visible[0].c, 'A');
        Ink::clear_pages();
    }

    #[test]
    fn new_letters_do_not_reposition_a_dialogue_prefix() {
        let mut line = [
            letter('i', 0.),
            letter('m', 8.),
            letter('a', 16.),
            letter('g', 24.),
            letter('e', 32.),
        ];
        let mut groups = vec![];
        words(&line, |s| groups.push(s.len()));
        assert_eq!(groups, [5]);
        for g in &mut line {
            g.face = Face::Dialogue;
        }
        let render = |n: usize| {
            let mut pixels = vec![0; 4 * 44 * 18];
            paint(&mut pixels, 44, 18, &line[..n], 0., 10.);
            pixels
        };
        let first = render(1);
        let last = render(5);
        assert!(first.iter().any(|&x| x > 0));
        for (a, b) in first.chunks_exact(4 * 44).zip(last.chunks_exact(4 * 44)) {
            assert_eq!(&a[..32], &b[..32]);
        }
    }

    #[test]
    fn readback_waits_one_refresh_but_shared_presentation_is_immediate() {
        let a = letter('a', 2.);
        let b = letter('b', 10.);
        let mut ink = Ink {
            visible: vec![a],
            pending: vec![a, b],
            ..Ink::default()
        };
        ink.present(true);
        assert_eq!(ink.picture(), [a]);
        ink.begin();
        assert_eq!(ink.picture(), [a, b]);
        ink.pending.clear();
        ink.present(true);
        assert!(ink.has_text());
        ink.begin();
        assert!(!ink.has_text());
        ink.pending = vec![a];
        ink.present(false);
        assert_eq!(ink.picture(), [a]);
    }

    #[test]
    fn motion_is_local_to_the_same_letter_and_screen() {
        let old = letter('a', 0.);
        let new = letter('a', 20.);
        assert_eq!(new.between(old), letter('a', 10.));
        for g in [
            letter('b', 20.),
            letter('a', 82.),
            Letter { lower: true, ..new },
            Letter {
                tint: [255; 4],
                ..new
            },
        ] {
            assert_eq!(g.between(old), g)
        }
    }

    #[test]
    fn window_pixel_size_invalidates_cached_ink_without_moving_the_control() {
        let mut ink = Ink {
            visible: vec![letter('A', 3.)],
            ..Ink::default()
        };
        let mut draw = |scale| {
            let mut plan = Layout::new(
                &(Arc::new(vec![]), 320, 240),
                false,
                false,
                crate::field::Hud {
                    whiteout: true,
                    ..Default::default()
                },
                false,
            );
            let bounds = plan.parts[0].dest;
            ink.compose(&mut plan, (0., 0., scale), [false; 2]);
            assert_eq!(plan.parts[0].dest, bounds);
            assert!(!plan.parts[1].active);
            assert_eq!(plan.parts[1].dest, [3., 10., 8., 14.]);
            plan.rims.pop().unwrap()
        };
        let small = draw(3.);
        assert!(Arc::ptr_eq(&draw(3.).0, &small.0));
        let large = draw(9.);
        assert_eq!((large.1, large.2), (small.1 * 3, small.2 * 3));
        assert!(large.0.chunks_exact(4).any(|p| p[3] > 128));
    }
}
