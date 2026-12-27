use super::{CAP, FACE, FIRST, LETTERS, MARGIN, PERIOD, SHEET};
use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use mido::Result;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Write};
use zakuro_fs::Title;
use zakuro_gpu::{
    pack::texture_id,
    texture::{sample_texel, TextureFormat},
};
const S: usize = 4;

// The metrics and the atlas rectangles below are for the AJ9E files only.
// Refuse modified input rather than stamping English over another layout.
fn asset<'a>(game: &'a Title, path: &str, digest: &str) -> Result<&'a [u8]> {
    let f = game.romfs.as_ref().ok_or("Missing RomFS")?.lookup(path)?;
    let b = game
        .read_romfs(&f, 0, f.data_size.try_into()?)
        .ok_or("Truncated file")?;
    if format!("{:x}", Sha256::digest(b)) != digest {
        return Err(format!("Unsupported US Redux asset {path}").into());
    }
    Ok(b)
}

struct Sheet {
    pixels: Vec<[u8; 4]>,
    pitch: usize,
    key: u64,
}

impl Sheet {
    fn original(src: &[u8], fmt: TextureFormat, w: usize, h: usize) -> Self {
        let mut pixels = Vec::with_capacity(w * h * S * S);
        for y in 0..h {
            let row = pixels.len();
            for x in 0..w {
                pixels.extend([sample_texel(src, fmt, w as u32, x as u32, y as u32); S]);
            }
            for _ in 1..S {
                pixels.extend_from_within(row..row + w * S);
            }
        }
        Self {
            pixels,
            pitch: w * S,
            key: texture_id(src),
        }
    }
    // Subdivide partially covered edges along the local ink gradient.
    // Keep solid texels exact (in particular the 5x8 digital counters).
    // No sampling across a transparent gutter or into a neighbouring cell.
    fn refine(&mut self) {
        let (w, h) = (self.pitch / S, self.pixels.len() / self.pitch / S);
        let src: Vec<_> = self
            .pixels
            .chunks_exact(self.pitch * S)
            .flat_map(|row| row[..self.pitch].iter().step_by(S).copied())
            .collect();
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let i = y * w + x;
                for c in [0, 3] {
                    let value = src[i][c];
                    if value == 0 || value == 255 {
                        continue;
                    }
                    let slope = |a: usize, b: usize| {
                        if c == 0 && (src[a][3] == 0 || src[b][3] == 0) {
                            return 0;
                        }
                        src[b][c] as i32 - src[a][c] as i32
                    };
                    let (dx, dy) = (slope(i - 1, i + 1), slope(i - w, i + w));
                    if dx.abs().max(dy.abs()) < 128 {
                        continue;
                    }
                    for py in 0..S {
                        for px in 0..S {
                            let delta = ((2 * px as i32 - 3) * dx + (2 * py as i32 - 3) * dy) / 8;
                            let v = (value as i32 + delta).clamp(0, 255) as u8;
                            let pixel = &mut self.pixels[(y * S + py) * self.pitch + x * S + px];
                            if c == 0 {
                                pixel[..3].fill(v);
                            } else {
                                pixel[3] = v;
                            }
                        }
                    }
                }
            }
        }
    }

    fn write(&self, out: &mut impl Write) -> Result<()> {
        let mut enc = png::Encoder::new(
            out,
            self.pitch as u32,
            (self.pixels.len() / self.pitch) as u32,
        );
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header()?;
        writer.write_image_data(self.pixels.as_flattened())?;
        writer.finish()?;
        Ok(())
    }
    // Each glyph stays inside the source quad. Use a common baseline and
    // cap height, never stretch a short letter to the full height of a cell.
    fn letter(
        &mut self,
        font: &FontRef,
        c: char,
        rect: [usize; 4],
        advance: usize,
        [cap, base]: [f32; 2],
        proportional: bool,
    ) {
        let [x, y, w, h] = rect.map(|v| v * S);
        let id = font.glyph_id(c);
        let bounds = font
            .outline_glyph(id.with_scale(1000.))
            .unwrap()
            .px_bounds();
        let cap_unit = font
            .outline_glyph(font.glyph_id('H').with_scale(1000.))
            .unwrap()
            .px_bounds();
        let sy = (cap * S as f32 / cap_unit.height())
            .min(((h as f32 - base * S as f32) - 0.5) / bounds.max.y.max(1.));
        // A narrow source cell can already have a blank column between
        // it and the next pen position. Budget for that column exactly once.
        let spacing = (cap * 0.15).min(advance as f32 * 0.41);
        let available = (advance as f32 - spacing) * S as f32;
        let ink = if proportional {
            w as f32 * (1. - 2. * MARGIN)
        } else {
            available.min(w as f32).min(sy * bounds.width() * 1.10)
        };
        let sx = ink / bounds.width();
        let origin = point(
            x as f32
                + if proportional {
                    w as f32 * MARGIN
                } else {
                    ((available - ink) * 0.5).clamp(0., w as f32 - ink)
                }
                - sx * bounds.min.x,
            base * S as f32 + y as f32,
        );
        let glyph = font
            .outline_glyph(id.with_scale_and_position(
                PxScale {
                    x: sx * 1000.,
                    y: sy * 1000.,
                },
                origin,
            ))
            .unwrap();
        for j in y..y + h {
            self.pixels[j * self.pitch + x..j * self.pitch + x + w].fill([0; 4]);
        }
        let min = glyph.px_bounds().min;
        glyph.draw(|i, j, a| {
            let px = (min.x + i as f32) as usize;
            let py = (min.y + j as f32) as usize;
            if (x..x + w).contains(&px) && (y..y + h).contains(&py) {
                self.pixels[py * self.pitch + px][3] = (a * 255.).round() as u8;
            }
        });
    }

    // The journal's state labels are sprites. The game supplies their
    // colour, so draw a white mask and retain the dark keyline.
    fn caption(&mut self, font: &FontRef, text: &str, rect: [usize; 4], outline: bool) {
        let [x, y, w, h] = rect.map(|v| v * S);
        let scaled = font.as_scaled(1000.);
        let width: f32 = text
            .chars()
            .map(|c| scaled.h_advance(font.glyph_id(c)))
            .sum();
        let cap = scaled
            .outline_glyph(scaled.scaled_glyph('H'))
            .unwrap()
            .px_bounds()
            .height();
        let sy = (if outline { 8.8 } else { 8. }) * S as f32 / cap;
        let inset = if outline { 7. } else { 3. };
        let sx = ((w as f32 - inset * S as f32) / width).min(sy * 1.04);
        let mut cursor = (w as f32 - width * sx) * 0.5;
        let mut mask = vec![0u8; w * h];
        for c in text.chars() {
            let id = font.glyph_id(c);
            let origin = point(cursor, (h as f32 + cap * sy) * 0.5);
            if let Some(g) = font.outline_glyph(id.with_scale_and_position(
                PxScale {
                    x: sx * 1000.,
                    y: sy * 1000.,
                },
                origin,
            )) {
                let min = g.px_bounds().min;
                g.draw(|i, j, a| {
                    let px = (min.x + i as f32) as usize;
                    let py = (min.y + j as f32) as usize;
                    if px < w && py < h {
                        mask[py * w + px] = (a * 255.).round() as u8;
                    }
                });
            }
            cursor += scaled.h_advance(id) * sx;
        }
        for j in 0..h {
            for i in 0..w {
                let alpha = mask[j * w + i];
                let p = &mut self.pixels[(y + j) * self.pitch + x + i];
                *p = if outline {
                    let mut a = alpha;
                    for row in j.saturating_sub(2)..=(j + 2).min(h - 1) {
                        for col in i.saturating_sub(2)..=(i + 2).min(w - 1) {
                            a = a.max(mask[row * w + col]);
                        }
                    }
                    [alpha, alpha, alpha, a]
                } else {
                    [255, 255, 255, alpha]
                };
            }
        }
    }
}

