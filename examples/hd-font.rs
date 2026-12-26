//! Generate a local texture pack using the player's Redux US font sheets.
//! cargo run --release --example hd-font -- game.3ds SJ-HD-Font.zip
use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, env, io::Write, path::Path};
use zakuro_fs::Title;
use zakuro_gpu::{
    pack::texture_id,
    texture::{sample_texel, TextureFormat},
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const S: usize = 4;
#[path = "../src/hd_font.rs"]
mod hd_font;
use hd_font::{CAP, FACE, FIRST, LETTERS, MARGIN, PERIOD, SHEET};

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
    add("Fonts/Mission.png".to_owned(), sheet)
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [input, output] = args.as_slice() else {
        return Err("Usage: hd-font <Redux US game> <new .zip>".into());
    };
    let game = Title::load(Path::new(input))?;
    if game.program_id() != 0x0004_0000_001c_d200 {
        return Err("Expected Strange Journey Redux (USA)".into());
    }
    let output = Path::new(output);
    let tmp = tempfile::NamedTempFile::new_in(output.parent().unwrap_or(Path::new(".")))?;
    let mut zip = ZipWriter::new(tmp);
    let settings = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut files = BTreeMap::new();
    build(&game, |name, sheet| {
        zip.start_file(name.clone(), settings)?;
        sheet.write(&mut zip)?;
        files.insert(format!("{:016X}", sheet.key), name);
        Ok(())
    })?;
    zip.start_file("pack.json", settings)?;
    serde_json::to_writer_pretty(&mut zip, &serde_json::json!({"textures":files}))?;
    zip.finish()?.persist_noclobber(output)?;
    println!(
        "Drop {} on the game window to review and install.",
        output.display()
    );
    Ok(())
}
