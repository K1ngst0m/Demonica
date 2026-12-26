//! AJ9E cuts the protagonist's party card, status portrait and results from
//! en351. Its similarly named pc001 sheet is blank. BMTE's head and collar
//! share the same pixel grid, but the DS status card includes its blue frame.
use super::{palette, romfs, texture_id, word, BTreeMap, Cartridge, Path, Result, Title};
use crate::ds::unpack;
use zakuro_gpu::texture::{sample_texel, TextureFormat};

const CARD: &str = "Data/Tex/Camp/Status/bust_up/st_bu_pc001.gfnt";
const SHEET: &str = "Tex/stex/StBustup/st_bu_en351.cmp";
const KEY: u64 = 0x6A6C_37C1_4A45_A5B0;
const LEFT: usize = 92;
const COLLAR_END: usize = 90;

fn picture(card: &[u8], sheet: &[u8]) -> Option<zakuro_core::Screen> {
    let end = 28 + 128 * 128;
    if card.len() != end + 512
        || !card.starts_with(b"GFNT")
        || word(card, 4)? as usize != card.len()
        || (word(card, 12)?, word(card, 16)?, word(card, 20)?) != (4, 4, 4)
        || sheet.len() != 128 + 256 * 256
        || !sheet.starts_with(b"STEX")
        || (word(sheet, 12)?, word(sheet, 16)?) != (256, 256)
        || word(sheet, 24)? != 0x675b
        || word(sheet, 32)? != 128
        || texture_id(&sheet[128..]) != KEY
    {
        return None;
    }
    let colors = palette(&card[end..]);
    let mut out = Vec::with_capacity(256 * 256 * 4);
    for y in 0..256 {
        for x in 0..256 {
            let original = sample_texel(
                &sheet[128..],
                TextureFormat::Etc1A4,
                256,
                x as u32,
                y as u32,
            );
            // Partial coverage along the outline contains the DS backdrop.
            // Stop at the gold collar seam, before the cropped arms and helmet.
            let pixel = if y < COLLAR_END && (LEFT..LEFT + 128).contains(&x) && original[3] == 255 {
                colors[card[28 + y * 128 + x - LEFT] as usize]
            } else {
                original
            };
            out.extend_from_slice(&pixel);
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
    let image = picture(&card, &sheet).ok_or("Unexpected protagonist portrait")?;
    let name = "protagonist.png";
    crate::save(&dir.join(name), &image)?;
    if files.insert(KEY, name.into()).is_some() {
        return Err("Ambiguous protagonist portrait".into());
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
        let (rgba, _, _) = picture(&card, &sheet).unwrap();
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
}
