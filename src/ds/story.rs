//! Route selected Classic events through their original scene transitions.
//! Keep the Redux scripts, message numbers and local procedure indices.
mod crew;
mod eggs;
mod horologium;
mod stock;

use super::{
    events::{trigger, verify, word},
    romfs, Cartridge,
};
use mido::Result;
use std::ops::Range;
use zakuro_fs::Title;

const DELPHINUS: &str = "Event/DUN04_03F.bin";
const DECK: &str = "Event/Deck.bin";
const BRIDGE: &str = "Event/ControlRoom04.bin";
const FORNAX: &str = "Event/ControlRoom06.bin";
const CARINA_BRIDGE: &str = "Event/ControlRoom03.bin";
const CARINA: &str = "Event/DUN03_04F.bin";
// Encounter 19 uses enemy #446 and this script in both games.
pub(super) const DEPENDENCIES: &[&str] = &[
    CARINA,
    BRIDGE,
    "Battle/Event/BtlEvent04.bf",
    CARINA_BRIDGE,
    "Event/DUN05_10F.bin",
    "Event/ControlRoom08.bin",
    "Event/EndingDual3D.bin",
    "Event/Ending.bin",
    "Battle/Event/BtlEvent49.bf",
    "Battle/Event/BtlEvent50.bf",
    "Battle/Event/BtlEvent52.bf",
    "Battle/Event/BtlEvent54.bf",
];

pub(super) fn translate(ds: &Cartridge, game: &Title) -> Result<Vec<(&'static str, Vec<u8>)>> {
    // Bootes no longer sets 1204. The phase scanner is independent of the
    // pursuit, so the existing Carina gates need no rewrite or fake victory.
    let carina = romfs(game, CARINA)?;
    trigger(carina, 1, "XRD_SJR_007", [16, 18], 0x1204, 0x1206)?;
    trigger(carina, 2, "XRD_SJR_010", [16, 14], 0x1208, 0x1209)?;
    trigger(romfs(game, BRIDGE)?, 3, "EF_0451", [255; 2], 0x490, 0x491)?;
    let floor = delphinus(
        &ds.packed("Data/Event/DUN04_03F.cmp")?,
        romfs(game, DELPHINUS)?.to_vec(),
    )?;
    let deck = deck(romfs(game, DECK)?.to_vec())?;
    let bridge = fornax(
        &ds.packed("Data/Event/ControlRoom06.cmp")?,
        romfs(game, FORNAX)?.to_vec(),
    )?;
    trigger(
        romfs(game, CARINA_BRIDGE)?,
        1,
        "EF_0301",
        [255; 2],
        0x44e,
        0x460,
    )?;
    let messages = stock::messages(ds, romfs(game, stock::MESSAGES)?.to_vec(), true)?;
    let neutral = eggs::translate(
        &ds.packed("Data/Event/DUN02_07F.cmp")?,
        romfs(game, eggs::FLOOR)?.to_vec(),
    )?;
    let last = horologium::translate(
        &ds.packed("Data/Event/DUN08_01F.cmp")?,
        romfs(game, horologium::FLOOR)?.to_vec(),
    )?;
    let mut files = vec![
        (DELPHINUS, floor),
        (DECK, deck),
        (FORNAX, bridge),
        (stock::MESSAGES, messages),
        (eggs::FLOOR, neutral),
        (horologium::FLOOR, last),
    ];
    files.extend(crew::translate(ds, game)?);
    Ok(files)
}

// Require and exclude the same flag. Preserve the trigger index, the
// neighboring events on the same tile and the original procedure body.
fn disable(
    file: &mut [u8],
    index: usize,
    name: &str,
    xy: [u8; 2],
    start: u32,
    stop: u32,
) -> Result<()> {
    let row = trigger(file, index, name, xy, start, stop)?;
    file[row].copy_within(12..16, 16);
    Ok(())
}

fn deck(mut file: Vec<u8>) -> Result<Vec<u8>> {
    verify(
        &file,
        "d4bf7503a01528fe7882f37550c8d4cd9676ec9cb8774fffca179b8ca78b201a",
    )?;
    // 490 survives the trip to the bridge. A later visit to the deck
    // must not replay the conversation about Alex with Jimenez.
    disable(&mut file, 17, "XRD_SJR_020", [255; 2], 0x490, 0x1213)?;
    // The bridge no longer sends the party to the deck for another
    // capacity upgrade. Do not award it on an ordinary visit either.
    disable(&mut file, 19, "EF_0601_02", [255; 2], 0x4d0, 0x4cc)?;
    // The Fornax conversation about Alex is also keyed to a shared
    // progress flag, independent of the Bootes ambush. It only sets 121B.
    disable(&mut file, 21, "XRD_SJR_028", [255; 2], 0x4db, 0x121b)?;
    Ok(file)
}

