//! Full figures use the same pixel grid in both releases. The DS sheet
//! puts a separate shadow below each actor. Redux centers the figure and
//! includes the translucent shadow beneath the feet, so match the complete body mask before swapping.
use super::{palette, romfs, texture_id, word, BTreeMap, Cartridge, Path, Result, Title};
use crate::ds::unpack;
use zakuro_gpu::texture::{sample_texel, TextureFormat};

fn picture(g: &[u8], st: &[u8]) -> Option<zakuro_core::Screen> {
    if g.len() != 28 + 8192 + 512
        || !g.starts_with(b"GFNT")
        || word(g, 4) != Some(g.len() as u32)
        || word(g, 12) != Some(4)
        || word(g, 16) != Some(3)
        || word(g, 20) != Some(4)
        || st.len() != 128 + 8192
        || !st.starts_with(b"STEX")
        || word(st, 12) != Some(64)
        || word(st, 16) != Some(128)
        || word(st, 20) != Some(0x1401)
        || word(st, 24) != Some(0x675b)
        || word(st, 28) != Some(8192)
        || word(st, 32) != Some(128)
    {
        return None;
    }
    let colors = palette(&g[8220..]);
    let pixels = &g[28..8220];
    let body = |i: usize| !matches!(pixels[i], 0 | 255);
    let mut out = vec![0; 8192 * 4];
    let mut mask = [false; 8192];
    for (i, value) in mask.iter_mut().enumerate() {
        let rgba = sample_texel(
            &st[128..],
            TextureFormat::Etc1A4,
            64,
            (i % 64) as u32,
            (i / 64) as u32,
        );
        out[i * 4..][..4].copy_from_slice(&rgba);
        *value = rgba[3] >= 128;
    }
    let origin = |visible: &dyn Fn(usize) -> bool| {
        let mut indices = (0..8192).filter(|&i| visible(i));
        let first = indices.next()?;
        Some((
            indices.fold(first % 64, |left, i| left.min(i % 64)),
            first / 64,
        ))
    };
    let (sx, sy) = origin(&body)?;
    let (tx, ty) = origin(&|i| mask[i])?;
    for (i, &index) in pixels.iter().enumerate().filter(|&(i, _)| body(i)) {
        let x = i % 64 - sx + tx;
        let y = i / 64 - sy + ty;
        let dest = y * 64 + x;
        if x >= 64 || y >= 128 || !mask[dest] {
            return None;
        }
        mask[dest] = false;
        out[dest * 4..][..3].copy_from_slice(&colors[usize::from(index)][..3]);
    }
    if mask.contains(&true) {
        return None;
    }
    Some((out.into(), 64, 128))
}

pub(super) fn mount(
    ds: &Cartridge,
    game: &Title,
    dir: &Path,
    files: &mut BTreeMap<u64, String>,
) -> Result<()> {
    // Some characters also have poses with no counterpart on DS.
    for id in [
        601, 602, 603, 605, 606, 608, 609, 610, 613, 617, 618, 619, 620, 621, 622, 623, 624, 625,
        626, 627, 628, 629, 630, 631, 632, 633, 651, 653, 654, 655, 656, 657, 658, 659, 662, 682,
        683, 685, 686, 687, 688, 689, 690, 692, 693, 694, 696, 697, 698, 703, 704, 705,
    ] {
        let suffix = match id {
            603 | 606 | 613 | 617 | 654 | 682 | 692 => "_01",
            _ => "",
        };
        let raw = ds.packed(&format!("Data/Tex/Event/2DCH/ch{id}.cmp"))?;
        let path = format!("Tex/stex/Char/ch{id}{suffix}.cmp");
        let st = unpack(romfs(game, &path)?).ok_or_else(|| format!("Invalid actor {path}"))?;
        let image = picture(&raw, &st).ok_or_else(|| format!("Unexpected pose in {path}"))?;
        let name = format!("actor{id}.png");
        crate::save(&dir.join(&name), &image)?;
        if files.insert(texture_id(&st[128..]), name).is_some() {
            return Err(format!("Ambiguous actor {path}").into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the player's BMTE and AJ9E cartridges"]
    fn actor_masks_cover_the_standing_pose_and_exclude_actions() -> Result<()> {
        let ds = Cartridge::open(Path::new(
            &std::env::var_os("DEMONICA_TEST_DS").ok_or("Missing DEMONICA_TEST_DS")?,
        ))?;
        let game = Title::load(Path::new(
            &std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing DEMONICA_TEST_REDUX")?,
        ))?;
        let dir = tempfile::tempdir()?;
        let mut entries = BTreeMap::new();
        mount(&ds, &game, dir.path(), &mut entries)?;
        assert_eq!(entries.len(), 52);
        assert_eq!(entries[&0x4d7f_8268_63a6_a1ea], "actor682.png");
        assert!(!entries.contains_key(&0xce5c_dcb8_db2c_2d6f));
        let g = ds.packed("Data/Tex/Event/2DCH/ch682.cmp")?;
        let pose = |n| -> Result<Vec<u8>> {
            let path = format!("Tex/stex/Char/ch682_0{n}.cmp");
            unpack(romfs(&game, &path)?).ok_or_else(|| "Invalid actor sheet".into())
        };
        let (data, _, _) = picture(&g, &pose(1)?).unwrap();
        assert_eq!(data.chunks_exact(4).filter(|p| p[3] == 255).count(), 1668);
        assert_eq!(data.chunks_exact(4).filter(|p| p[3] == 102).count(), 140);
        let original = pose(1)?;
        for (i, pixel) in data.chunks_exact(4).enumerate() {
            let texel = sample_texel(
                &original[128..],
                TextureFormat::Etc1A4,
                64,
                (i % 64) as u32,
                (i / 64) as u32,
            );
            assert_eq!(pixel[3], texel[3]);
            if texel[3] < 128 {
                assert_eq!(pixel, texel);
            }
        }
        assert!(picture(&g, &pose(2)?).is_none());
        assert!(picture(&g, &pose(4)?).is_none());
        Ok(())
    }
}
