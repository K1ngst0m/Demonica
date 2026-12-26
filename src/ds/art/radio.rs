//! The communicator shows both portraits and mission illustrations. Each Redux sheet
//! contains the frame, including its transparent corners and padded edges.
use super::{palette, romfs, texture_id, word, BTreeMap, Cartridge, Path, Result, Title};
use zakuro_gpu::texture::{sample_texel, TextureFormat};

fn sheet(stex: &[u8]) -> Option<&[u8]> {
    (stex.len() == 128 + 256 * 128 * 2
        && stex.starts_with(b"STEX")
        && word(stex, 12) == Some(256)
        && word(stex, 16) == Some(128)
        && word(stex, 20) == Some(0x8034)
        && word(stex, 24) == Some(0x6752)
        && word(stex, 28) == Some(256 * 128 * 2)
        && word(stex, 32) == Some(128))
    .then(|| &stex[128..])
}

fn picture(g: &[u8], frame: &[u8]) -> Option<zakuro_core::Screen> {
    if g.len() != 28 + 128 * 64 + 512
        || !g.starts_with(b"GFNT")
        || word(g, 4) != Some(g.len() as u32)
        || word(g, 12) != Some(4)
        || word(g, 16) != Some(4)
        || word(g, 20) != Some(3)
        || g[28..8220].contains(&0)
    {
        return None;
    }
    let colors = palette(&g[8220..]);
    let mut pixels = vec![0; 512 * 256 * 4];
    // At twice the sheet resolution each DS pixel is exactly 3x3.
    // Extend the side columns by one DS pixel and trim two bottom rows
    // so helmets stay visible in the 195x93 window.
    for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % 512, i / 512);
        let (u, v) = (x / 2, y / 2);
        let inside = match v {
            6 | 98 => (5..198).contains(&u),
            7..=97 => (4..199).contains(&u),
            _ => false,
        };
        let rgba = if inside {
            let col = (x.saturating_sub(11) / 3).min(127);
            let row = (y - 12) / 3;
            colors[usize::from(g[28 + row * 128 + col])]
        } else {
            sample_texel(frame, TextureFormat::Rgba5551, 256, u as u32, v as u32)
        };
        pixel.copy_from_slice(&rgba);
    }
    Some((pixels.into(), 512, 256))
}