fn flow(file: &[u8]) -> Result<usize> {
    let start = word(file, 8)? + word(file, 12)?;
    if file.get(start + 8..start + 12) != Some(b"FLW0")
        || word(file, start + 52)? != 32
        || word(file, start + 68)? != 4
    {
        return Err("Unexpected event script layout".into());
    }
    Ok(start)
}

fn code(file: &[u8]) -> Result<usize> {
    let f = flow(file)?;
    Ok(f + word(file, f + 76)?)
}

fn instructions(file: &[u8], count: usize) -> Result<Range<usize>> {
    let first = code(file)?;
    if word(file, flow(file)? + 72)? != count || first + 4 * count > file.len() {
        return Err("Unexpected event instruction table".into());
    }
    Ok(first..first + 4 * count)
}

fn op(command: u16, value: u16) -> [u8; 4] {
    (u32::from(command) | (u32::from(value) << 16)).to_le_bytes()
}

fn fornax(old: &[u8], mut file: Vec<u8>) -> Result<Vec<u8>> {
    verify(
        old,
        "58f60eb67f8457c99c25b3f8f2ecf7048cc5fc21acb0344aa1fa8ea72600ee58",
    )?;
    verify(
        &file,
        "c59800c280dfbdbd69594845eb8e9dd23754b07d8a0fbcb081051c4a28182a27",
    )?;
    for b in [old, &file] {
        trigger(b, 1, "EF_0601", [255; 2], 0x4cd, 0x4d0)?;
    }
    // Both releases set 4DB here. ES_0605 checks it on Fornax B5F (DUN06_03F).
    trigger(&file, 4, "EF_0633_01", [255; 2], 0x4da, 0x4db)?;
    // The DS briefing ends after COMM 55. The Redux scene adds a trip
    // to the deck to raise the limit to 18, or writes 4CC to suppress
    // it in a later cycle. Keep 4D0, camera cleanup and existing stock.
    let finish = code(old)? + 1148 * 4;
    let extra = code(&file)? + 1664 * 4;
    if old[finish..finish + 8] != [8, 0, 55, 0, 9, 0, 0, 0]
        || file[extra - 4..extra + 8] != [8, 0, 55, 0, 29, 0, 0, 0, 29, 0, 0, 4]
    {
        return Err("Unexpected Fornax briefing".into());
    }
    file[extra..extra + 4].copy_from_slice(&old[finish + 4..finish + 8]);
    Ok(file)
}

