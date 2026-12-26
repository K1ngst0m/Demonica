//! DS and Redux duplicate eight elemental and ten ailment affinities in the party and
//! encounter records. Copy each pair together. Both bytes matter. For
//! example Dis keeps a 125 damage factor but loses its physical weakness.
//! Keep the trailing fields and the Redux extension intact.
use super::{records, Result};

const MATCHED: &[usize] = &[
    32, 59, 75, 293, 341, 344, 346, 347, 348, 349, 351, 352, 359, 362, 380, 398, 411, 468, 469,
    486, 487, 488, 489,
];

// Both engines split each word into a ten-bit factor and a six-bit
// affinity class. Keep both parts, even when only the class differs.
// The final pair at party +94 / enemy +70 is outside the ten ailments.
// Five localizations changed spelling. Check their encounter script
// identifiers in addition to the shared species and stat fields.
const AILMENTS: &[usize] = &[
    20, 36, 37, 38, 40, 47, 51, 52, 59, 68, 72, 73, 77, 84, 92, 93, 95, 121, 128, 129, 130, 132,
    134, 137, 138, 139, 140, 147, 149, 150, 152, 153, 160, 161, 164, 170, 171, 172, 174, 179, 180,
    182, 183, 187, 188, 190, 196, 197, 200, 201, 207, 218, 223, 224, 228, 240, 245, 249, 252, 259,
    260, 261, 262, 264, 269, 270, 271, 272, 273, 275, 280, 281, 283, 284, 285, 291, 292, 293, 294,
    295, 298, 299, 300, 302, 303, 309, 319, 321, 323, 344, 355, 356, 357, 358, 359, 362, 372, 373,
    388, 393,
];

pub(super) fn translate(ds: &[u8], base: &mut [u8]) -> Result<()> {
    let ds_party = records(ds, 0, 100, 491 * 100)?;
    let ds_battle = records(ds, 1, 128, 491 * 128)?;
    let party = records(base, 0, 104, 600 * 104)?;
    let battle = records(base, 1, 136, 600 * 136)?;
    for (ids, stock_at, enemy_at, width) in [(MATCHED, 58, 34, 16), (AILMENTS, 74, 50, 20)] {
        for &id in ids {
            let pos = party + id * 104;
            let enemy = battle + id * 136;
            let a = &ds[ds_party + id * 100..][..100];
            let b = &ds[ds_battle + id * 128..][..128];
            let src = &a[stock_at..][..width];
            let stock_span = pos + stock_at..pos + stock_at + width;
            let enemy_span = enemy + enemy_at..enemy + enemy_at + width;
            // Compare ID, race, level and alignment for party records.
            // Enemy byte 3 after level is edition-specific for scripted bosses.
            if a[..2] != (id as u16).to_le_bytes()
                || b[..2] != a[..2]
                || a[..6] != base[pos..pos + 6]
                || b[..3] != base[enemy..enemy + 3]
                || (matches!(id, 52 | 68 | 190 | 196 | 245)
                    && (a[8..74] != base[pos + 8..pos + 74]
                        || b[108..124] != base[enemy + 112..enemy + 128]))
                || src != &b[enemy_at..][..width]
                || base[stock_span.clone()] != base[enemy_span.clone()]
            {
                return Err(format!("Mismatched affinity records for species #{id}").into());
            }
            base[stock_span].copy_from_slice(src);
            base[enemy_span].copy_from_slice(src);
        }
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
            "bb22022bde3a2787913bf26e8dddc3a266a50cab96559d4de02318c091d0f599",
        )?;
        assert_eq!(
            original.iter().zip(&result).filter(|(a, b)| a != b).count(),
            508
        );
        let stock = records(&result, 0, 104, 600 * 104)?;
        let battle = records(&result, 1, 136, 600 * 136)?;
        let dis = stock + 59 * 104 + 58;
        assert_eq!(&original[dis..dis + 4], &[125, 8, 125, 8]);
        assert_eq!(&result[dis..dis + 4], &[125, 0, 125, 8]);
        // Kin-Ki loses Stone immunity. Rage is unchanged. Only recruitable
        // Morax and Moloch lose Fear immunity, not either boss record.
        for (start, stride, at) in [(stock, 104, 74), (battle, 136, 50)] {
            let kin = start + 262 * stride + at;
            assert_eq!(&original[kin + 10..kin + 12], &[100, 4]);
            assert_eq!(&result[kin + 10..kin + 12], &[100, 0]);
            assert_eq!(&result[kin + 18..kin + 20], &[100, 0]);
            for id in [388, 393] {
                let fear = start + id * stride + at + 12;
                assert_eq!(&original[fear..fear + 2], &[0, 4]);
                assert_eq!(&result[fear..fear + 2], &[100, 0]);
            }
        }
        for (id, slot, before, after) in [
            (93, 3, 0x0464u16, 0x092cu16),
            (188, 6, 0x0464, 0x092c),
            (218, 9, 0x092c, 0x012c),
            (240, 1, 0x092c, 0x012c),
            (362, 1, 0x0064, 0x0864),
            (373, 5, 0x0019, 0x0819),
        ] {
            for offset in [stock + id * 104 + 74, battle + id * 136 + 50] {
                let word = offset + slot * 2;
                assert_eq!(original[word..word + 2], before.to_le_bytes());
                assert_eq!(result[word..word + 2], after.to_le_bytes());
            }
        }
        // Even Alciel's differing nineteenth word must remain native.
        for id in [27, 28, 79, 256, 296, 305, 306, 399, 400, 406, 490] {
            let a = stock + id * 104;
            let b = battle + id * 136;
            assert_eq!(original[a..a + 104], result[a..a + 104]);
            assert_eq!(original[b..b + 136], result[b..b + 136]);
        }
        let ds_stock = records(old, 0, 100, 491 * 100)?;
        let mut changed = 0;
        assert_eq!(AILMENTS.len(), 100);
        assert!(AILMENTS.windows(2).all(|pair| pair[0] < pair[1]));
        for &id in AILMENTS {
            let src = ds_stock + id * 100 + 74;
            let a = stock + id * 104 + 74;
            let b = battle + id * 136 + 50;
            assert_ne!(original[a..a + 20], result[a..a + 20]);
            assert_eq!(old[src..src + 20], result[a..a + 20]);
            assert_eq!(result[a..a + 20], result[b..b + 20]);
            changed += (a..a + 20)
                .step_by(2)
                .filter(|&i| original[i..i + 2] != result[i..i + 2])
                .count();
        }
        assert_eq!(changed, 196);
        let mut renamed = original.to_vec();
        renamed[battle + 245 * 136 + 112] ^= 1;
        assert!(translate(old, &mut renamed).is_err());
        let mut broken = original.to_vec();
        broken[battle + 262 * 136 + 60] ^= 1;
        assert!(translate(old, &mut broken).is_err());
        result[dis + 1] = 8;
        assert!(translate(old, &mut result).is_err());
        Ok(())
    }
}
