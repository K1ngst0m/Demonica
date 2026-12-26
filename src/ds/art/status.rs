//! DS status cards include the blue frame and only part of each figure.
//! Fit them inside the illustration shared by status, party and results.
//! The game continues to select its own face crop for each view.
use super::{palette, romfs, texture_id, word, BTreeMap, Cartridge, Path, Result, Title};
use crate::ds::unpack;
use zakuro_gpu::texture::{sample_texel, TextureFormat};

mod crops;

// AJ9E's pc001 is blank. Its hero uses en351, aligned pixel for pixel
// through the gold collar before the DS card cuts into the arms and helmet.
const CARD: &str = "Data/Tex/Camp/Status/bust_up/st_bu_pc001.gfnt";
const SHEET: &str = "Tex/stex/StBustup/st_bu_en351.cmp";
const KEY: u64 = 0x6A6C_37C1_4A45_A5B0;
const LEFT: usize = 92;
const COLLAR_END: usize = 90;

struct Card<'a> {
    indices: &'a [u8],
    colors: [[u8; 4]; 256],
}

impl<'a> Card<'a> {
    fn read(data: &'a [u8]) -> Option<Self> {
        let end = 28 + 128 * 128;
        if data.len() != end + 512
            || !data.starts_with(b"GFNT")
            || word(data, 4)? as usize != data.len()
            || (word(data, 12)?, word(data, 16)?, word(data, 20)?) != (4, 4, 4)
        {
            return None;
        }
        Some(Self {
            indices: &data[28..end],
            colors: palette(&data[end..]),
        })
    }

    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        self.colors[self.indices[y * 128 + x] as usize]
    }

    fn paint(&self, image: &mut [u8], left: f32, top: f32, scale: f32) {
        // Leave the card frame out. Feather the ends of the crop into the
        // uncropped limbs. Neither transparent nor antialiased edges of the
        // original sprite should pick up blue from the baked-in backdrop.
        let step = 1.0 / scale;
        for y in 1..255 {
            let v = (y as f32 - top) * step;
            if !(4.0..123.0).contains(&v) {
                continue;
            }
            let sy = v as usize;
            let fy = v.fract();
            for x in 1..255 {
                let u = (x as f32 - left) * step;
                if !(4.0..123.0).contains(&u) {
                    continue;
                }
                let pos = (y * 256 + x) * 4;
                if [pos, pos - 4, pos + 4, pos - 1024, pos + 1024]
                    .iter()
                    .any(|i| image[i + 3] != 255)
                {
                    continue;
                }
                let sx = u as usize;
                let fx = u.fract();
                let edge = u.min(v).min(127.0 - u).min(127.0 - v);
                let weight = ((edge - 4.0) / 7.0).min(1.0);
                let a = self.at(sx, sy);
                let b = self.at(sx + 1, sy);
                let c = self.at(sx, sy + 1);
                let d = self.at(sx + 1, sy + 1);
                for channel in 0..3 {
                    let row = |l: u8, r: u8| l as f32 * (1.0 - fx) + r as f32 * fx;
                    let color =
                        row(a[channel], b[channel]) * (1.0 - fy) + row(c[channel], d[channel]) * fy;
                    let value = &mut image[pos + channel];
                    *value = (color * weight + *value as f32 * (1.0 - weight) + 0.5) as u8;
                }
            }
        }
    }
}

fn decode(sheet: &[u8]) -> Option<Vec<u8>> {
    if sheet.len() != 128 + 256 * 256
        || !sheet.starts_with(b"STEX")
        || (word(sheet, 12)?, word(sheet, 16)?) != (256, 256)
        || word(sheet, 24)? != 0x675b
        || word(sheet, 32)? != 128
    {
        return None;
    }
    let mut out = Vec::with_capacity(256 * 256 * 4);
    for y in 0..256 {
        for x in 0..256 {
            out.extend_from_slice(&sample_texel(
                &sheet[128..],
                TextureFormat::Etc1A4,
                256,
                x,
                y,
            ));
        }
    }
    Some(out)
}

fn protagonist(card: &[u8], sheet: &[u8]) -> Option<zakuro_core::Screen> {
    let card = Card::read(card)?;
    let mut out = decode(sheet)?;
    if texture_id(&sheet[128..]) != KEY {
        return None;
    }
    for y in 0..COLLAR_END {
        for x in 0..128 {
            let pos = (y * 256 + LEFT + x) * 4;
            if out[pos + 3] == 255 {
                out[pos..pos + 4].copy_from_slice(&card.at(x, y));
            }
        }
    }
    Some((out.into(), 256, 256))
}