fn build(game: &Title, mut add: impl FnMut(String, Sheet) -> Result<()>) -> Result<()> {
    let font = FontRef::try_from_slice(FACE)?;
    for (name, cap, baseline, digest) in [
        (
            "KakugoLPB_9",
            7.15,
            8.1,
            "f5713732cf29be4318e5d1f3ba96359d8a3bdb00d7363c0b0501b327391db894",
        ),
        (
            "KakugoLPDB_12",
            CAP,
            11.,
            "4d5f6a587c11946a16f6285c0147f630f50f81cc65a5a49fe85a1b290be2b444",
        ),
        (
            "KakugoLPDB_14",
            11.1,
            14.25,
            "127cc480e7282791020ceb451a406eb1c1d95f0653d784cc2f9a2c03dd6f4426",
        ),
        (
            "HummingSB_12",
            9.4,
            12.,
            "c56bbba99f0a4ce57226290799fd55e2b86e8b78540ef497e4758d38b4753d22",
        ),
        (
            "ModeMinASB_15",
            11.8,
            14.9,
            "f92c91ca9f83d74ced1dc26ad5a401f89c23bdcdb7f0f6a7370ea683482bf691",
        ),
    ] {
        let b = asset(game, &format!("font/{name}.bcfnt"), digest)?;
        let half = |n: usize| u16::from_le_bytes(b[n..n + 2].try_into().unwrap()) as usize;
        let word = |n: usize| u32::from_le_bytes(b[n..n + 4].try_into().unwrap()) as usize;
        // TGLP includes a one-texel gutter before each cell. CWDH gives
        // the sampled ink width and the cursor advance separately.
        let (cw, ch, cols, rows) = (b[60] as usize + 1, b[61] as usize + 1, half(72), half(74));
        let (w, h, offset, size, metrics) = (half(76), half(78), word(80), word(64), word(40) + 8);
        // The game uses the Shift-JIS run of numbers and Latin letters,
        // not the ASCII cells at the beginning of these five fonts.
        for page in FIRST / (rows * cols)..(FIRST + LETTERS.len()).div_ceil(rows * cols) {
            let start = offset + page * size;
            let mut sheet = Sheet::original(&b[start..start + size], TextureFormat::A4, w, h);
            for (i, c) in (FIRST..).zip(LETTERS.chars()) {
                if i / (rows * cols) != page {
                    continue;
                }
                let x = i % cols * cw + 1;
                let y = i / cols % rows * ch + 1;
                let width = b[metrics + 3 * i + 1] as usize;
                let advance = b[metrics + 3 * i + 2] as usize;
                sheet.letter(
                    &font,
                    c,
                    [x, y, width, ch - 1],
                    advance,
                    [cap, baseline],
                    name == "KakugoLPDB_12",
                );
            }
            let file = if name == "KakugoLPDB_12" {
                // Opt in to native label metrics on this specific sheet.
                let x = PERIOD % cols * cw + 1;
                let y = PERIOD / cols * ch + 1;
                let width = b[metrics + 3 * PERIOD + 1] as usize;
                sheet.letter(
                    &font,
                    '.',
                    [x, y, width, ch - 1],
                    width,
                    [cap, baseline],
                    true,
                );
                SHEET.into()
            } else {
                format!("Fonts/{name}-{page}.png")
            };
            add(file, sheet)?;
        }
    }
    let src = asset(
        game,
        "Tex/stex/demonica_menu/demonica_list001.cmp",
        "04a4260eb1cdd349becc9c8e73db6c81c366673d952702242a3124866188c9f9",
    )?;
    let atlas = mido::art::decompress(src).ok_or("Invalid menu atlas")?;
    let mut sheet = Sheet::original(&atlas[128..], TextureFormat::La8, 256, 256);
    for (text, y) in [("DONE", 198), ("ACTIVE", 214), ("REPORT", 230)] {
        sheet.caption(&font, text, [1, y, 46, 16], true);
    }
    sheet.caption(&font, "MAIN MISSION", [156, 110, 100, 10], false);
    sheet.caption(&font, "EXTRA MISSION", [156, 120, 100, 10], false);
    add("Fonts/Mission.png".to_owned(), sheet)?;
    ui_sheets(game, add)
}

