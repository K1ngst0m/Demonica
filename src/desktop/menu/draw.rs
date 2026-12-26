//! Use the cartridge's scanlines, message backdrop and selection diamonds.
//! Text is drawn at the window's logical resolution. No game assets are bundled.
use super::{Line, Result};
use ab_glyph::{point, Font, FontRef, ScaleFont};
use zakuro_fs::Title;
use zakuro_gpu::texture::{sample_texel, TextureFormat};
pub const W: usize = 1200;
pub const H: usize = 720;
const Y: usize = 78;
pub(super) fn first_row(visible: usize) -> usize {
    Y + (super::VISIBLE - visible) * STEP / 2
}
pub const STEP: usize = 48;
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
pub(super) struct Paint {
    messages: mido::i18n::Catalog,
    font: FontRef<'static>,
    base: Vec<u8>,
    parent: Vec<u8>,
    pixels: Vec<u8>,
    window: Option<Vec<u8>>,
}
impl Paint {
    pub fn new(game: &Title) -> Result<Self> {
        let mut p = Self {
            messages: mido::i18n::Catalog::new("en", Default::default()),
            font: FontRef::try_from_slice(include_bytes!("../../../assets/NotoSans-SemiBold.ttf"))?,
            base: vec![],
            parent: vec![],
            pixels: vec![0; W * H * 4],
            window: sheet(game, "Tex/stex/M_window/m_window001.cmp", true),
        };
        p.rect(0, 0, W, H, 0x0b1f3b);
        if let Some(bg) = sheet(game, "Tex/stex/System/Bg/ig_dlc_bg01.stex", false) {
            p.blit(&bg, 0, 0, 400, 240, 0, 0);
        }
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
    fn width(&self, s: &str, size: f32) -> usize {
        let f = self.font.as_scaled(size);
        s.chars()
            .map(|c| f.h_advance(f.glyph_id(c)))
            .sum::<f32>()
            .ceil() as usize
    }
    fn text(&mut self, x: usize, baseline: usize, width: usize, s: &str, size: f32, c: u32) {
        let font = self.font.clone();
        let f = font.as_scaled(size);
        let mut at = x as f32;
        let right = (x + width) as f32;
        let clipped = self.width(s, size) > width;
        let mut color = (c << 8 | 255).to_be_bytes();
        for ch in s.chars() {
            let mut g = f.scaled_glyph(ch);
            let adv = f.h_advance(g.id);
            let stop = clipped && at + adv + f.h_advance(f.glyph_id('…')) > right;
            if stop {
                g = f.scaled_glyph('…');
            }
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
        title: &str,
        status: &str,
        rows: &[Line],
        selected: usize,
        help: &str,
    ) -> &[u8] {
        self.pixels.copy_from_slice(&self.base);
        self.text(72, 41, 620, title, 40., BLUE);
        self.text(
            W - 72 - self.width(status, 29.).min(472),
            39,
            472,
            status,
            29.,
            CYAN,
        );
        for (i, Line(k, v, later)) in rows.iter().enumerate() {
            let k = self.messages.get(k).into_owned();
            let y = Y + i * STEP;
            let active = i == selected;
            let slider = title == "SYSTEM CONFIG" && (1..=7).contains(&i);
            if active {
                for dy in 0usize..47 {
                    let cut = 17usize.saturating_sub(dy);
                    let end = dy.saturating_sub(29);
                    self.rect(61 + cut, y + dy, 1078 - cut - end, 1, 0x62ecff);
                    if (3..44).contains(&dy) {
                        self.rect(64 + cut, y + dy, 1072 - cut - end, 1, 0x000000);
                    }
                }
                if let Some(panel) = self.window.take() {
                    self.blit(&panel, 386, 131, 72, 12, 568, y + 5);
                    self.window = Some(panel);
                }
                self.pointer(81, y + 13, true, CYAN);
            } else {
                self.rect(
                    72,
                    y + 2,
                    W - 144,
                    43,
                    if i % 2 == 0 { 0x15385c } else { 0x122f50 },
                );
            }
            self.text(111, y + 33, 685, &k, 34., if active { GOLD } else { WHITE });
            if slider {
                self.pointer(823, y + 13, false, if active { CYAN } else { 0x548ac1 });
                self.pointer(1086, y + 13, true, if active { CYAN } else { 0x548ac1 });
            }
            let vx = if slider {
                962 - self.width(v, 32.).min(230) / 2
            } else {
                1096 - self.width(v, 32.).min(276)
            };
            self.text(
                vx,
                y + 32,
                if slider { 230 } else { 276 },
                v,
                32.,
                if *later { GOLD } else { CYAN },
            );
        }
        let note = Y + rows.len() * STEP + 16;
        self.rect(68, note, W - 136, 100, 0x081628);
        self.rect(68, note, 5, 100, 0x337bd5);
        self.rect(W - 73, note, 5, 100, 0x337bd5);
        let help = self.messages.get(help).into_owned();
        let mut line = String::new();
        for word in help.split_whitespace() {
            if !line.is_empty() && self.width(&format!("{line} {word}"), 28.) > 1008 {
                break;
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        let rest = help.strip_prefix(&line).unwrap_or("").trim_start();
        self.text(96, note + 39, 1008, &line, 28., WHITE);
        if !rest.is_empty() {
            self.text(96, note + 78, 1008, rest, 28., WHITE);
        } else if rows.iter().any(|l| l.2) {
            let s = "Yellow values apply on restart";
            self.text(96, note + 78, 1008, s, 25., GOLD);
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
        } else if dy > 0 && !self.parent.is_empty() {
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