pub(super) fn mount(
    ds: &Cartridge,
    game: &Title,
    dir: &Path,
    files: &mut BTreeMap<u64, String>,
) -> Result<()> {
    let card = ds.packed(CARD)?;
    let sheet = unpack(romfs(game, SHEET)?).ok_or("Invalid Redux protagonist")?;
    let image = protagonist(&card, &sheet).ok_or("Unexpected protagonist portrait")?;
    let name = "protagonist.png";
    crate::save(&dir.join(name), &image)?;
    if files.insert(KEY, name.into()).is_some() {
        return Err("Ambiguous protagonist portrait".into());
    }
    for &(id, x, y, scale) in crops::CROPS {
        let path = format!("Tex/stex/StBustup/st_bu_en{id:03}.cmp");
        let sheet =
            unpack(romfs(game, &path)?).ok_or_else(|| format!("Invalid portrait {path}"))?;
        let mut rgba = decode(&sheet).ok_or_else(|| format!("Unexpected portrait {path}"))?;
        let card = ds.packed(&format!(
            "Data/Tex/Camp/Status/bust_up/st_bu_en{id:03}.gfnt"
        ))?;
        Card::read(&card)
            .ok_or_else(|| format!("Invalid DS status card {id}"))?
            .paint(&mut rgba, x, y, scale);
        let name = format!("status{id:03}.png");
        crate::save(&dir.join(&name), &(rgba.into(), 256, 256))?;
        if files.insert(texture_id(&sheet[128..]), name).is_some() {
            return Err(format!("Ambiguous status portrait {id}").into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the player's BMTE and AJ9E cartridges"]
    fn ds_face_preserves_the_status_silhouette_and_lower_suit() -> Result<()> {
        let ds = Cartridge::open(Path::new(
            &std::env::var_os("DEMONICA_TEST_DS").ok_or("Missing DS game")?,
        ))?;
        let game = Title::load(Path::new(
            &std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing Redux game")?,
        ))?;
        let card = ds.packed(CARD)?;
        let sheet = unpack(romfs(&game, SHEET)?).unwrap();
        let (rgba, _, _) = protagonist(&card, &sheet).unwrap();
        let colors = palette(&card[28 + 128 * 128..]);
        for (i, pixel) in rgba.chunks_exact(4).enumerate() {
            let (x, y) = (i % 256, i / 256);
            let original = sample_texel(
                &sheet[128..],
                TextureFormat::Etc1A4,
                256,
                x as u32,
                y as u32,
            );
            assert_eq!(pixel[3], original[3]);
            if (140..172).contains(&x) && (12..49).contains(&y) && original[3] == 255 {
                assert_eq!(pixel, colors[card[28 + 128 * y + x - 92] as usize]);
            }
            if y >= 90 || original[3] < 255 {
                assert_eq!(pixel, original);
            }
        }
        Ok(())
    }

    #[test]
    fn card_never_paints_its_frame_or_soft_edges() {
        let mut indices = vec![1u8; 128 * 128];
        indices[63 * 128 + 62] = 2;
        let mut colors = [[0; 4]; 256];
        colors[1] = [0, 20, 80, 255];
        colors[2] = [250, 10, 30, 255];
        let card = Card {
            indices: &indices,
            colors,
        };
        let mut image = [30u8, 50, 70, 255].repeat(256 * 256);
        let p = |x: usize, y: usize| (256 * y + x) * 4;
        image[p(55, 56) + 3] = 90;
        let original = image.clone();
        card.paint(&mut image, 10.0, 20.0, 1.0);
        assert_eq!(&image[p(72, 83)..p(73, 83)], &colors[2]);
        for (x, y) in [
            (10, 50),
            (12, 50),
            (135, 70),
            (72, 146),
            (55, 56),
            (54, 56),
            (56, 56),
            (55, 55),
            (55, 57),
        ] {
            assert_eq!(
                &image[p(x, y)..p(x + 1, y)],
                &original[p(x, y)..p(x + 1, y)]
            );
        }
        // A half-texel offset on a scaled portrait interpolates only the RGB.
        card.paint(&mut image, -20.25, -11.5, 1.5);
        assert_eq!(&image[p(72, 83)..p(73, 83)], &[125, 15, 55, 255]);
    }

    #[test]
    #[ignore = "requires the player's BMTE and AJ9E cartridges"]
    fn each_status_crop_replaces_an_opaque_region_of_the_corresponding_silhouette() -> Result<()> {
        let ds = Cartridge::open(Path::new(
            &std::env::var_os("DEMONICA_TEST_DS").ok_or("Missing DS game")?,
        ))?;
        let game = Title::load(Path::new(
            &std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing Redux game")?,
        ))?;
        let mut seen = std::collections::BTreeSet::new();
        for &(id, x, y, scale) in crops::CROPS {
            let p = format!("Tex/stex/StBustup/st_bu_en{id:03}.cmp");
            let sheet = unpack(romfs(&game, &p)?).unwrap();
            assert!(seen.insert(texture_id(&sheet[128..])), "{id}");
            let mut actual = decode(&sheet).unwrap();
            let before = actual.clone();
            let data = ds.packed(&format!(
                "Data/Tex/Camp/Status/bust_up/st_bu_en{id:03}.gfnt"
            ))?;
            let card = Card::read(&data).unwrap();
            card.paint(&mut actual, x, y, scale);
            let mut changed = 0;
            for (old, new) in before.chunks_exact(4).zip(actual.chunks_exact(4)) {
                if old != new {
                    assert_eq!((old[3], new[3]), (255, 255), "{id}");
                    changed += 1;
                }
            }
            assert!(changed > 512, "empty or missing crop {id}");
            if id == 111 {
                // Pixie maps 1:1. Check the face against the original card itself.
                let offset = (256 * (21 + 32) + (93 + 35)) * 4;
                assert_eq!(&actual[offset..offset + 4], &card.at(35, 32));
            }
        }
        Ok(())
    }
}
