mod impact;
mod target;
mod visor;
use mido::Result;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Write};
use zakuro_fs::Title;
use zakuro_gpu::{
    pack::texture_id,
    texture::{sample_texel, TextureFormat},
};
pub(crate) const S: usize = 4;

// The lower party HUD is rebuilt on the host and never samples the Vulkan
// replacement. Share the decoded masks generated at font startup.
use std::sync::OnceLock;
static OUTCOMES: OnceLock<Sheet> = OnceLock::new();
static AMOUNTS: OnceLock<Sheet> = OnceLock::new();
static RESULTS: OnceLock<Sheet> = OnceLock::new();
static STATUS: OnceLock<Sheet> = OnceLock::new();
static FUSION: OnceLock<Sheet> = OnceLock::new();
static VISOR: OnceLock<Sheet> = OnceLock::new();

#[allow(dead_code)] // The offline font exporter never displays a party HUD.
pub(crate) fn impact(data: &[u8], width: u32) -> Option<&'static [[u8; 4]]> {
    let key = texture_id(data);
    [&AMOUNTS, &OUTCOMES, &RESULTS, &STATUS, &FUSION, &VISOR]
        .into_iter()
        .filter_map(OnceLock::get)
        .find(|a| a.pitch == width as usize * S && a.key == key)
        .map(|a| a.pixels.as_slice())
}

// The metrics and the atlas rectangles below are for the AJ9E files only.
// Check the source before interpreting any of its packed rectangles.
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

