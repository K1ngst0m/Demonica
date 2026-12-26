//! Reuse Redux item IDs, animations and recipes. Each equipment
//! class has room for 50 items on DS and 64 in Redux, with a new 32-byte
//! animation name before the original 80-byte record.
use super::{events::verify, records, Result};

pub(super) const TABLE: &str = "Item/ItemTable.tbb";

// Amrita Soda and Shower keep their IDs. Preserve the Redux references
// before the price pair and the extra field following it.
fn amrita_prices(ds: &[u8], game: &mut [u8]) -> Result<()> {
    let old = records(ds, 1, 56, 60 * 56)?;
    let new = records(game, 1, 60, 80 * 60)?;
    for slot in [24usize, 25] {
        let src = &ds[old + 56 * slot..][..56];
        let dst = &mut game[new + 60 * slot..][..60];
        if &src[..4] != b"recv"
            || src[32..34] != (51 + slot as u16).to_le_bytes()
            || src[..44] != dst[..44]
        {
            return Err("Incompatible Amrita record".into());
        }
        dst[48..56].copy_from_slice(&src[48..56]);
    }
    Ok(())
}

// The shared sub-apps retain their slot in table 3 even though their
// item IDs moved by 20. The category and description index can differ.
fn sub_app_prices(ds: &[u8], game: &mut [u8]) -> Result<()> {
    let old = records(ds, 3, 16, 100 * 16)?;
    let new = records(game, 3, 16, 128 * 16)?;
    for slot in [41usize, 46, 52, 60, 61, 78, 79, 80, 81, 82, 89] {
        let src = &ds[old + 16 * slot..][..16];
        let dst = &mut game[new + 16 * slot..][..16];
        if src[..2] != (111 + slot as u16).to_le_bytes()
            || dst[..2] != (131 + slot as u16).to_le_bytes()
            || src[2..4] != [2, 13]
            || dst[2] != 2
            || src[4..6] != dst[4..6]
            || src[12..] != dst[12..]
        {
            return Err("Incompatible sub-app record".into());
        }
        dst[8..12].copy_from_slice(&src[8..12]);
    }
    Ok(())
}

pub(super) fn translate(ds: &[u8], mut game: Vec<u8>) -> Result<Vec<u8>> {
    verify(
        ds,
        "993ab26ee86429d286955089d4456f8a84b7f5cefbe0ea4a6d79e358b4505236",
    )?;
    verify(
        &game,
        "10e4305654fb8794b95d365e3d545ab4a53d40f49a510c56f672fddac437d3f6",
    )?;
    let old = records(ds, 2, 80, 200 * 80)?;
    let new = records(&game, 2, 112, 256 * 112)?;

    // Only matching, named weapons with changed parameters. In particular
    // DS slot 9 was unused and became Benny's Knife. Slot 47 changed name.
    let swords = [
        1, 3, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15, 16, 17, 19, 20, 21, 22, 23, 24, 25, 26, 28, 30,
        31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 46, 48, 49,
    ];
    let vests = [1, 11, 15, 21, 27, 45, 46];
    let rings = [0, 9];
    for (class, slots) in [
        (0usize, swords.as_slice()),
        (2, vests.as_slice()),
        (3, rings.as_slice()),
    ] {
        for &slot in slots {
            let i = class * 50 + slot;
            let j = class * 64 + slot;
            let src = &ds[old + i * 80..][..80];
            let dst = &mut game[new + j * 112 + 32..][..80];
            if src[..2] != (211 + i as u16).to_le_bytes()
                || dst[..2] != (259 + j as u16).to_le_bytes()
                || src[2..4] != [3 + class as u8, class as u8]
                || dst[2..4] != src[2..4]
            {
                return Err("Unexpected equipment class or ID".into());
            }
            match (class, slot) {
                (0, _) => {
                    dst[4] = src[4]; // weapon strength
                    dst[14] = src[14]; // per-hit power
                }
                (2, _) => {
                    dst[5..7].copy_from_slice(&src[5..7]); // defence
                    dst[28..40].copy_from_slice(&src[28..40]); // elemental affinities
                }
                (3, 0) => dst[21..23].copy_from_slice(&src[21..23]), // Plain Ring
                (3, 9) => dst[41] = src[41],                         // Spell Ring
                _ => return Err("Unexpected equipment slot".into()),
            }
            // Bytes 70..72 are edition-specific references.
            if src[2..70] != dst[2..70] || src[72..] != dst[72..] {
                return Err("Incompatible equipment parameters".into());
            }
        }
    }
    amrita_prices(ds, &mut game)?;
    sub_app_prices(ds, &mut game)?;
    Ok(game)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ds::{romfs, rules::word, Cartridge};
    use std::path::Path;
    use zakuro_fs::Title;

    #[test]
    #[ignore = "requires the player's BMTE and AJ9E cartridges"]
    fn translated_equipment_keeps_new_items_and_recipes_intact() -> Result<()> {
        let ds = Cartridge::open(Path::new(
            &std::env::var_os("DEMONICA_TEST_DS").ok_or("Missing DS test image")?,
        ))?;
        let title = Title::load(Path::new(
            &std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing Redux test image")?,
        ))?;
        let base = romfs(&title, TABLE)?;
        let old = ds.packed("Data/Item/ItemTable.cmp")?;
        let result = translate(&old, base.to_vec())?;
        verify(
            &result,
            "a3a87c429334fc2d0750e3c8e552c84bb3cf90bd0d801024428503efe73b5f15",
        )?;
        assert_eq!(
            base.iter().zip(&result).filter(|(a, b)| a != b).count(),
            127
        );
        let start = records(base, 2, 112, 256 * 112)?;
        let heat = start + 112 + 32;
        assert_eq!((result[heat + 4], result[heat + 14]), (23, 100));
        assert_eq!(result[heat + 72..heat + 76], 860u32.to_le_bytes());
        let plain = start + 192 * 112 + 32;
        assert_eq!(result[plain + 21..plain + 23], [1, 1]);
        assert_eq!(result[plain + 9 * 112 + 41], 4);
        for slot in [0, 9, 45, 47, 64, 128, 130, 193, 202] {
            let a = start + slot * 112;
            assert_eq!(base[a..a + 112], result[a..a + 112]);
        }
        let items = records(base, 1, 60, 80 * 60)?;
        for (slot, buy, sell) in [(24, 10_000, 5_000), (25, 25_000, 12_500)] {
            let k = items + slot * 60;
            assert_eq!(word(&result, k + 48)?, buy);
            assert_eq!(word(&result, k + 52)?, sell);
            assert_eq!(base[k..k + 48], result[k..k + 48]);
            assert_eq!(base[k + 56..k + 60], result[k + 56..k + 60]);
        }
        let apps = records(base, 3, 16, 128 * 16)?;
        for slot in 0..128 {
            let k = apps + slot * 16;
            let price = match slot {
                41 | 52 | 60 | 61 => 4500,
                46 | 78..=82 | 89 => 2000,
                _ => word(base, k + 8)?,
            };
            assert_eq!(word(&result, k + 8)?, price);
            assert_eq!(base[k..k + 8], result[k..k + 8]);
            assert_eq!(base[k + 12..k + 16], result[k + 12..k + 16]);
        }
        assert!(translate(&old, result).is_err());
        Ok(())
    }
}