pub(super) fn mount(
    ds: &Cartridge,
    game: &Title,
    dir: &Path,
    files: &mut BTreeMap<u64, String>,
) -> Result<()> {
    let mut add = |id: u16, source: u16, path: String, first: bool| -> Result<()> {
        let name = format!("radio{id}.png");
        let raw =
            sheet(romfs(game, &path)?).ok_or_else(|| format!("Unsupported radio sheet {path}"))?;
        if first {
            let g = ds.packed(&format!("Data/Tex/Event/CUT/{source}.cmp"))?;
            let image = picture(&g, raw).ok_or_else(|| format!("Invalid DS CUT {source}"))?;
            crate::save(&dir.join(&name), &image)?;
        }
        if files.insert(texture_id(raw), name).is_some() {
            return Err(format!("Ambiguous radio sheet {path}").into());
        }
        Ok(())
    };
    // DS CUT reverses Jimenez and Zelenin's helmet variants relative to
    // BUST. Leave signal interference, wounds and ETC1A4 variants alone.
    for (id, source, folder, count) in [
        (601, 601, "goa", 4),
        (611, 611, "goa", 3),
        (681, 681, "goa", 3),
        (602, 682, "jimenez", 9),
        (612, 612, "jimenez", 3),
        (682, 602, "jimenez", 8),
        (603, 683, "zelenin", 10),
        (613, 613, "zelenin", 3),
        (683, 603, "zelenin", 10),
        (604, 604, "common", 1),
        (667, 667, "common", 1),
    ] {
        for n in 1..=count {
            if id == 611 && n == 2 {
                continue;
            }
            let path = format!("Tex/stex/ConnectChar2D/{folder}/cutin_{id}_{n:02}.stex");
            add(id, source, path, n == 1)?;
        }
    }
    // Unnumbered sheets. The two helmets are the squads, distinct from
    // Captain Jack and Ryan. Items 752, 761 and 771 reuse the 751 texture.
    for id in [
        617, 685, 701, 702, 703, 711, 712, 721, 722, 724, 731, 732, 733, 742, 751, 772, 773, 774,
        775, 783, 801, 802, 803, 804, 805, 806, 808, 809,
    ] {
        let folder = if id < 700 { "common" } else { "item" };
        let path = format!("Tex/stex/ConnectChar2D/{folder}/cutin_{id}.stex");
        add(id, id, path, true)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radio_preserves_the_frame_and_trims_only_the_lower_edge() {
        let mut g = vec![1; 8732];
        g[..4].copy_from_slice(b"GFNT");
        for (at, value) in [(4, 8732u32), (12, 4), (16, 4), (20, 3)] {
            g[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        g[8222..8226].copy_from_slice(&[31, 0, 224, 3]);
        g[28 + 62 * 128..8220].fill(2);
        let frame = vec![255; 256 * 128 * 2];
        let (data, w, h) = picture(&g, &frame).unwrap();
        assert_eq!((w, h), (512, 256));
        let pixel = |x: usize, y: usize| &data[(y * 512 + x) * 4..][..4];
        for (x, y) in [(9, 12), (397, 13), (8, 197), (200, 198)] {
            assert_eq!(pixel(x, y), [255; 4]);
        }
        for (x, y) in [(10, 12), (397, 14), (8, 195), (395, 197)] {
            assert_eq!(pixel(x, y), [255, 0, 0, 255]);
        }
        g[28] = 0;
        assert!(picture(&g, &frame).is_none());
        assert!(sheet(&frame).is_none());
    }

    #[test]
    #[ignore = "requires the player's BMTE and AJ9E cartridges"]
    fn radio_matches_the_two_delphinus_calls_and_preserves_interference() -> Result<()> {
        let ds = Cartridge::open(Path::new(
            &std::env::var_os("DEMONICA_TEST_DS").ok_or("Missing DEMONICA_TEST_DS")?,
        ))?;
        let game = Title::load(Path::new(
            &std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing DEMONICA_TEST_REDUX")?,
        ))?;
        let dir = tempfile::tempdir()?;
        let mut files = BTreeMap::new();
        mount(&ds, &game, dir.path(), &mut files)?;
        assert_eq!(files.len(), 82);
        for id in [617, 685, 722, 733, 772, 775, 809] {
            let folder = if id < 700 { "common" } else { "item" };
            let path = format!("Tex/stex/ConnectChar2D/{folder}/cutin_{id}.stex");
            let key = texture_id(sheet(romfs(&game, &path)?).unwrap());
            assert_eq!(files[&key], format!("radio{id}.png"));
        }
        let alias = ds.packed("Data/Tex/Event/CUT/751.cmp")?;
        for id in [752, 761, 771] {
            let path = format!("Tex/stex/ConnectChar2D/item/cutin_{id}.stex");
            let key = texture_id(sheet(romfs(&game, &path)?).unwrap());
            assert_eq!(files[&key], "radio751.png");
            assert_eq!(ds.packed(&format!("Data/Tex/Event/CUT/{id}.cmp"))?, alias);
        }
        for key in [
            "common/cutin_667_02",
            "common/cutin_668",
            "jackforce/cutin_605_01",
        ] {
            let path = format!("Tex/stex/ConnectChar2D/{key}.stex");
            let raw = sheet(romfs(&game, &path)?).unwrap();
            assert!(!files.contains_key(&texture_id(raw)));
        }
        assert_eq!(files[&0x7912_f964_aa51_4ac3], "radio683.png");
        assert_eq!(files[&0x598f_bd92_78c5_b67f], "radio604.png");
        for key in [
            0xb3f6_f3a3_0b1a_c832,
            0x1d51_afe5_5356_6d87,
            0x51ea_7d4d_9c54_7b88,
            0x15d6_d67e_46e6_2804,
        ] {
            assert!(!files.contains_key(&key));
        }
        Ok(())
    }
}