// These LA8 sheets hold the game's drawn lettering, including distinct
// hit numerals, outlined notices, and the sharp and glowing LEVEL UP
// layers. Keep the original cells and let the title animate each layer.
fn ui_sheets(game: &Title, mut add: impl FnMut(String, Sheet) -> Result<()>) -> Result<()> {
    const UI: &[(&str, usize, usize, &str)] = &[
        (
            "Tex/stex/NumberFont/number001.cmp",
            64,
            32,
            "5ccdbc221a8d2304d47b60c8ed9ab1681570b6eca55c72d53a7ee16211a7e6cf",
        ),
        (
            "Tex/stex/NumberFont/number002.stex",
            64,
            32,
            "38330e257f46d4c3229c85b557dbcf3a307704340f13d374f77449643ba29b81",
        ),
        (
            "Tex/stex/NumberFont/number003.cmp",
            128,
            64,
            "73cc82b69bf1203000c94ffafefe61a670d9d3ea95f6da82a088d235cb79f7d3",
        ),
        (
            "Tex/stex/NumberFont/number004.stex",
            64,
            32,
            "142a0c02dc0ad2db78413eb5b4faf9e088313b43c1ee125772eb9b99f364bba4",
        ),
        (
            "Tex/stex/NumberFont/number005.cmp",
            128,
            64,
            "a1b9fed5e30c2b6a6aba7fcd82c996a4a7b93e73036ea1447ce8a869a513e2ba",
        ),
        (
            "Tex/stex/SaveLoad/saveload.stex",
            256,
            128,
            "3318fea951b4f7e1e45798645c7bd92c42512d9e16f2de37939d27598e6387e9",
        ),
        (
            "Tex/stex/Status/status_low001.cmp",
            256,
            128,
            "53002f5cf93e190e257bf66a006854f740bfae5311eb5247c1f7914b5b8dbb60",
        ),
        (
            "Tex/stex/battle/battle_low001.cmp",
            256,
            128,
            "f8832c9b11b8de7aed66a56e9d43ddf9cbfa3c197fd0d96e4c5181060568ea0e",
        ),
        (
            "Tex/stex/battle/battle_up001.cmp",
            256,
            128,
            "4c5560fd777a5c01ac3c48866d1ef19737fd0530d8902430006cb1726517ed26",
        ),
        (
            "Tex/stex/chara_panel/chara_panel001.stex",
            128,
            128,
            "5e4111d583d5a0cbac8c68a59d7542133259e7d9e768578c155ebb99900cda1e",
        ),
        (
            "Tex/stex/demonica_menu/fusion001.cmp",
            256,
            128,
            "9e794fc1c8c8c1f9c4c34c9d0c9a09ff1e3298460e1fbd68dd0958c203ec1352",
        ),
        (
            "Tex/stex/result/levelup001.stex",
            256,
            64,
            "0796437a0e40bae2fbbf80c4c050a00a2bac3f64783b5446306a25ea3c8ae995",
        ),
        (
            "Tex/stex/result/result001.stex",
            256,
            128,
            "edca945900e77fef41734e5d927533252c4d2cf9378b1d95549501bcc8c41cd9",
        ),
        (
            "Tex/stex/scan_visor/scan_visor001.cmp",
            128,
            128,
            "ef114ff4626ff27a8a4f9f8b2a5749f8df8ad6002c20d3873693f0cf5dd3eece",
        ),
        (
            "Tex/stex/search_gauge/search_gauge001.cmp",
            128,
            64,
            "791c92f8e0bf79308eaca47cd43238c472df115b7632ea801e74bdb76267e7ac",
        ),
    ];
    for &(name, w, h, digest) in UI {
        let bytes = asset(game, name, digest)?;
        let decoded;
        let atlas = if name.ends_with(".cmp") {
            decoded = crate::compression::unpack(bytes).ok_or("Invalid UI atlas")?;
            &decoded[..]
        } else {
            bytes
        };
        let mut sheet = Sheet::original(&atlas[128..], TextureFormat::La8, w, h);
        sheet.refine();
        let file = name.rsplit('/').next().unwrap();
        add(format!("Interface/{file}.png"), sheet)?;
    }
    Ok(())
}

