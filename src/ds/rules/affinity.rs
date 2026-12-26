//! DS and Redux duplicate each elemental affinity in the party and
//! encounter records. Copy each pair together. Both bytes matter. For
//! example Dis keeps a 125 damage factor but loses its physical weakness.
//! Disease resistance and the extended Redux fields have their own layout.
use super::{records, Result};

const MATCHED: &[usize] = &[
    32, 59, 75, 293, 341, 344, 346, 347, 348, 349, 351, 352, 359, 362, 380, 398, 411, 468, 469,
    486, 487, 488, 489,
];

pub(super) fn translate(ds: &[u8], base: &mut [u8]) -> Result<()> {
    let ds_party = records(ds, 0, 100, 491 * 100)?;
    let ds_battle = records(ds, 1, 128, 491 * 128)?;
    let party = records(base, 0, 104, 600 * 104)?;
    let battle = records(base, 1, 136, 600 * 136)?;
    for &id in MATCHED {
        let pos = party + id * 104;
        let enemy = battle + id * 136;
        let a = &ds[ds_party + id * 100..][..100];
        let b = &ds[ds_battle + id * 128..][..128];
        // Compare ID, race, level and alignment for party records.
        // Enemy byte 3 after level is edition-specific for scripted bosses.
        if a[..2] != (id as u16).to_le_bytes()
            || b[..2] != a[..2]
            || a[..6] != base[pos..pos + 6]
            || b[..3] != base[enemy..enemy + 3]
            || a[58..74] != b[34..50]
            || base[pos + 58..pos + 74] != base[enemy + 34..enemy + 50]
        {
            return Err(format!("Mismatched affinity records for species #{id}").into());
        }
        base[pos + 58..pos + 74].copy_from_slice(&a[58..74]);
        base[enemy + 34..enemy + 50].copy_from_slice(&b[34..50]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ds::{romfs, Cartridge};
    use std::path::Path;
    use zakuro_fs::Title;

    #[test]
    #[ignore = "requires the player's BMTE and AJ9E cartridges"]
    fn translated_affinities_match_both_tables_without_importing_unused_ids() -> Result<()> {
        let ds = Cartridge::open(Path::new(
            &std::env::var_os("DEMONICA_TEST_DS").ok_or("Missing DEMONICA_TEST_DS")?,
        ))?;
        let game = Title::load(Path::new(
            &std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing DEMONICA_TEST_REDUX")?,
        ))?;
        let old = ds.file("Data/Enemy/NKMBaseTable.tbb")?;
        let original = romfs(&game, super::super::BASE)?;
        let mut result = original.to_vec();
        translate(old, &mut result)?;
        crate::ds::events::verify(
            &result,
            "901a3c059fb763e5b9fb42bacbaaae84d751d52f6d23d57cdd9a7a9fffadef8b",
        )?;
        assert_eq!(
            original.iter().zip(&result).filter(|(a, b)| a != b).count(),
            72
        );
        let stock = records(&result, 0, 104, 600 * 104)?;
        let battle = records(&result, 1, 136, 600 * 136)?;
        let dis = stock + 59 * 104 + 58;
        assert_eq!(&original[dis..dis + 4], &[125, 8, 125, 8]);
        assert_eq!(&result[dis..dis + 4], &[125, 0, 125, 8]);
        for id in [27, 28, 256, 296, 305, 306, 399, 400, 490] {
            let a = stock + id * 104;
            let b = battle + id * 136;
            assert_eq!(original[a..a + 104], result[a..a + 104]);
            assert_eq!(original[b..b + 136], result[b..b + 136]);
        }
        result[dis + 1] = 8;
        assert!(translate(old, &mut result).is_err());
        Ok(())
    }
}
