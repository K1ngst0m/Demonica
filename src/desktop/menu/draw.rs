//! Use the cartridge's scanlines, message backdrop and selection diamonds.
//! Text is drawn at the window's logical resolution. No game assets are bundled.
use super::{Line, Result};
use ab_glyph::{point, Font, FontRef, ScaleFont};
use zakuro_fs::Title;
use zakuro_gpu::texture::{sample_texel, TextureFormat};
pub const W: usize = 1200;
pub const H: usize = 720;
const Y: usize = 75;
const LIST_HEIGHT: usize = H - Y - 86;
pub(super) fn step(visible: usize) -> usize {
    // Keep short dialogs at their original size and fit the whole root menu.
    (LIST_HEIGHT / visible.max(1)).min(33)
}
pub(super) fn first_row(visible: usize) -> usize {
    Y + super::VISIBLE.saturating_sub(visible) * step(visible) / 2
}
const WHITE: u32 = 0xf0f7ff;
const BLUE: u32 = 0x64d9ff;
const CYAN: u32 = 0x7dffed;
const GOLD: u32 = 0xffec74;
fn sheet(game: &Title, name: &str, compressed: bool) -> Option<Vec<u8>> {
    let entry = game.romfs.as_ref()?.lookup(name).ok()?;
    if entry.data_size > 1024 * 1024 {
        return None;
    }
    let bytes = game.read_romfs(&entry, 0, entry.data_size as usize)?;
    let data = if compressed {
        mido::art::decompress(bytes)?
    } else {
        bytes.to_vec()
    };
    let word = |i| u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
    if data.len() != 128 + 512 * 256 * 4
        || !data.starts_with(b"STEX")
        || word(12) != 512
        || word(16) != 256
        || word(20) != 0x1401
        || word(24) != 0x6752
        || word(32) != 128
    {
        return None;
    }
    Some(data)
}

