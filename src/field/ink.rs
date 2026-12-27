//! Keep the small Gothic runs out of the low-resolution LCD pass. The title
//! still chooses each glyph, its origin, colour and clip. Draw each run
//! immediately above its LCD slice, below the next window in the stack.
mod captions;
mod heading;
mod lettering;
mod status;
mod tiles;
use super::Vertex;
use crate::view::{Layout, Part};
use std::{cell::RefCell, sync::Arc};
use zakuro_common::memory_map::FCRAM_PADDR;
use zakuro_core::Screen;
use zakuro_gpu::{pack::texture_id, registers::*};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Letter {
    lower: bool,
    rect: [f32; 4],
    tint: [u8; 4],
    face: Face,
    c: char,
}
impl Letter {
    fn is_answer(&self) -> bool {
        matches!(
            self.face,
            Face::Choice | Face::Label(status::Label { text: "SELECT", .. })
        )
    }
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
    Choice,
    Tiny,
    Dialogue,
    Speaker,
    Equipment,
    Skills,
    Active,
    Done,
    Label(status::Label),
    Caption,
    Digit,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    Cells(usize),
    Status,
    Journal,
    Briefing,
    Tab,
    Commands,
    Results,
    Gauge,
    Moon,
    Target,
    Fusion,
    Visor,
    Config,
    SourceSkill,
    TargetList,
    Digits(usize),
    Other,
}
#[derive(Default)]
struct Batch {
    letters: Vec<Letter>,
    pages: Vec<(u32, usize, Option<Page>)>,
    tiles: Vec<tiles::Source>,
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
    record_at(lower, r, v, false);
}
pub(super) fn record_at(lower: bool, r: &[u32], v: &mut [Vertex], inherited: bool) {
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
    let cell = {
        let du = (v[3][2][0] - v[0][2][0]) * w as f32;
        let dt = (v[3][2][1] - v[0][2][1]) * h as f32;
        [u, t, du.round() as usize, dt.round() as usize]
    };
    use status::Plate::{Outlined, Plain, Tab};
    let label = |text, plate, width, height, shift| {
        (
            Face::Label(status::Label {
                text,
                plate,
                width,
                height,
                shift,
            }),
            1,
            1,
        )
    };
    let (mut face, cw, ch) = match (w, h, r[REG_TEXTURE0_FORMAT]) {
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
        (256, 256, 0) if !lower && cell == [0, 130, 60, 14] => (Face::Caption, 1, 1),
        (256, 256, 0) if !lower => {
            let Some(label) = status::label(cell) else {
                return;
            };
            (Face::Label(label), 1, 1)
        }
        (64, 32, 5) if matches!(cell, [_, _, 7 | 8, 12] | [_, _, 5, 8]) => (Face::Digit, 1, 1),
        (128, 64, 5) | (128, 128, 4 | 5) | (256, 128, 5) => (Face::Caption, 1, 1),
        (512, 256, 0) if lower && cell == [475, 31, 36, 16] => (Face::Caption, 1, 1),
        (256, 256, 5) if lower && cell == [27, 243, 12, 12] && x == 162. && y == 224. => {
            (Face::Caption, 1, 1)
        }
        (256, 256, 5)
            if lower
                && matches!(
                    cell,
                    [0, 5 | 25, 36, 10]
                        | [0, 246, 54, 10]
                        | [72, 0 | 84, 36, 12]
                        | [144, 0, 36, 12]
                        | [112, 236, 14, 10]
                ) =>
        {
            (Face::Caption, 1, 1)
        }
        (512, 256, 0) if !lower => match cell {
            [453, 223, 14, 14] | [465, 1, 46, 14] | [477, 17, 34, 12] => (Face::Caption, 1, 1),
            [372, 225, 40, 14] => label("Client", Plain, 0.87, 0.64, -0.03),
            [412, 225, 40, 14] => label("Offer", Plain, 0.78, 0.64, -0.075),
            _ => return,
        },
        (256, 256, 5) if lower && cell == [156, 110, 100, 10] => {
            label("MAIN MISSION", Plain, 0.89, 0.8, 0.)
        }
        (256, 256, 5) if lower && cell == [156, 120, 100, 10] => {
            label("EXTRA MISSION", Plain, 0.94, 0.8, 0.)
        }
        (256, 256, 5) if lower && cell == [36, 84, 36, 12] => label("MAIN", Tab, 0.80, 0.68, 0.02),
        (256, 256, 5) if lower && cell == [0, 72, 36, 12] => label("EXTRA", Tab, 0.87, 0.68, 0.02),
        (512, 256, 4) if lower => {
            let (text, width) = match cell {
                [385, 224, 42, 28] => ("Combat", 0.92),
                [428, 0, 42, 28] => ("Talk", 0.54),
                [428, 28, 42, 28] => ("Retreat", 0.92),
                [385, 196, 42, 28] => ("Config", 0.85),
                [256, 0, 42, 28] => ("Skill", 0.56),
                [256, 28, 42, 28] => ("Item", 0.60),
                [428, 84, 42, 28] => ("Change", 0.94),
                [428, 140, 42, 28] => ("Defend", 0.93),
                [428, 56, 42, 28] => ("Cmdr. Skill", 0.99),
                _ => return,
            };
            label(text, Outlined, width, 0.305, -0.015)
        }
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
            4 | 5 => w * h * 2,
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
        let mut color = tint.map(|v| (255. * v).round() as u8);
        let c = match (face, page) {
            (Face::Caption, _) => {
                let Some(label) = captions::read(page, cell, lower, &mut color) else {
                    return;
                };
                if let status::Plate::Tile(id, _) = label.plate {
                    if !draw.tiles.iter().any(|s| s.page == id) {
                        return;
                    }
                }
                if label.text == "ANALYZE Lv UP!" {
                    // This replaces the blue text at the same anchor, not
                    // the progress bar, its value, or the adjacent member.
                    draw.letters.retain(|g| {
                        !(g.lower == lower
                            && g.rect[..2] == [x, y]
                            && matches!(
                                g.face,
                                Face::Label(status::Label {
                                    text: "ANALYZE Lv" | "ANALYZE Lv UP!",
                                    ..
                                })
                            ))
                    });
                }
                face = Face::Label(label);
                ' '
            }
            (Face::Digit, Page::Digits(step)) => {
                let Some(c) = status::digit(cell, step) else {
                    return;
                };
                c
            }
            (Face::Equipment | Face::Skills | Face::Label(_), Page::Status)
            | (Face::Label(_), Page::Journal | Page::Commands | Page::Tab | Page::Briefing)
            | (Face::Done | Face::Active, Page::Journal) => ' ',
            (_, Page::Cells(base)) if cw > 1 => {
                let Some(c) = code(base + (t / ch) * (w as usize / cw) + u / cw) else {
                    return;
                };
                c
            }
            _ => return,
        };

        if lower && face == Face::Large && color[..3] == [8, 41, 82] {
            color[..3].copy_from_slice(&[223, 242, 253]);
        }
        if lower && face == Face::Large && (v[0][0][2] * 256.).round() == 35. {
            face = Face::Choice;
        }
        // List focus raises the current plate over its neighbours. The
        // guest draws those rows first. Move only their ink, never the hit
        // area, icon, or the selected source used by the order snapshot.
        // The two inheritance columns have independent selection bars.
        // Leave two clear texels between the amount and its MP unit.
        let offset = if inherited && face == Face::Digit && y >= 80. {
            -2.5
        } else {
            0.
        };
        if inherited
            && face == Face::Small
            && matches!(x, 22. | 176. | 208.)
            && (y - 79.) % 18. == 0.
        {
            for g in draw
                .letters
                .iter_mut()
                .filter(|g| g.lower && g.face == Face::Small && (g.rect[0] < 154.) == (x < 154.))
            {
                if g.rect[1] == y - 16. {
                    g.rect[1] -= 1.55;
                }
                if g.rect[1] == y + 20. {
                    g.rect[1] += 1.;
                }
            }
        }
        let focus = match face {
            Face::Label(status::Label {
                plate: status::Plate::Arrow(false),
                ..
            }) => Some(y),
            Face::Large if lower && matches!(x, 26. | 28. | 34. | 56.) && (y - 23.) % 18. == 0. => {
                Some(y + 2.)
            }
            _ => None,
        };
        if let Some(focus) = focus {
            for g in draw.letters.iter_mut().filter(|g| g.lower) {
                let d = g.rect[1] - focus;
                match g.face {
                    Face::Small if d == -16. => g.rect[1] -= 1.55,
                    Face::Small if d == 20. => g.rect[1] += 1.,
                    Face::Digit if d == -15. && g.rect[0] >= 260. => g.rect[1] -= 1.5,
                    Face::Label(status::Label { text: "MP", .. }) if d == -10. => g.rect[1] -= 1.5,
                    _ => {}
                }
            }
        }
        // This tile contains two stacked captions, not a single narrow word.
        if matches!(page, Page::Commands) && cell == [428, 56, 42, 28] {
            for (i, (text, width)) in [("Cmdr.", 0.79), ("Skill", 0.57)].into_iter().enumerate() {
                let h = (bottom - y) / 2.;
                draw.letters.push(Letter {
                    lower,
                    rect: [x, y + i as f32 * h, right - x, h],
                    tint: color,
                    face: label(text, Outlined, width, 0.65, (width - 0.96) * 0.5).0,
                    c,
                });
            }
        } else {
            draw.letters.push(Letter {
                lower,
                rect: [x + offset, y, right - x, bottom - y],
                tint: color,
                face,
                c,
            });
        }
        // The live tab is also the original physical R key. Its plate
        // is painted opaquely at composition time; leave the hit cue intact.
        if matches!(page, Page::Tab) || (matches!(page, Page::Results) && cell == [39, 64, 28, 7]) {
            return;
        }
        for p in v {
            p[1][3] = 0.;
        }
    });
}

