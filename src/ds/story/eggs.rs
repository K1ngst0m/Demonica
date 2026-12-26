//! Neutral returns to Bootes 7F during mission 33.
use super::{flow, instructions, op, trigger, verify, word, Result};

pub(super) const FLOOR: &str = "Event/DUN02_07F.bin";

pub(super) fn translate(ds: &[u8], mut file: Vec<u8>) -> Result<Vec<u8>> {
    verify(
        ds,
        "5de8427803eebd290af6fabbc5d4e383b20ab483b7d77c2beb4d19801417d41a",
    )?;
    verify(
        &file,
        "494f31d2f230d1e4c4200633b9185569e128ac91b3d06d326eb2bb5f4116d475",
    )?;
    for b in [ds, &file] {
        trigger(b, 3, "ES_N814", [37, 8], 0x540, 0x545)?;
    }
    let old = ds[instructions(ds, 1273)?].as_chunks::<4>().0;
    let range = instructions(&file, 1412)?;
    let w = file[range.clone()].as_chunks::<4>().0;
    let f = flow(&file)?;
    let labels = f + word(&file, f + 60)?;
    // Both scripts branch to label 30 on a non-winning return from battle 49.
    // The item identifiers changed, but the objective and completion call agree.
    if old[926..934] != w[1090..1098]
        || old[1087..1090] != [op(29, 1), op(29, 1371), op(8, 105)]
        || old[1095..1098] != [op(29, 1), op(29, 1361), op(8, 105)]
        || w[993..996] != [op(29, 1), op(29, 1621), op(8, 105)]
        || w[1139..1142] != [op(29, 1), op(29, 1611), op(8, 105)]
        || w[1238..1244] != old[1100..1106]
        || word(&file, labels + 30 * 32 + 24)? != 1245
    {
        return Err("Unexpected neutral mission 33 reward sequence".into());
    }
    // No branch enters this interval. Keep the discovery message and sound
    // in place. Move the warhead grant alone to the successful branch just
    // before Cosmic Egg #2, so leaving and losing give neither item.
    file[range].as_chunks_mut::<4>().0[993..1134].rotate_left(3);
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ds::{romfs, Cartridge};
    use std::path::Path;
    use zakuro_fs::Title;

    #[test]
    fn reject_changed_neutral_rewards() {
        assert!(translate(&[], vec![]).is_err());
    }

    #[test]
    #[ignore = "requires the player's BMTE and AJ9E cartridges"]
    fn translated_neutral_rewards_follow_battle_49() -> Result<()> {
        let ds = Cartridge::open(Path::new(
            &std::env::var_os("DEMONICA_TEST_DS").ok_or("Missing DS test image")?,
        ))?;
        let game = Title::load(Path::new(
            &std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing Redux test image")?,
        ))?;
        let old = ds.packed("Data/Event/DUN02_07F.cmp")?;
        let raw = romfs(&game, FLOOR)?;
        let file = translate(&old, raw.to_vec())?;
        verify(
            &file,
            "dac8ef6a328e1b32acbf46451f137446695e1082965288a7ffe0ab905a016fd8",
        )?;
        let range = instructions(&file, 1412)?;
        let before = raw[range.clone()].as_chunks::<4>().0;
        let after = file[range].as_chunks::<4>().0;
        assert_eq!(before[996..1134], after[993..1131]);
        assert_eq!(after[1087..1089], [op(29, 49), op(8, 160)]);
        assert_eq!(after[1094], op(28, 30));
        assert_eq!(after[1131..1134], before[993..996]);
        let f = flow(&file)?;
        let labels = f + word(&file, f + 60)?;
        for i in 0..word(&file, f + 56)? {
            let target = word(&file, labels + i * 32 + 24)?;
            assert!(!(993..1134).contains(&target));
        }
        assert!(translate(&old, file).is_err());
        Ok(())
    }
}
