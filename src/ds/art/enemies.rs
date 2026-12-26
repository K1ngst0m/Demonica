//! Restore DS palette colors only when the entire battle sheet has
//! the same layout and per-texel coverage. The guest still controls
//! every piece, UV, animation frame and shadow.
use super::{palette, romfs, texture_id, word, BTreeMap, Cartridge, Path, Result, Title};
use crate::ds::unpack;
use zakuro_gpu::texture::{sample_texel, TextureFormat};

fn atlas(file: &[u8], sheet: &[u8]) -> Option<zakuro_core::Screen> {
    if !file.starts_with(b"FBIN") || word(file, 4)? != 4 {
        return None;
    }
    let mut at = word(file, 8)? as usize;
    for offset in [12, 16, 20] {
        at = at.checked_add(word(file, offset)? as usize)?;
    }
    let g = file.get(at..)?;
    let w = word(sheet, 12)?;
    let h = word(sheet, 16)?;
    if !matches!(w, 64 | 128 | 256) || !matches!(h, 64 | 128 | 256) {
        return None;
    }
    let n = (w * h) as usize;
    if !g.starts_with(b"GFNT")
        || word(file, 24)? as usize != g.len()
        || word(g, 4)? as usize != g.len()
        || g.len() != 28 + n + 512
        || word(g, 12)? != 4
        || 8u32.checked_shl(word(g, 16)?)? != w
        || 8u32.checked_shl(word(g, 20)?)? != h
        || !sheet.starts_with(b"STEX")
        || word(sheet, 20)? != 0x1401
        || word(sheet, 24)? != 0x6752
        || word(sheet, 28)? != w * h * 4
        || word(sheet, 32)? != 128
        || sheet.len() != 128 + 4 * n
    {
        return None;
    }
    let colors = palette(&g[28 + n..]);
    let mut image = Vec::with_capacity(4 * n);
    for (i, &index) in g[28..28 + n].iter().enumerate() {
        let original = sample_texel(
            &sheet[128..],
            TextureFormat::Rgba8,
            w,
            i as u32 % w,
            i as u32 / w,
        );
        let pixel = colors[index as usize];
        if original[3] != pixel[3]
            || (index != 0 && (0..3).any(|ch| original[ch] >> 3 != pixel[ch] >> 3))
        {
            return None;
        }
        image.extend_from_slice(if index == 0 { &original } else { &pixel });
    }
    Some((image.into(), w, h))
}
pub(super) fn mount(
    ds: &Cartridge,
    game: &Title,
    dir: &Path,
    files: &mut BTreeMap<u64, String>,
) -> Result<()> {
    for id in [
        15, 20, 22, 25, 29, 34, 37, 39, 48, 51, 58, 62, 68, 71, 72, 73, 74, 81, 82, 84, 87, 88, 90,
        99, 103, 105, 109, 110, 116, 117, 118, 120, 124, 125, 126, 128, 138, 147, 154, 155, 159,
        160, 162, 164, 166, 168, 172, 177, 186, 191, 193, 208, 209, 212, 214, 216, 217, 220, 226,
        230, 233, 235, 236, 237, 238, 244, 245, 250, 251, 252, 253, 258, 263, 264, 265, 267, 269,
        270, 271, 273, 274, 276, 278, 280, 295, 299, 319,
    ] {
        let path = format!("Tex/stex/DevilGtix/en{id:03}.cmp");
        let src = ds.packed(&format!("Data/Tex/Enemy/en{id:03}.cmp"))?;
        let sheet = unpack(romfs(game, &path)?).ok_or_else(|| format!("Invalid enemy {path}"))?;
        let image = atlas(&src, &sheet).ok_or_else(|| format!("Mismatched enemy {path}"))?;
        let name = format!("battle{id:03}.png");
        crate::save(&dir.join(&name), &image)?;
        if files.insert(texture_id(&sheet[128..]), name).is_some() {
            return Err(format!("Ambiguous battle texture {id}").into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the player's BMTE and AJ9E cartridges"]
    fn battle_palette_checks_the_full_sheet_before_changing_any_pose() -> Result<()> {
        let ds = Cartridge::open(Path::new(
            &std::env::var_os("DEMONICA_TEST_DS").ok_or("Missing DS")?,
        ))?;
        let game = Title::load(Path::new(
            &std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing Redux")?,
        ))?;
        let dir = tempfile::tempdir()?;
        let mut files = BTreeMap::new();
        mount(&ds, &game, dir.path(), &mut files)?;
        assert_eq!(files.len(), 87);
        assert_eq!(files[&0xaa77_7a38_ad33_76f7], "battle238.png");
        // The first Ouroboros has a separate head and a different
        // ring layout in Redux. Never substitute its DS animation.
        assert!(!files.contains_key(&0x8f4a_f216_6ef2_15b6));
        let src = ds.packed("Data/Tex/Enemy/en238.cmp")?;
        let mut st = unpack(romfs(&game, "Tex/stex/DevilGtix/en238.cmp")?).unwrap();
        let (image, w, h) = atlas(&src, &st).unwrap();
        assert_eq!((w, h), (64, 128));
        let mut changes = 0;
        for (i, rgba) in image.chunks_exact(4).enumerate() {
            let old = sample_texel(
                &st[128..],
                TextureFormat::Rgba8,
                w,
                i as u32 % w,
                i as u32 / w,
            );
            assert_eq!(rgba[3], old[3]);
            if old[3] == 0 {
                assert_eq!(rgba, old);
            }
            changes += usize::from(old != rgba);
        }
        assert_eq!(changes, 1662);
        let last = st.len() - 4;
        st[last] ^= 255;
        assert!(atlas(&src, &st).is_none());
        assert!(atlas(&src[..src.len() - 1], &st).is_none());
        Ok(())
    }
}