// The guest draws the dialogue shade after the status sheet. Attenuate
// only glyphs behind it, before recording the text of the dialogue itself.
pub(super) fn shade_status(top: f32, alpha: f32) {
    BATCH.with_borrow_mut(|draw| {
        for letter in &mut draw.letters {
            if matches!(
                letter.face,
                Face::Digit | Face::Label(_) | Face::Small | Face::Skills | Face::Equipment
            ) && !letter.lower
            {
                let [_, y, _, height] = letter.rect;
                let overlap = ((y + height - top) / height).clamp(0., 1.);
                letter.tint[3] = (letter.tint[3] as f32 * (1. - alpha * overlap)).round() as u8;
            }
        }
    });
}

// A queued order is a separate texture. Its guest glyphs must come
// from the very same frame as its portrait, icon and cost.
#[derive(Default)]
pub(crate) struct Strips {
    pub live: Arc<[Letter]>,
    pub held: Option<Arc<[Letter]>>,
    queued: Vec<Letter>,
}
impl Strips {
    pub fn empty(&self) -> bool {
        self.queued.is_empty() && self.held.is_none()
    }
    pub fn member(&mut self, letters: &[Letter], actor: usize, row: usize) {
        for mut g in letters.iter().copied() {
            let x = g.rect[0] - 80. * actor as f32;
            if g.face == Face::Tiny && g.rect[1] == 15. && (0. ..80.).contains(&x) {
                g.rect[0] = 45. + x;
                g.rect[1] = 24. * row as f32 + 0.4;
                g.rect[3] = 12.;
                self.queued.push(g);
            }
        }
    }
    pub fn command(&mut self, letters: &[Letter], row: usize, [x, y]: [usize; 2]) -> Option<f32> {
        let mut end: Option<f32> = None;
        for mut g in letters.iter().copied() {
            let [a, b, w, h] = g.rect;
            if !matches!(g.face, Face::Small | Face::Large)
                || !(x as f32 + 15. ..x as f32 + 164.).contains(&a)
                || (b + h * 0.5 - y as f32 - 10.).abs() > 4.
            {
                continue;
            }
            // Raised ally choices are set in a wider font. Retain the
            // original icon and fit that run to the attack row's em size.
            let k = if g.face == Face::Large { 0.84 } else { 1. };
            let offset = 19. + (a - x as f32 - 19.) * k;
            let w = w * k;
            end = Some(end.unwrap_or(0.).max(offset + w));
            // Target selection and ally spells use different list sizes and
            // colours. Once committed both use the same compact command row.
            g.face = Face::Small;
            g.tint = [255; 4];
            g.rect = [124. + offset, 24. * row as f32 + 4.5, w, 15.];
            self.queued.push(g);
        }
        end
    }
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
    pub fn remember(&self, plan: &mut Layout) {
        if matches!(plan.page, "battle" | "target" | "choice") {
            plan.order_text.live = self.picture().iter().copied().filter(|g| g.lower).collect();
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
            let Batch { pages, tiles, .. } = b;
            for (address, n, page) in pages {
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
                    0xA8592804C8324BA5 => Some(Page::Briefing),
                    0xDB29DBBCC139A7E5 => Some(Page::Tab),
                    0x90B9E689A9E6B1FD => Some(Page::Commands),
                    0x8EDD50CD48880385 => Some(Page::Digits(5)),
                    0xF5247810CD4022F5 => Some(Page::Digits(7)),
                    0x034A727CBA60AE0C => Some(Page::Digits(8)),
                    0xD88C7798B5EFA774 => Some(Page::Status),
                    0x914685CC680087B5 => Some(Page::Journal),
                    0xFA6AF98FF2C215C1 => Some(Page::SourceSkill),
                    0x180F69D193EE65CC => Some(Page::TargetList),
                    0xDD4B658C422B23CE => Some(Page::Results),
                    0xC50A1438C9FBEE91 => Some(Page::Target),
                    0xFF2D2DC05AF9E7A0 => Some(Page::Gauge),
                    0x9CA79EB11CF748B2 => Some(Page::Moon),
                    0xC808969B1DF28577 => Some(Page::Config),
                    0x9E96BFA6C0084649 => Some(Page::Fusion),
                    0xB9F5BA685953F223 => Some(Page::Visor),
                    _ => Some(Page::Other),
                };
                if let Some(p) = *page {
                    tiles::remember(tiles, p, data);
                }
            }
        });
    }
    pub fn compose(&mut self, plan: &mut Layout, (ox, oy, k): (f32, f32, f32), between: [bool; 2]) {
        if (!self.has_text() && plan.order_text.empty()) || k <= 0. || plan.hold_menu() {
            return;
        }
        let mut n = 0;
        for i in (0..plan.parts.len()).rev() {
            let p = plan.parts[i];
            if p.rim.is_some() || p.alpha == 0 {
                continue;
            }
            let [sx, sy, sw, sh] = p.source;
            let [dx, dy, dw, dh] = p.dest;
            let (kx, ky) = (dw * k / sw, dh * k / sh);
            let mut run = Vec::new();
            let (mut left, mut top, mut right, mut bottom) =
                (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            let snapshot = if p.order {
                Some(plan.order_text.queued.as_slice())
            } else if p.lower {
                plan.order_text.held.as_deref()
            } else {
                None
            };
            // The choice panel covers an active menu. Like the LCD crop,
            // composite only the ring and answers inside that panel.
            let answers = p.lower
                && !p.order
                && plan.choices.is_some_and(|rows| {
                    sy == (rows.first - 19) as f32 && sh == (rows.last - rows.first + 38) as f32
                });
            for (j, mut g) in snapshot
                .unwrap_or_else(|| self.picture())
                .iter()
                .copied()
                .enumerate()
            {
                if p.lower != g.lower || (answers && !g.is_answer()) {
                    continue;
                }
                if snapshot.is_none()
                    && between[usize::from(p.lower)]
                    && self.previous.len() == self.visible.len()
                {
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
                let reveal = if matches!(g.face, Face::Speaker | Face::Dialogue) {
                    h * ky * 0.25
                } else {
                    0.
                };
                right = right.max(a + w * kx + reveal);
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
                run.sort_by_key(|g| {
                    (
                        matches!(g.face, Face::Dialogue | Face::Speaker),
                        g.tint[0] != 0,
                        g.rect[1].to_bits(),
                    )
                });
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
                    ink: true,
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
            if matches!(
                first.face,
                Face::Speaker | Face::Dialogue | Face::Digit | Face::Label(_)
            ) || first.face != g.face
                || first.tint != g.tint
                || g.rect[1] != y
                || g.rect[3] != h
                || gap < -0.01
                || gap
                    > h * if first.face == Face::Tiny {
                        0.19
                    } else {
                        0.135
                    }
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
    // Dialogue is revealed one glyph at a time. Accumulate advances only
    // within an existing word and re-anchor after guest spaces or effects.
    // No lookahead: revealing the next letter cannot move earlier ones.
    let mut pen: Option<(Letter, f32, f32)> = None;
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
            Face::Digit => {
                let ratio = if first.rect[2] > height * 0.625 {
                    0.79
                } else {
                    0.69
                };
                (ratio, 0.5 + ratio * 0.5)
            }
            Face::Label(label) => {
                if let status::Plate::Affinity(i) = label.plate {
                    tiles::Source::affinities().paint(
                        data,
                        w,
                        &first,
                        [left, top],
                        [15 * i, 0, 15, 15],
                    );
                    return;
                }
                if let status::Plate::Tile(page, cell) = label.plate {
                    BATCH.with_borrow(|b| {
                        if let Some(src) = b.tiles.iter().find(|s| s.page == page) {
                            src.paint(data, w, &first, [left, top], cell);
                        }
                    });
                    return;
                }
                if matches!(label.plate, status::Plate::Button(_))
                    || label.plate == status::Plate::Tab && label.text == "RESET"
                {
                    label
                        .plate
                        .draw(data, w, [x - left, y - top, span, height], first.tint);
                    if label.plate != status::Plate::Tab {
                        return;
                    }
                }
                if lettering::paint(data, w, &first, left, top, label) {
                    return;
                }
                label
                    .plate
                    .draw(data, w, [x - left, y - top, span, height], first.tint);
                (label.height, 0.5 + label.height * 0.5)
            }
            Face::Small => (8.95 / 14., 11.5 / 14.),
            Face::Large | Face::Choice => (10.7 / 20., 14. / 20.),
            Face::Tiny => (6.6 / 11., 8.9 / 11.),
            Face::Dialogue => (11.6 / 21., 15.6 / 21.),
            Face::Speaker => (9.0 / 16., 12. / 16.),
            Face::Done | Face::Active => (9. / 16., 12.5 / 16.),
            _ => unreachable!(),
        };
        let sy = (height * ratio).round().max(1.) / cap;
        let baseline = (y + base * height).round() - top;
        let mut caption = [first; 16];
        let name = match first.face {
            Face::Done => "DONE",
            Face::Active => "ACTIVE",
            Face::Label(label) => label.text,
            _ => "",
        };
        let word = if name.is_empty() {
            word
        } else {
            for (g, c) in caption.iter_mut().zip(name.chars()) {
                g.c = c
            }
            &caption[..name.chars().count()]
        };
        let advance = |g: &Letter| scaled.h_advance(f.glyph_id(g.c));
        let total = word.iter().map(advance).sum::<f32>();
        let badge = matches!(
            first.face,
            Face::Done
                | Face::Active
                | Face::Label(status::Label {
                    plate: status::Plate::Outlined,
                    ..
                })
        );
        let (sx, mut cursor) = if let Face::Label(label) = first.face {
            let fit = (span * label.width / total).min(sy * 1.20);
            (
                fit,
                x - left + (span - fit * total) * 0.5 + span * label.shift,
            )
        } else if word.len() == 1 && first.face != Face::Digit && first.c.is_ascii_digit() {
            let fit = (span / total).clamp(sy * 0.89, sy * 1.08);
            (fit, x - left + (span - fit * total) * 0.5)
        } else if matches!(first.face, Face::Dialogue | Face::Speaker) {
            // These cells contain only ink. Fitting the extra bearings
            // would turn i and l into hairlines as dialogue is revealed.
            let Some(outline) = scaled.outline_glyph(scaled.scaled_glyph(first.c)) else {
                return;
            };
            let bounds = outline.px_bounds();
            let fit = sy
                * if first.face == Face::Speaker {
                    1.02
                } else {
                    0.905
                };
            let bearing = fit * bounds.min.x;
            let start = x - left + (span - fit * bounds.width()) * 0.5 - bearing;
            let mut at = start;
            if let Some((prev, next, ink_edge)) = pen {
                let gap = x - prev.rect[0] - prev.rect[2];
                if first.face == prev.face
                    && prev.rect[1] == y
                    && prev.rect[3] == height
                    && gap >= -0.01
                    && gap < height * 0.45
                {
                    // Use font advances inside words. An apostrophe or a
                    // pair of narrow stems must not be spaced as full cells.
                    // Correct drift at each real space, allowing for the
                    // trailing side bearing of punctuation.
                    let space = gap >= height * 0.18;
                    let kern = scaled.kern(f.glyph_id(prev.c), f.glyph_id(first.c)) * fit;
                    let drift = height * 0.198;
                    let edge = ink_edge - bearing;
                    at = if space {
                        edge + height * 0.25
                    } else {
                        (next + kern).clamp(edge + height * 0.036, edge + height * 0.093)
                    }
                    .clamp(start - drift, start + drift)
                    .max(edge + height * 0.028);
                    // Respect explicit padding on wide cells. For normal
                    // proportional type the ink edge, not the edge of the
                    // bitmap cell, separates two letters inside a word.
                    if gap < 0.01 && prev.rect[2] - advance(&prev) * fit > drift {
                        at = at.max((prev.rect[0] + prev.rect[2] - left).ceil() - bearing);
                    }
                }
            }
            pen = Some((first, at + advance(&first) * fit, at + fit * bounds.max.x));
            (fit, at)
        } else {
            let fit = if badge {
                (span * 0.82 / total).min(sy * 0.96)
            } else {
                (span / total).min(sy * 1.13)
            };
            (fit, x - left + (span - fit * total) * 0.5)
        };
        let mut fill = Vec::new();
        for mut letter in word.iter().copied() {
            if matches!(
                letter.face,
                Face::Label(status::Label {
                    plate: status::Plate::Arrow(_),
                    ..
                })
            ) {
                letter.tint[..3].copy_from_slice(&[6, 28, 57]);
            }
            let at = point(cursor, baseline);
            cursor += advance(&letter) * sx;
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
            if matches!(
                letter.face,
                Face::Label(status::Label {
                    plate: status::Plate::Attribute,
                    ..
                })
            ) {
                let offset = (height / 16.).round().max(1.) as i32;
                g.draw(|i, j, cov| {
                    let x = i as i32 + min.x as i32 + offset;
                    let y = j as i32 + min.y as i32 + offset;
                    if (0..w as i32).contains(&x) && (0..h as i32).contains(&y) {
                        let start = (y as usize * w as usize + x as usize) * 4;
                        for c in &mut data[start..start + 3] {
                            *c = (*c as f32 * (1. - cov * 0.75)).round() as u8;
                        }
                    }
                });
            }
            g.draw(|i, j, cov| {
                let x = i as i32 + min.x as i32;
                let y = j as i32 + min.y as i32;
                if x >= 0 && y >= 0 && x < w as i32 && y < h as i32 && cov > 0. {
                    let start = (y as usize * w as usize + x as usize) * 4;
                    if badge {
                        let radius = (height * ratio * 0.067).round().max(1.) as i32;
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
                    if matches!(letter.face, Face::Label(_)) && data[start + 3] != 0 {
                        // An antialiased stroke over a solid backing must
                        // not punch a translucent hole in the plate.
                        for c in 0..3 {
                            let old = data[start + c] as f32;
                            data[start + c] =
                                (old + cov * (letter.tint[c] as f32 - old)).round() as u8;
                        }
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
    fn status_values_stay_behind_the_analysis_message() {
        let value = Letter {
            face: Face::Digit,
            tint: [255; 4],
            rect: [44., 180., 7., 12.],
            ..letter('8', 44.)
        };
        let hp = Letter {
            rect: [44., 50., 7., 12.],
            ..value
        };
        let mut ink = Ink::default();
        ink.begin();
        BATCH.with_borrow_mut(|draw| draw.letters.extend([hp, value]));
        shade_status(166., 0.8);
        ink.submit();
        ink.present(false);
        assert_eq!(ink.visible[0], hp);
        assert_eq!(ink.visible[1].tint[3], 51);
    }

    #[test]
    fn neutral_affinity_is_centred_in_its_own_chip() {
        let label = status::label([226, 99, 15, 15]).unwrap();
        let g = Letter {
            face: Face::Label(label),
            tint: [255; 4],
            rect: [0., 0., 45., 45.],
            ..letter(' ', 0.)
        };
        let mut data = vec![0; 45 * 45 * 4];
        paint(&mut data, 45, 45, &[g], 0., 0.);
        let pixels: Vec<_> = data
            .chunks_exact(4)
            .enumerate()
            .filter_map(|(i, p)| (p[3] > 128).then_some(i % 45))
            .collect();
        let midpoint = pixels.iter().min().unwrap() + pixels.iter().max().unwrap();
        assert!(midpoint.abs_diff(44) <= 2);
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
    fn confirmation_uses_one_roster_slot_and_one_command_row() {
        let mut strips = Strips::default();
        let card = |x| Letter {
            lower: true,
            face: Face::Tiny,
            rect: [x, 15., 6., 11.],
            ..letter('P', x)
        };
        let ally = Letter {
            lower: true,
            face: Face::Large,
            rect: [56., 149., 9., 20.],
            ..letter('T', 56.)
        };
        let prev = Letter {
            rect: [62., 135., 8., 14.],
            face: Face::Small,
            ..ally
        };
        let snapshot = [card(14.), card(94.), card(174.), prev, ally];
        strips.member(&snapshot, 1, 2);
        assert_eq!(strips.queued.len(), 1);
        assert_eq!(strips.queued[0].rect, [59., 48.4, 6., 12.]);
        assert!(strips.command(&snapshot, 2, [38, 148]).is_some());
        assert_eq!(strips.queued.len(), 2);
        let command = strips.queued[1];
        assert_eq!(command.face, Face::Small);
        assert_eq!(command.tint, [255; 4]);
        assert_eq!(command.rect[1], 52.5);
        assert!(command.rect[0] > 141. && command.rect[2] < 8.);
    }

    #[test]
    fn a_choice_over_config_has_no_text_from_the_settings_behind_it() {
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
        plan.choices = Some(crate::view::ChoiceRows {
            first: 83,
            focus: 83,
            last: 103,
        });
        plan.parts[0].lower = true;
        plan.parts[0].source = [0., 64., 144., 58.];
        plan.parts[0].dest = [6., 51., 144., 58.];
        plan.parts[0].active = true;
        let label = |face, c| Letter {
            lower: true,
            face,
            rect: [51., 74., 9., 20.],
            ..letter(c, 51.)
        };
        let mut ink = Ink {
            visible: vec![
                label(Face::Small, 'V'),
                label(Face::Large, 'D'),
                label(Face::Choice, 'Y'),
            ],
            ..Ink::default()
        };
        ink.compose(&mut plan, (0., 0., 3.), [false; 2]);
        // Clicking on Y has the same effect as clicking the plate.
        assert_eq!(plan.touch(61., 70.), Some((55, 83)));
        plan.parts[0].active = false;
        assert_eq!(plan.touch(61., 70.), None);
        assert_eq!(ink.cache[0].0.iter().map(|g| g.c).collect::<String>(), "Y");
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