#[derive(Clone)]
struct Fonts([FontRef<'static>; 3]);
impl Fonts {
    fn new() -> Result<Self> {
        Ok(Self([
            FontRef::try_from_slice(include_bytes!("../../../assets/NotoSans-SemiBold.ttf"))?,
            FontRef::try_from_slice(include_bytes!("../../../engine/vendor/menu-font.ttf"))?,
            FontRef::try_from_slice(include_bytes!("../../../assets/DemonicaMenu.ttf"))?,
        ]))
    }
    fn font(&self, ch: char) -> &FontRef<'static> {
        self.0
            .iter()
            .find(|f| f.glyph_id(ch).0 != 0)
            .unwrap_or(&self.0[0])
    }
    fn advance(&self, ch: char, size: f32) -> f32 {
        let f = self.font(ch).as_scaled(size);
        f.h_advance(f.glyph_id(ch))
    }
    fn width(&self, s: &str, size: f32) -> usize {
        s.chars().map(|c| self.advance(c, size)).sum::<f32>().ceil() as usize
    }
    // Latin words stay together. A Japanese or Chinese line need not contain spaces.
    fn lines<'a>(&self, text: &'a str) -> (&'a str, &'a str) {
        let mut width = 0.;
        let mut last = 0;
        for (pos, c) in text.char_indices() {
            if pos > 0 && (c.is_whitespace() || (c >= '\u{3000}' && !"、。，！？）".contains(c)))
            {
                last = pos;
            }
            width += self.advance(c, 28.);
            if width > 1008. {
                let (a, b) = text.split_at(if last == 0 { pos } else { last });
                return (a.trim_end(), b.trim_start());
            }
        }
        (text, "")
    }
}
pub(super) struct Paint {
    fonts: Fonts,
    base: Vec<u8>,
    parent: Vec<u8>,
    pixels: Vec<u8>,
    window: Option<Vec<u8>>,
}
impl Paint {
    pub fn new(game: Option<&Title>) -> Result<Self> {
        let mut p = Self {
            fonts: Fonts::new()?,
            base: vec![],
            parent: vec![],
            pixels: vec![0; W * H * 4],
            window: game.and_then(|game| sheet(game, "Tex/stex/M_window/m_window001.cmp", true)),
        };
        p.rect(0, 0, W, H, 0x0b1f3b);
        if let Some(bg) =
            game.and_then(|game| sheet(game, "Tex/stex/System/Bg/ig_dlc_bg01.stex", false))
        {
            p.blit(&bg, 0, 0, 400, 240, 0, 0);
        }
        // A file drop or a load failure can open a dialog before System
        // Config has ever drawn. Use the same centered rows as hit testing.
        p.parent.clone_from(&p.pixels);
        p.rect(0, 0, W, 59, 0x122e50);
        p.rect(0, 59, W, 4, 0x398ff0);
        p.rect(0, 63, W, 1, BLUE);
        p.base = p.pixels.clone();
        Ok(p)
    }
    fn rect(&mut self, x: usize, y: usize, w: usize, h: usize, c: u32) {
        for line in self.pixels.chunks_exact_mut(4 * W).skip(y).take(h) {
            for px in line[4 * x..4 * (x + w)].chunks_exact_mut(4) {
                px.copy_from_slice(&(c << 8 | 255).to_be_bytes());
            }
        }
    }
    fn over(&mut self, x: usize, y: usize, c: [u8; 4]) {
        if x >= W || y >= H {
            return;
        }
        let at = (y * W + x) * 4;
        let a = u32::from(c[3]);
        for (out, b) in self.pixels[at..at + 3].iter_mut().zip(c) {
            *out = ((u32::from(b) * a + u32::from(*out) * (255 - a) + 127) / 255) as u8;
        }
    }
    fn blit(&mut self, data: &[u8], sx: usize, sy: usize, w: usize, h: usize, x: usize, y: usize) {
        for iy in 0..h {
            for ix in 0..w {
                let c = sample_texel(
                    &data[128..],
                    TextureFormat::Rgba8,
                    512,
                    (sx + ix) as u32,
                    (sy + iy) as u32,
                );
                for j in 0..3 {
                    for i in 0..3 {
                        self.over(x + ix * 3 + i, y + iy * 3 + j, c);
                    }
                }
            }
        }
    }
    fn text(&mut self, x: usize, baseline: usize, width: usize, s: &str, size: f32, c: u32) {
        let fonts = self.fonts.clone();
        let mut at = x as f32;
        let right = (x + width) as f32;
        let clipped = self.fonts.width(s, size) > width;
        let mut color = (c << 8 | 255).to_be_bytes();
        for ch in s.chars() {
            let adv = fonts.advance(ch, size);
            let stop = clipped && at + adv + fonts.advance('…', size) > right;
            let symbol = if stop { '…' } else { ch };
            let f = fonts.font(symbol).as_scaled(size);
            let mut g = f.scaled_glyph(symbol);
            g.position = point(at, baseline as f32);
            if let Some(out) = f.outline_glyph(g) {
                let b = out.px_bounds();
                out.draw(|i, j, a| {
                    color[3] = (255. * a).round() as u8;
                    self.over(
                        b.min.x as usize + i as usize,
                        b.min.y as usize + j as usize,
                        color,
                    );
                });
            }
            if stop {
                break;
            }
            at += adv;
        }
    }
    fn pointer(&mut self, x: usize, y: usize, right: bool, color: u32) {
        for i in 0usize..21 {
            let d = i.abs_diff(10usize);
            self.rect(x + if right { 10 - d } else { d }, y + i, 5, 1, color);
        }
    }
    pub(super) fn draw(
        &mut self,
        lang: &super::language::Language,
        title: &str,
        status: &str,
        rows: &[Line],
        selected: usize,
        help: &str,
    ) -> &[u8] {
        self.pixels.copy_from_slice(&self.base);
        if title == super::controls::TITLE {
            self.text(
                72,
                41,
                460,
                &format!("{}    {}", lang.text(title), status),
                36.,
                BLUE,
            );
            self.text(550, 41, 280, &lang.text(mido::i18n::KEYBOARD), 31., CYAN);
            self.text(856, 41, 280, &lang.text(mido::i18n::CONTROLLER), 31., CYAN);
        } else {
            self.text(72, 41, 576, &lang.text(title), 40., BLUE);
            self.text(
                W - 72 - self.fonts.width(status, 29.).min(472),
                39,
                472,
                status,
                29.,
                CYAN,
            );
        }
        let step = step(rows.len());
        for (i, line) in rows.iter().enumerate() {
            let y = Y + i * step;
            let active = i == selected;
            let slider = (title == "SYSTEM CONFIG" && super::ROWS[i].slider())
                || (title == super::controls::TITLE
                    && matches!(line, Line::Setting(_, v, _) if !v.is_empty()));
            if active {
                for dy in 0usize..step - 1 {
                    let cut = 17usize.saturating_sub(dy);
                    let end = dy.saturating_sub(step - 19);
                    self.rect(61 + cut, y + dy, 1078 - cut - end, 1, 0x62ecff);
                    if (3..step - 4).contains(&dy) {
                        self.rect(64 + cut, y + dy, 1072 - cut - end, 1, 0x000000);
                    }
                }
                if let Some(panel) = self.window.take() {
                    if title != super::controls::TITLE {
                        self.blit(&panel, 386, 131, 72, 11, 568, y + 1);
                    }
                    self.window = Some(panel);
                }
                self.pointer(81, y + 10, true, CYAN);
            } else {
                self.rect(
                    72,
                    y + 2,
                    W - 144,
                    step - 5,
                    if i % 2 == 0 { 0x15385c } else { 0x122f50 },
                );
            }
            // Keep descenders clear of the bevel on the focused row.
            let label = (step + 2).min(33) as f32;
            let setting = label - 1.;
            let baseline = y + step / 2 + (label / 4.) as usize;
            let color = if active { GOLD } else { WHITE };
            let (k, v, later) = match line {
                Line::Setting(k, v, later) => (k, v, later),
                Line::Binding(action, key, button) => {
                    self.text(111, baseline, 427, action, 33., color);
                    self.text(550, baseline, 296, key, 31., CYAN);
                    self.text(856, baseline, 258, button, 31., CYAN);
                    continue;
                }
            };
            self.text(
                111,
                baseline,
                if v.is_empty() { 990 } else { 685 },
                k,
                label,
                color,
            );
            if slider {
                self.pointer(823, y + 10, false, if active { CYAN } else { 0x548ac1 });
                self.pointer(1086, y + 10, true, if active { CYAN } else { 0x548ac1 });
            }
            let vx = if slider {
                962 - self.fonts.width(v, setting).min(230) / 2
            } else {
                1096 - self.fonts.width(v, setting).min(276)
            };
            self.text(
                vx,
                baseline,
                if slider { 230 } else { 276 },
                v,
                setting,
                if *later { GOLD } else { CYAN },
            );
        }
        // The full settings page still needs two lines of help.
        // Take the extra space from the footer padding, not the text.
        let bottom = Y + rows.len() * step;
        let note = bottom + if H - bottom < 116 { 8 } else { 16 };
        let height = (H - note).min(100);
        self.rect(68, note, W - 136, height, 0x081628);
        self.rect(68, note, 5, height, 0x337bd5);
        self.rect(W - 73, note, 5, height, 0x337bd5);
        let (line, rest) = self.fonts.lines(help);
        self.text(96, note + height / 2 - 11, 1008, line, 28., WHITE);
        if !rest.is_empty() {
            self.text(96, note + height - 22, 1008, rest, 28., WHITE);
        } else if rows.iter().any(|l| matches!(l, Line::Setting(_, _, true))) {
            let s = &lang.text("Yellow values apply on restart");
            self.text(96, note + height - 22, 1008, s, 25., GOLD);
        }
        // Keep shorter dialogs together over a dimmed copy of System Config.
        let dy = first_row(rows.len()) - Y;
        if title == "SYSTEM CONFIG" {
            self.parent.clone_from(&self.pixels);
            for p in self.parent.chunks_exact_mut(4) {
                for c in &mut p[..3] {
                    *c /= 4;
                }
            }
        } else if dy > 0 {
            let end = note + 116;
            self.rect(0, end - 3, W, 3, 0x398ff0);
            let stride = 4 * W;
            self.pixels.copy_within(..end * stride, dy * stride);
            self.pixels[..dy * stride].copy_from_slice(&self.parent[..dy * stride]);
            let start = (dy + end) * stride;
            self.pixels[start..].copy_from_slice(&self.parent[start..]);
        }
        &self.pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::menu::language::{Language, LOCAL};
    #[test]
    fn localized_menu_and_pack_labels_fit_the_embedded_faces() -> Result<()> {
        let fonts = Fonts::new()?;
        for code in ["en", "ja", "zh"] {
            let lang = Language::new(code);
            let bindings = super::super::controls::Controls {
                bindings: Default::default(),
                mode: Default::default(),
            };
            for row in bindings.rows(&lang, None, Default::default()) {
                let (a, b, c) = match row {
                    Line::Setting(a, b, _) => (a, b, ""),
                    Line::Binding(a, b, c) => (a, b, c),
                };
                for ch in a.chars().chain(b.chars()).chain(c.chars()) {
                    assert_ne!(fonts.font(ch).glyph_id(ch).0, 0, "{ch} in {a} {b} {c}");
                }
            }
            let labels = LOCAL.iter().map(|t| t.0).chain([
                mido::i18n::SPEED_TOGGLE,
                "Resume",
                "Volume",
                "Fullscreen",
                "Windowed",
                "Cancel",
                "Enabled",
                "On",
                "Off",
                "Update",
                "日本語",
                "简体中文",
            ]);
            for label in labels {
                let s = lang.text(label);
                assert!(!s.contains('\x1f'));
                for ch in s.chars() {
                    assert_ne!(fonts.font(ch).glyph_id(ch).0, 0, "{ch} in {s}");
                }
                let message = s
                    .replace("{n}", "123456")
                    .replace("{total}", "200000")
                    .replace("{keys}", "173456")
                    .replace("{decoded}", "163456");
                let (a, b) = fonts.lines(&message);
                for line in [a, b] {
                    assert!(fonts.width(line, 28.) <= 1008, "{line}");
                }
                if label == label.to_uppercase() {
                    assert!(fonts.width(&s, 40.) <= 576, "{s}");
                }
            }
            for label in [
                "Classic preview",
                "Automatic",
                "Nearby",
                "Overview",
                "Fullscreen",
                "Windowed",
                lang.label(),
            ] {
                assert!(fonts.width(&lang.text(label), 32.) <= 230, "{label}");
            }
            let status = lang.status("Classic preview", "Nintendo DS");
            assert!(fonts.width(&status, 29.) <= 472, "{status}");
        }
        for n in 1..=super::super::ROWS.len() {
            let footer = if n <= super::super::VISIBLE { 116 } else { 86 };
            assert!(
                step(n) >= (if n <= 18 { 31 } else { 29 })
                    && first_row(n) + n * step(n) + footer <= H
            );
        }
        Ok(())
    }
}