// The same seven 15x15 marks appear on the status and target sheets.
// Keep one copy for both exporters and the immersive status overlay.
pub(crate) fn affinity_strip() -> &'static [[u8; 4]] {
    static STRIP: OnceLock<Vec<[u8; 4]>> = OnceLock::new();
    STRIP.get_or_init(|| {
        let mut sheet = Sheet {
            pitch: 105 * S,
            pixels: vec![[0; 4]; 105 * 15 * S * S],
            key: 0,
        };
        sheet.affinities(0, 0, 0.);
        sheet.pixels
    })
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
        self.edges(&[0, 3]);
    }
    fn edges(&mut self, channels: &[usize]) {
        let (w, h) = (self.pitch / S, self.pixels.len() / self.pitch / S);
        let src: Vec<_> = self
            .pixels
            .chunks_exact(self.pitch * S)
            .flat_map(|row| row[..self.pitch].iter().step_by(S).copied())
            .collect();
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let i = y * w + x;
                for &c in channels {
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

    // Some headings use a white mask in a mixed atlas. Isolate each text
    // region, leaving the frame, tint, shadow and animated glow alone.
    fn labels(&mut self, src: &[u8], fmt: TextureFormat, [left, top, w, h]: [usize; 4]) {
        let at = top * S * self.pitch + left * S;
        let pitch = (w + 2) * S;
        let mask = coverage([w + 2, h + 2], None, |x, y| {
            if x == 0 || y == 0 || x > w || y > h {
                return 0;
            }
            let [r, g, b, a] = sample_texel(
                src,
                fmt,
                (self.pitch / S) as u32,
                (left + x - 1) as u32,
                (top + y - 1) as u32,
            );
            debug_assert!(a == 0 || r.min(g).min(b) >= 250);
            a
        });
        for row in 0..h * S {
            let from = (row + S) * pitch + S;
            let alpha = &mask[from..from + w * S];
            let start = at + row * self.pitch;
            for (pixel, &a) in self.pixels[start..start + w * S].iter_mut().zip(alpha) {
                if a != 0 {
                    *pixel = [255, 255, 255, a];
                } else {
                    pixel[3] = 0;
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
}

// Reconstruct a smooth outline from the original coverage values. A direct
// threshold would punch holes in one-pixel diagonals. Diffuse across texel
// boundaries first, then pull the mean coverage of each block back towards
// its source. The one-texel TGLP gutters are never inked.
fn coverage(
    [w, h]: [usize; 2],
    cell: Option<[usize; 2]>,
    alpha: impl Fn(usize, usize) -> u8,
) -> Vec<u8> {
    let pitch = w * S;
    let mut mask = vec![0; pitch * h * S];
    let mut cells = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let value = alpha(x, y);
            if cell.is_some_and(|[cw, ch]| x % cw == 0 || y % ch == 0) {
                continue;
            }
            let at = y * S * pitch + x * S;
            for row in 0..S {
                mask[at + row * pitch..at + row * pitch + S].fill(value);
            }
            cells.push((at, value));
        }
    }
    let mut work = vec![0; mask.len()];
    for pass in 0..3 {
        for (a, b) in mask.chunks_exact(pitch).zip(work.chunks_exact_mut(pitch)) {
            for x in 2..pitch - 2 {
                b[x] = blur(a, x, 1);
            }
        }
        for i in 2 * pitch..work.len() - 2 * pitch {
            mask[i] = blur(&work, i, pitch);
        }
        // Clear the one-texel border between every pair of cells on
        // each pass. The kernel radius is smaller than this border.
        if let Some([cw, ch]) = cell {
            for (y, row) in mask.chunks_exact_mut(pitch).enumerate() {
                if (y / S) % ch == 0 {
                    row.fill(0);
                    continue;
                }
                for cell in row.chunks_mut(cw * S) {
                    cell[..S].fill(0);
                }
            }
        }
        if pass == 2 {
            break;
        }
        for &(i, v) in &cells {
            let mut sum = 0i32;
            for y in 0..S {
                let t = i + y * pitch;
                for a in &mask[t..t + S] {
                    sum += i32::from(*a);
                }
            }
            const AREA: i32 = (S * S) as i32;
            let d = i32::from(v) - (sum + AREA / 2) / AREA;
            for y in 0..S {
                let t = i + y * pitch;
                for a in &mut mask[t..t + S] {
                    *a = (i32::from(*a) + d).clamp(0, 255) as u8;
                }
            }
        }
    }
    // Two soft shoulders keep the light serif strokes and the partially
    // covered dots in the smallest face. Do not threshold them away.
    for value in &mut mask {
        *value = match *value {
            0..=70 => *value / 4,
            71..=173 => 18 + ((u16::from(*value) - 70) * 17 / 8) as u8,
            _ => 255 - (255 - *value) / 5,
        };
    }
    mask
}

#[inline(always)]
fn blur(a: &[u8], i: usize, d: usize) -> u8 {
    ((u16::from(a[i - 2 * d])
        + u16::from(a[i + 2 * d])
        + 4 * (u16::from(a[i - d]) + u16::from(a[i + d]))
        + 6 * u16::from(a[i])
        + 8)
        / 16) as u8
}

fn write_fonts(game: &Title, mut add: impl FnMut(String, u64, &[u8]) -> Result<()>) -> Result<()> {
    // TGLP size, format and page offsets are covered by the file digests.
    // In particular the demo alphabet uses A8 and ModeMin has a different
    // glyph order. No assumptions about ASCII or Shift-JIS indices here.
    let mut png = Vec::new();
    for (name, digest) in [
        (
            "KakugoLPB_9",
            "f5713732cf29be4318e5d1f3ba96359d8a3bdb00d7363c0b0501b327391db894",
        ),
        (
            "KakugoLPDB_12",
            "4d5f6a587c11946a16f6285c0147f630f50f81cc65a5a49fe85a1b290be2b444",
        ),
        (
            "KakugoLPDB_14",
            "127cc480e7282791020ceb451a406eb1c1d95f0653d784cc2f9a2c03dd6f4426",
        ),
        (
            "HummingSB_12",
            "c56bbba99f0a4ce57226290799fd55e2b86e8b78540ef497e4758d38b4753d22",
        ),
        (
            "ModeMinASB_15",
            "f92c91ca9f83d74ced1dc26ad5a401f89c23bdcdb7f0f6a7370ea683482bf691",
        ),
        (
            "demo_font",
            "4a447c8f8827e46d291f860f93054ed35070266e1e664ea442821857edd2edf9",
        ),
    ] {
        let b = asset(game, &format!("font/{name}.bcfnt"), digest)?;
        let half = |n: usize| u16::from_le_bytes(b[n..n + 2].try_into().unwrap()) as usize;
        let word = |n: usize| u32::from_le_bytes(b[n..n + 4].try_into().unwrap()) as usize;
        let cell = [b[60] as usize + 1, b[61] as usize + 1];
        let (w, h, offset, size) = (half(76), half(78), word(80), word(64));
        let fmt = match half(70) {
            8 => TextureFormat::A8,
            11 => TextureFormat::A4,
            _ => return Err("Unknown font page format".into()),
        };
        for (page, src) in b[offset..].chunks_exact(size).take(half(68)).enumerate() {
            let alpha = coverage([w, h], Some(cell), |x, y| {
                sample_texel(src, fmt, w as u32, x as u32, y as u32)[3]
            });
            png.clear();
            // Indexed black + alpha is lossless for an A4/A8 mask. Keep
            // only one sheet in memory and let Mido decode on first use.
            let mut enc = png::Encoder::new(&mut png, (w * S) as u32, (h * S) as u32);
            enc.set_color(png::ColorType::Indexed);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_palette(&[0u8; 768][..]);
            enc.set_trns((0..=255).collect::<Vec<u8>>());
            enc.set_compression(png::Compression::Fast);
            enc.set_filter(png::Filter::NoFilter);
            let mut writer = enc.write_header()?;
            writer.write_image_data(&alpha)?;
            writer.finish()?;
            add(format!("Fonts/{name}-{page}.png"), texture_id(src), &png)?;
        }
    }
    Ok(())
}

fn build(game: &Title, mut add: impl FnMut(String, Sheet) -> Result<()>) -> Result<()> {
    let src = asset(
        game,
        "Tex/stex/demonica_menu/demonica_list001.cmp",
        "04a4260eb1cdd349becc9c8e73db6c81c366673d952702242a3124866188c9f9",
    )?;
    let atlas = mido::art::decompress(src).ok_or("Invalid menu atlas")?;
    let mut sheet = Sheet::original(&atlas[128..], TextureFormat::La8, 256, 256);
    sheet.refine();
    for rect in [[156, 0, 100, 252], [80, 0, 72, 80], [56, 120, 94, 72]] {
        sheet.labels(&atlas[128..], TextureFormat::La8, rect);
    }

    add("Interface/demonica_list001.cmp.png".to_owned(), sheet)?;
    let bytes = asset(
        game,
        "Tex/stex/Status/status_up001.cmp",
        "91f3b96ecaa235cda6a3b4487c0f96392bed03f347397563f980979cae008db2",
    )?;
    let atlas = crate::compression::unpack(bytes).ok_or("Invalid status atlas")?;
    let mut status = Sheet::original(&atlas[128..], TextureFormat::Rgba8, 256, 256);
    status.labels(&atlas[128..], TextureFormat::Rgba8, [0, 66, 75, 35]);
    status.labels(&atlas[128..], TextureFormat::Rgba8, [0, 102, 82, 22]);
    status.plain_affinities(151, 99);
    status.unregistered(true);
    add("Interface/status_up001.cmp.png".into(), status)?;
    // The red and green stat deltas are a colour sheet, unlike the five
    // white numeric masks. Keep the original outlines and palette intact.
    let src = asset(
        game,
        "Tex/stex/NumberFont/number006.stex",
        "080e019dae8828a587774853d1e0a18f6e6a641c5981d30e063579b80230800c",
    )?;
    let mut stats = Sheet::original(&src[128..], TextureFormat::Rgba4, 128, 64);
    stats.edges(&[3]);
    add("Interface/number006.stex.png".into(), stats)?;
    // The moon phases and fractions use an RGBA4 plate. Preserve all
    // original squares, including the gaps in the black outline.
    let bytes = asset(
        game,
        "Tex/stex/moon/moon001.cmp",
        "4015630c67e2548958d105b991617569ce18e336d1c907f6e9bad1b43c142703",
    )?;
    let atlas = crate::compression::unpack(bytes).ok_or("Invalid moon atlas")?;
    add(
        "Interface/moon001.cmp.png".into(),
        Sheet::original(&atlas[128..], TextureFormat::Rgba4, 128, 128),
    )?;
    ui_sheets(game, add)
}

// These LA8 sheets hold the game's drawn lettering, including distinct
// hit numerals, outlined notices, and the sharp and glowing LEVEL UP
// layers. Keep the original cells and let the title animate each layer.
fn ui_sheets(game: &Title, mut add: impl FnMut(String, Sheet) -> Result<()>) -> Result<()> {
    const UI: &[(&str, usize, usize, &str)] = &[
        (
            "Tex/stex/title_menu/title_menu001.stex",
            128,
            128,
            "8ab1b2b56b794e7a54289246ee01276b1fc3d36cd322808209c1d57d0e246980",
        ),
        (
            "Tex/stex/automap/automap001.cmp",
            256,
            256,
            "5c889d33baaf1af262b86c851374c143215357d599dc0e2e1f4cba760b54c2f8",
        ),
        (
            "Tex/stex/sort_menu/sort_menu001.stex",
            128,
            64,
            "c9e29370829c7c56916aee92a6a6e6a804f3f10df8bf22adf00cc1a346ec7ce9",
        ),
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
        let mut labels = |rect| sheet.labels(&atlas[128..], TextureFormat::La8, rect);
        match file {
            "number003.cmp" => sheet.damage(),
            "fusion001.cmp" => sheet.unregistered(false),
            "scan_visor001.cmp" => sheet.visor(),
            "battle_up001.cmp" => {
                sheet.notices();
                sheet.target();
            }
            "levelup001.stex" => labels([0, 37, 162, 26]),
            "title_menu001.stex" => labels([12, 64, 104, 64]),
            "result001.stex" => {
                labels([170, 28, 86, 18]);
                sheet.result_labels();
            }
            "sort_menu001.stex" => labels([0, 0, 66, 22]),
            "automap001.cmp" => labels([34, 12, 45, 48]),
            _ => {}
        }
        add(format!("Interface/{file}.png"), sheet)?;
    }
    Ok(())
}

/// Emit the same pack for a running game and a player-exported ZIP.
/// Keep only one uncompressed sheet in memory at a time.
pub fn write(
    game: &Title,
    ui_only: bool,
    mut add: impl FnMut(&str, &[u8]) -> Result<()>,
) -> Result<()> {
    if game.program_id() != 0x0004_0000_001c_d200 {
        return Err("Expected Strange Journey Redux (USA)".into());
    }
    let mut files = BTreeMap::new();
    if !ui_only {
        write_fonts(game, |name, key, png| {
            add(&name, png)?;
            files.insert(format!("{key:016X}"), name);
            Ok(())
        })?;
    }
    let mut png = Vec::new();
    build(game, |name, sheet| {
        png.clear();
        sheet.write(&mut png)?;
        add(&name, &png)?;
        let family = if name.ends_with("/number003.cmp.png") {
            Some(&AMOUNTS)
        } else if name.ends_with("/battle_up001.cmp.png") {
            Some(&OUTCOMES)
        } else if name.ends_with("/result001.stex.png") {
            Some(&RESULTS)
        } else if name.ends_with("/status_up001.cmp.png") {
            Some(&STATUS)
        } else if name.ends_with("/fusion001.cmp.png") {
            Some(&FUSION)
        } else if name.ends_with("/scan_visor001.cmp.png") {
            Some(&VISOR)
        } else {
            None
        };
        files.insert(format!("{:016X}", sheet.key), name);
        if let Some(cache) = family {
            let _ = cache.set(sheet);
        }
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
    fn coverage_is_symmetric_and_never_crosses_cells() {
        let render = |second| {
            coverage([16, 8], Some([8, 8]), |x, y| match (x, y) {
                (7, 2..=6) => 128,
                (6, 1) => 255,
                (1, 1) => 34,
                (9..=15, _) if second => 255,
                _ => 0,
            })
        };
        let single = render(false);
        let both = render(true);
        for (a, b) in single.chunks_exact(16 * S).zip(both.chunks_exact(16 * S)) {
            assert_eq!(a[..9 * S], b[..9 * S]);
            assert!(a[8 * S..].iter().all(|&p| p == 0));
        }
        assert!(single[S * 16 * S + S..S * 16 * S + 2 * S]
            .iter()
            .any(|&p| p > 0));
        // An interior stroke has room for its soft edge on both sides.
        // At the rightmost column above the gutter clips one side.
        let stripe = coverage([8, 8], Some([8, 8]), |x, _| if x == 4 { 128 } else { 0 });
        let start = 4 * S * 8 * S + 4 * S;
        let ramp = &stripe[start..start + S];
        assert!(ramp[1] > ramp[0] && ramp[1] == ramp[2] && ramp[3] == ramp[0]);
    }

    #[test]
    #[ignore = "requires DEMONICA_TEST_REDUX"]
    fn all_cartridge_faces_mapped_even_outside_the_latin_pages() -> Result<()> {
        let path = std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing Redux image")?;
        let game = Title::load(std::path::Path::new(&path))?;
        let mut files = std::collections::BTreeSet::new();
        write(&game, false, |name, bytes| {
            if name == "pack.json" {
                let json: serde_json::Value = serde_json::from_slice(bytes)?;
                let textures = json["textures"].as_object().unwrap();
                assert_eq!(textures.len(), files.len());
                assert!(textures
                    .values()
                    .all(|s| files.contains(s.as_str().unwrap())));
                return Ok(());
            }
            assert!(files.insert(name.to_owned()));
            let image = png::Decoder::new(std::io::Cursor::new(bytes)).read_info()?;
            assert!(image.info().width <= 4096 && image.info().height <= 4096);
            Ok(())
        })?;
        for (font, n) in [
            ("KakugoLPB_9", 4),
            ("KakugoLPDB_12", 3),
            ("KakugoLPDB_14", 83),
            ("HummingSB_12", 28),
            ("ModeMinASB_15", 11),
            ("demo_font", 16),
        ] {
            for page in 0..n {
                assert!(files.contains(&format!("Fonts/{font}-{page}.png")));
            }
        }
        let mut ui = std::collections::BTreeSet::new();
        write(&game, true, |name, _| {
            if name != "pack.json" {
                assert!(name.starts_with("Interface/"));
                ui.insert(name.to_owned());
            }
            Ok(())
        })?;
        assert_eq!(files.len() - ui.len(), 145);
        assert!(ui.is_subset(&files));
        Ok(())
    }

    // Downsample the new ink into cartridge texels. A shifted or re-spaced
    // word can have the right total weight but a very different footprint.
    #[test]
    #[ignore = "requires DEMONICA_TEST_REDUX"]
    fn interface_ink_tracks_the_cartridge_masks() -> Result<()> {
        let path = std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing Redux image")?;
        let game = Title::load(std::path::Path::new(&path))?;
        let mut matched = 0;
        build(&game, |name, sheet| {
            let source = match name.as_str() {
                "Interface/status_up001.cmp.png" => "Tex/stex/Status/status_up001.cmp",
                "Interface/fusion001.cmp.png" => "Tex/stex/demonica_menu/fusion001.cmp",
                "Interface/scan_visor001.cmp.png" => "Tex/stex/scan_visor/scan_visor001.cmp",
                "Interface/battle_up001.cmp.png" => "Tex/stex/battle/battle_up001.cmp",
                "Interface/number003.cmp.png" => "Tex/stex/NumberFont/number003.cmp",
                "Interface/result001.stex.png" => "Tex/stex/result/result001.stex",
                _ => return Ok(()),
            };
            let file = game.romfs.as_ref().unwrap().lookup(source)?;
            let bytes = game
                .read_romfs(&file, 0, file.data_size.try_into()?)
                .unwrap();
            let raw = source
                .ends_with(".cmp")
                .then(|| crate::compression::unpack(bytes).unwrap());
            let pixels = &raw.as_deref().unwrap_or(bytes)[128..];
            let w = sheet.pitch / S;
            let check = |[x, y, width, height]: [usize; 4], dark: bool, limit: f64| {
                let ink = |[l, _, _, a]: [u8; 4]| {
                    f64::from(if dark { 255 - l } else { l }) * f64::from(a)
                };
                let mut error = 0.;
                let mut total = 0.;
                for j in y..y + height {
                    for i in x..x + width {
                        let wanted = ink(sample_texel(
                            pixels,
                            if source.contains("status_up") {
                                TextureFormat::Rgba8
                            } else {
                                TextureFormat::La8
                            },
                            w as u32,
                            i as u32,
                            j as u32,
                        ));
                        let mut sum = 0.;
                        for row in j * S..(j + 1) * S {
                            let k = row * sheet.pitch + i * S;
                            sum += sheet.pixels[k..k + S].iter().copied().map(ink).sum::<f64>();
                        }
                        error += (wanted - sum / (S * S) as f64).abs();
                        total += wanted;
                    }
                }
                assert!(
                    error < limit * total,
                    "{name} at ({x},{y}) relative error {}",
                    error / total
                );
            };
            if source.contains("scan_visor") {
                for y in [92, 104, 116] {
                    check([44, y, 84, 12], false, 0.22);
                }
            } else if source.contains("status_up") {
                check([14, 132, 32, 10], true, 0.38);
            } else if source.contains("fusion001") {
                check([0, 41, 36, 14], true, 0.38);
            } else if source.contains("battle_up") {
                check([11, 95, 30, 8], true, 0.26);
                check([11, 110, 31, 7], true, 0.26);
                check([95, 43, 33, 12], false, 0.10);
                for i in 0..4 {
                    check([176, i * 19, 80, 18], false, 0.25);
                }
            } else if source.contains("number003") {
                for i in 0..10 {
                    check([i % 5 * 16, i / 5 * 22, 16, 20], false, 0.12);
                }
                check([80, 27, 40, 16], false, 0.12);
            } else {
                check([172, 10, 84, 18], false, 0.17);
                check([177, 46, 78, 18], false, 0.04);
                check([84, 114, 44, 14], false, 0.20);
            }
            matched += 1;
            Ok(())
        })?;
        assert_eq!(matched, 6);
        Ok(())
    }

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
