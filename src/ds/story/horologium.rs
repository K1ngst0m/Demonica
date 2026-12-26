//! Reconnect the three original routes on Horologium B9F.
//! Local procedure numbers and branch labels always belong to Redux.
use super::{disable, flow, instructions, op, trigger, verify, word, Result};

pub(super) const FLOOR: &str = "Event/DUN08_01F.bin";

pub(super) fn translate(ds: &[u8], mut file: Vec<u8>) -> Result<Vec<u8>> {
    verify(
        ds,
        "c5783c2fde7edc1005e9c845372932bd21b2434bdfaac09060953c0958ae8797",
    )?;
    verify(
        &file,
        "e7b7ef12c5bd46a0a1e0bd8e4462421f37e8c6be198b4c64fb3bf92a33ece079",
    )?;
    for b in [ds, &file] {
        trigger(b, 5, "EM_C862", [23, 18], 0x52b, 0x52c)?;
        trigger(b, 6, "EM_L862", [23, 18], 0x53b, 0x53c)?;
        trigger(b, 7, "EM_N862", [23, 18], 0x54b, 0x54c)?;
    }
    // The original door calls ES_C825 itself. There is no second
    // control acquisition at (23,20). Keep the distinct revisit there.
    trigger(ds, 8, "EM_C862_AFTER", [23, 20], 0x52c, u32::MAX)?;
    trigger(&file, 12, "EM_C862_AFTER", [23, 20], 0x52c, u32::MAX)?;
    disable(&mut file, 8, "ES_C825", [23, 20], 0x52c, 0x111e)?;

    let f = flow(&file)?;
    let labels = f + word(&file, f + 60)?;
    let range = instructions(&file, 7724)?;
    let old = ds[instructions(ds, 2314)?].as_chunks::<4>().0;
    let w = file[range.clone()].as_chunks::<4>().0;
    // Each door has a common join immediately after the Redux route
    // selection. Enter the ordinary companion scene there, before combat.
    for (start, label) in [(558, 8), (2859, 30), (3452, 38)] {
        if w[start] != op(29, 0x1297)
            || w[start + 21] != op(13, label as u16)
            || word(&file, labels + 32 * label + 24)? != start + 22
            || w[start + 22] != op(8, 68)
        {
            return Err("Unexpected Horologium door branch".into());
        }
    }
    if old[582] != op(11, 6)
        || w[1978] != op(7, 12)
        || w[1979] != op(8, 78)
        || w[2964] != op(11, 21)
        || w[2976] != op(29, 192)
        || w[2372..2374] != old[880..882]
        || w[1183..1185] != old[882..884]
        || w[3952] != op(7, 20)
        || w[4478] != op(11, 20)
        || w[6212..6214] != old[2192..2194]
    {
        return Err("Unexpected Horologium continuation".into());
    }
    let w = file[range].as_chunks_mut::<4>().0;
    for start in [558, 2859, 3452] {
        w[start] = w[start + 21];
    }

    // Chaos. Use the native passage shared by Law and Neutral, with
    // Jimenez's door message (33). It reveals the automap and takes
    // control once, as on DS. No fight with Alex or Mem Aleph here.
    w.copy_within(2945..2983, 620);
    w[651] = op(29, 33);
    w[658] = op(11, 12); // ES_C825
    w[659] = op(9, 0);
    // Join the original meeting after mission 31. Keep the mapped EM
    // reward, mission 30, and the handoff to mission 94. Only then set
    // 52C and the three passage flags, release control and warp outside.
    w.copy_within(1980..2007, 1979);
    w.copy_within(2138..2374, 2006);
    w[2242..2244].copy_from_slice(&old[882..884]);
    w.copy_within(2375..2399, 2244);

    // Skip the added 54F NPC removal on entry. Both battle-result checks
    // still branch to the original, unshifted failure labels. Each success
    // tail uses the DS fade and flag order, then the native exit label.
    w.copy_within(3006..3396, 3004);
    w[3394..3403].copy_from_slice(&old[1571..1580]);
    w[3403] = w[4478]; // Law calls ES_L830 for ending scene 12.
    w[3404] = w[3420];
    w.copy_within(3576..3895, 3574);
    w[3893..3906].copy_from_slice(&old[2181..2194]); // Neutral returns to bridge scene 8.
    w[3906] = w[3921];
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ds::{romfs, Cartridge};
    use std::path::Path;
    use zakuro_fs::Title;

    #[test]
    fn reject_unknown_floor() {
        assert!(translate(&[], vec![]).is_err());
        assert!(instructions(b"FLW0", 7724).is_err());
    }

    #[test]
    #[ignore = "requires the player's BMTE and AJ9E cartridges"]
    fn translated_horologium_success_and_failure_paths() -> Result<()> {
        let ds = Cartridge::open(Path::new(
            &std::env::var_os("DEMONICA_TEST_DS").ok_or("Missing DS test image")?,
        ))?;
        let game = Title::load(Path::new(
            &std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing Redux test image")?,
        ))?;
        let old = ds.packed("Data/Event/DUN08_01F.cmp")?;
        // Scene 8 dispatches to the old Neutral procedure until 123C.
        // Completing mission 31 opens Chaos's second meeting on Eridanus.
        let bridge = romfs(&game, "Event/ControlRoom08.bin")?;
        trigger(bridge, 8, "ES_N830", [255; 2], 0x54c, 0x123c)?;
        let eridanus = romfs(&game, "Event/DUN05_10F.bin")?;
        trigger(eridanus, 10, "ES_0527C01", [20, 21], 0x4c9, 0x111e)?;
        trigger(eridanus, 13, "ES_C826", [20, 21], 0x111e, 0x52d)?;
        let raw = romfs(&game, FLOOR)?;
        let file = translate(&old, raw.to_vec())?;
        verify(
            &file,
            "f0ca1e58f1878f8f9f878e2d3eeffac798f86b69f1a4594ef079688c3edf8e12",
        )?;
        let range = instructions(&file, 7724)?;
        let before = raw[range.clone()].as_chunks::<4>().0;
        let after = file[range].as_chunks::<4>().0;
        let original = old[instructions(&old, 2314)?].as_chunks::<4>().0;
        // Both missions and the first completion flag are in the DS order.
        assert_eq!(after[2240..2250], original[880..890]);
        assert_eq!(after[2261..2268], original[899..906]);
        assert_eq!(after[2268..2859], before[2268..2859]);
        assert_eq!(after[3421..3452], before[3421..3452]);
        assert_eq!(after[3922..], before[3922..]);
        assert_eq!(after[3403..3405], [op(11, 20), op(13, 33)]);
        assert_eq!(after[3904..3907], [op(29, 8), op(8, 26), op(13, 41)]);
        for (start, first, second) in [(3236, 34, 31), (3778, 42, 39)] {
            assert_eq!(after[start..start + 2], [op(29, 52), op(8, 160)]);
            assert_eq!(after[start + 7], op(28, first));
            assert_eq!(after[start + 28..start + 30], [op(29, 54), op(8, 160)]);
            assert_eq!(after[start + 35], op(28, second));
        }
        trigger(&file, 8, "ES_C825", [23, 20], 0x52c, 0x52c)?;
        trigger(&file, 12, "EM_C862_AFTER", [23, 20], 0x52c, u32::MAX)?;
        assert!(translate(&old, file).is_err());
        Ok(())
    }
}