fn delphinus(old: &[u8], mut file: Vec<u8>) -> Result<Vec<u8>> {
    verify(
        old,
        "2f7a566abc9fbb8eec8210141b3c1eef08362c9bfd619dbe48f3ede6350901fc",
    )?;
    verify(
        &file,
        "999324ae66cf67a77c5741dd6e49dc5cd94c713adfc79687210f4d42c42a44e5",
    )?;
    for b in [old, &file] {
        trigger(b, 6, "ES_0412", [13, 10], 0x48a, 0x490)?;
    }
    trigger(old, 7, "ES_0413", [13, 10], 0x490, 0x493)?;
    trigger(&file, 9, "ES_0413", [13, 10], 0x490, 0x493)?;
    // Only the added approach messages. Preserve Gore's choices, battle
    // 19 and the mission 18 handoff in ES_0413, two tiles farther south.
    disable(&mut file, 7, "ES_0413_SJR1", [13, 6], 0x490, 0x124b)?;
    disable(&mut file, 8, "ES_0413_SJR2", [13, 8], 0x490, 0x124c)?;

    let ds = code(old)? + 2685 * 4;
    let f = flow(&file)?;
    let label = f + word(&file, f + 60)? + 62 * 32 + 24;
    let ops = code(&file)?;
    let from = ops + 2804 * 4;
    let to = ops + 3219 * 4;
    let spare = ops + 3231 * 4;
    // ES_0407 still has the exact DS return sequence after the fade.
    // COMM 67, PUSH 8, COMM 26 replace the detour to deck scene 5.
    if old[ds..ds + 12] != file[from..from + 12]
        || file[from..from + 12] != [8, 0, 67, 0, 29, 0, 8, 0, 8, 0, 26, 0]
        || file[to..to + 12] != [29, 0, 5, 0, 8, 0, 26, 0, 13, 0, 63, 0]
        || file[spare..spare + 4] != [13, 0, 63, 0]
        || word(&file, label)? != 3222
        || word(&file, label + 32)? != 3232
    {
        return Err("Unexpected Delphinus return branch".into());
    }
    // Reclaim the GOTO at 3231 that only jumps to the following word.
    // Shift the refusal branch by one instruction, including its entry
    // label. Its exit still reaches 3232, as does the successful return.
    file.copy_within(to + 8..spare, to + 12);
    file[label..label + 4].copy_from_slice(&3223u32.to_le_bytes());
    file.copy_within(from..from + 12, to);
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn reject_wrong_revision_before_reading_offsets() {
        assert!(deck(vec![]).is_err());
        assert!(fornax(&[], vec![]).is_err());
        assert!(delphinus(&[], vec![0; 16]).is_err());
        assert!(flow(b"FBIN").is_err());
    }

    #[test]
    #[ignore = "requires the player's BMTE and AJ9E cartridges"]
    fn translated_return_to_bridge_keeps_the_original_gore_event() -> Result<()> {
        let ds = Cartridge::open(Path::new(
            &std::env::var_os("DEMONICA_TEST_DS").ok_or("Missing DS test image")?,
        ))?;
        let game = Title::load(Path::new(
            &std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing Redux test image")?,
        ))?;
        let patches = translate(&ds, &game)?;
        let get = |path| {
            patches
                .iter()
                .find(|(p, _)| *p == path)
                .unwrap()
                .1
                .as_slice()
        };
        assert!(!patches.iter().any(|(p, _)| *p == CARINA));
        let old = ds.packed("Data/Event/DUN04_03F.cmp")?;
        let raw = romfs(&game, DELPHINUS)?;
        let new = get(DELPHINUS);
        let at = code(new)?;
        let original = code(&old)?;
        assert_eq!(
            &new[at + 3209 * 4..at + 3222 * 4],
            &old[original + 2675 * 4..original + 2688 * 4]
        );
        assert_eq!(
            &new[at + 3223 * 4..at + 3232 * 4],
            &raw[at + 3222 * 4..at + 3231 * 4]
        );
        assert_eq!(&new[at + 3232 * 4..], &raw[at + 3232 * 4..]);
        trigger(new, 9, "ES_0413", [13, 10], 0x490, 0x493)?;
        trigger(get(DECK), 17, "XRD_SJR_020", [255; 2], 0x490, 0x490)?;
        let old_bridge = ds.packed("Data/Event/ControlRoom06.cmp")?;
        trigger(&old_bridge, 4, "EF_0633_01", [255; 2], 0x4da, 0x4db)?;
        let next = get(FORNAX);
        let before = romfs(&game, FORNAX)?;
        let extra = code(next)? + 1664 * 4;
        assert_eq!(&next[..extra], &before[..extra]);
        assert_eq!(&next[extra + 4..], &before[extra + 4..]);
        assert_eq!(&next[extra..extra + 4], &[9, 0, 0, 0]);
        verify(
            next,
            "736aa87ac4d184bd11670a035be177f10dfe9ac2ee2cb119c8324cbda4d446a7",
        )?;
        assert!(fornax(&old_bridge, next.to_vec()).is_err());
        let original_deck = romfs(&game, DECK)?;
        trigger(original_deck, 21, "XRD_SJR_028", [255; 2], 0x4db, 0x121b)?;
        let translated_deck = get(DECK);
        trigger(translated_deck, 21, "XRD_SJR_028", [255; 2], 0x4db, 0x4db)?;
        trigger(translated_deck, 19, "EF_0601_02", [255; 2], 0x4d0, 0x4d0)?;
        trigger(translated_deck, 20, "EF_0631_02", [255; 2], 0x678, 0x679)?;
        trigger(translated_deck, 22, "EF_L841", [255; 2], 0x530, 0x53f)?;
        assert!(deck(translated_deck.to_vec()).is_err());
        // Reference revisions independently assembled for event-only replays.
        verify(
            new,
            "4e1aa0c84989eef93bbdac7a7ccc8c0b31d4f729df8e4eed3ea7405864c1db95",
        )?;
        verify(
            get(DECK),
            "3632f3051325b510e7c30eef7dd1b7dc4e86839dd0406c476d271241bf343595",
        )?;
        let mut changed = raw.to_vec();
        changed[at + 3219 * 4 + 2] ^= 1;
        assert!(delphinus(&old, changed).is_err());
        assert!(delphinus(&old, new.to_vec()).is_err());
        Ok(())
    }
}
