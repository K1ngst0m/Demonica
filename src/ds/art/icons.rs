//! The field party strip shades rows 0..8 of each 32-square RGB8 sheet.
//! Keep the DS 32x16 frame centered below the nameplate at its native aspect.
//! Filenames use art IDs, independent of the demon's table index.
use super::{palette, romfs, texture_id, word, BTreeMap, Cartridge, Path, Result, Title};

fn picture(g: &[u8]) -> Option<zakuro_core::Screen> {
    if g.len() != 28 + 512 + 64
        || !g.starts_with(b"GFNT")
        || word(g, 4) != Some(g.len() as u32)
        || word(g, 12) != Some(4)
        || word(g, 16) != Some(2)
        || word(g, 20) != Some(1)
    {
        return None;
    }
    let colors = palette(&g[540..]);
    let mut image = vec![0; 32 * 32 * 4];
    for (out, &index) in image[12 * 32 * 4..].chunks_exact_mut(4).zip(&g[28..540]) {
        out.copy_from_slice(colors.get(..32)?.get(usize::from(index))?);
    }
    Some((image.into(), 32, 32))
}

fn key(stex: &[u8]) -> Option<u64> {
    if stex.len() != 128 + 32 * 32 * 3
        || !stex.starts_with(b"STEX")
        || word(stex, 12) != Some(32)
        || word(stex, 16) != Some(32)
        || word(stex, 20) != Some(0x1401)
        || word(stex, 24) != Some(0x6754)
        || word(stex, 28) != Some(32 * 32 * 3)
        || word(stex, 32) != Some(128)
    {
        return None;
    }
    Some(texture_id(&stex[128..]))
}

pub(super) fn mount(
    ds: &Cartridge,
    game: &Title,
    dir: &Path,
    files: &mut BTreeMap<u64, String>,
) -> Result<()> {
    // Several later IDs share a texture between the recruit and the
    // boss fight. Register a shared key once, only where both editions
    // agree on the aliases. Asura (300/329) and McClane (295/347/348)
    // each have distinct DS art behind a single Redux key. Leave those
    // alone, along with Redux-only aliases and Jack and Ryan's faces.
    for id in (1..=291).chain([
        292, 293, 294, 296, 297, 298, 299, 301, 302, 303, 304, 305, 306, 309, 311, 312, 313, 316,
        317, 318, 319, 320, 321, 322, 323, 324, 325, 333, 334, 335, 336, 345, 350,
    ]) {
        let path = format!("Tex/stex/CharIcon/icon_en{id:03}.stex");
        let hash =
            key(romfs(game, &path)?).ok_or_else(|| format!("Unsupported Redux icon {path}"))?;
        let name = format!("icon{id:03}.png");
        if files.insert(hash, name.clone()).is_some() {
            return Err(format!("Ambiguous DS icon mapping for {id}").into());
        }
        let raw = ds.packed(&format!("Data/Tex/Common/CharIcon/icon_en{id:03}.gfnt"))?;
        let image = picture(&raw).ok_or_else(|| format!("Invalid DS icon {id}"))?;
        crate::save(&dir.join(name), &image)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_keeps_original_extent_and_rejects_missing_colors() {
        let mut g = vec![0; 604];
        g[..4].copy_from_slice(b"GFNT");
        for (off, value) in [(4, 604u32), (12, 4), (16, 2), (20, 1)] {
            g[off..off + 4].copy_from_slice(&value.to_le_bytes());
        }
        g[540..544].copy_from_slice(&[255, 127, 31, 0]);
        g[28] = 1;
        g[539] = 1;
        let (rgba, w, h) = picture(&g).unwrap();
        assert_eq!((w, h), (32, 32));
        for (i, p) in rgba.chunks_exact(4).enumerate() {
            assert_eq!(
                p,
                if i == 12 * 32 || i == 28 * 32 - 1 {
                    [255, 0, 0, 255]
                } else {
                    [0; 4]
                }
            );
        }
        g[539] = 32;
        assert!(picture(&g).is_none());
        assert!(picture(&g[..603]).is_none());
    }

    #[test]
    #[ignore = "requires the player's BMTE and AJ9E cartridges"]
    fn translated_icons_match_the_live_materials() -> Result<()> {
        let ds = Cartridge::open(Path::new(
            &std::env::var_os("DEMONICA_TEST_DS").ok_or("Missing DEMONICA_TEST_DS")?,
        ))?;
        let game = Title::load(Path::new(
            &std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing DEMONICA_TEST_REDUX")?,
        ))?;
        let dir = tempfile::tempdir()?;
        let mut entries = BTreeMap::new();
        mount(&ds, &game, dir.path(), &mut entries)?;
        assert_eq!(entries.len(), 324);
        assert_eq!(entries[&0x16b1_d797_93ea_3874], "icon111.png");
        assert_eq!(entries[&0xefb7_1867_a0e3_3177], "icon128.png");
        let icon = |id: usize| -> Result<u64> {
            let path = format!("Tex/stex/CharIcon/icon_en{id:03}.stex");
            key(romfs(&game, &path)?).ok_or_else(|| format!("Invalid icon {id}").into())
        };
        // Check every alternate material, including the story allies.
        let mut matched = 0;
        for id in 292..=500 {
            let canonical = match id {
                310 => 301,
                314 => 335,
                326 => 324,
                327 => 297,
                328 => 299,
                330 => 292,
                331 => 296,
                332 => 309,
                337 => 311,
                338 | 349 => 306,
                339 => 333,
                340 => 334,
                341 => 336,
                295 | 300 | 307 | 308 | 315 | 329 | 342..=344 | 346..=348 | 351.. => {
                    assert!(!entries.contains_key(&icon(id)?), "unexpected icon {id}");
                    continue;
                }
                _ => id,
            };
            let name = format!("icon{canonical:03}.png");
            assert_eq!(entries[&icon(id)?], name);
            if id != canonical {
                let original =
                    |n| ds.packed(&format!("Data/Tex/Common/CharIcon/icon_en{n:03}.gfnt"));
                assert_eq!(original(id)?, original(canonical)?);
            }
            matched += 1;
        }
        assert_eq!(matched, 47);
        Ok(())
    }
}