/// Emit the same pack for a running game and a player-exported ZIP.
/// Keep only one uncompressed sheet in memory at a time.
pub fn write(game: &Title, mut add: impl FnMut(&str, &[u8]) -> Result<()>) -> Result<()> {
    if game.program_id() != 0x0004_0000_001c_d200 {
        return Err("Expected Strange Journey Redux (USA)".into());
    }
    let mut files = BTreeMap::new();
    let mut png = Vec::new();
    build(game, |name, sheet| {
        png.clear();
        sheet.write(&mut png)?;
        add(&name, &png)?;
        files.insert(format!("{:016X}", sheet.key), name);
        Ok(())
    })?;
    add(
        "pack.json",
        &serde_json::to_vec_pretty(&serde_json::json!({"textures":files}))?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn solid_strokes_and_clear_gutters_survive_edge_refinement() {
        let pitch = 5 * S;
        let mut sheet = Sheet {
            pixels: vec![[0; 4]; pitch * pitch],
            pitch,
            key: 0,
        };
        for y in 0..pitch {
            for x in 2 * S..pitch {
                sheet.pixels[y * pitch + x] = [255, 255, 255, if x < 3 * S { 128 } else { 255 }];
            }
        }
        let before = sheet.pixels.clone();
        sheet.refine();
        let row = 2 * S * pitch;
        assert_eq!(&sheet.pixels[row..row + 2 * S], &before[row..row + 2 * S]);
        assert_eq!(
            &sheet.pixels[row + 3 * S..row + pitch],
            &before[row + 3 * S..row + pitch]
        );
        let edge = &sheet.pixels[row + 2 * S..row + 3 * S];
        assert!(edge.windows(2).all(|p| p[0][3] < p[1][3]));
        assert_eq!(
            edge.iter().map(|p| u32::from(p[3])).sum::<u32>(),
            128 * S as u32
        );
    }
}
