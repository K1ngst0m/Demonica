//! Translate only the capacity numbers in the bridge announcements.
//! Enable each notice together with its corresponding runtime limit.
use super::{verify, word, Cartridge, Result};
use crate::ds::{capacity, unpack};

pub(super) const MESSAGES: &str = "Event/EventMessageControlRoom.bin";

fn member(file: &[u8], index: usize) -> Result<usize> {
    if !file.starts_with(b"FBIN") || word(file, 4)? <= index {
        return Err("Missing bridge message block".into());
    }
    let mut at = word(file, 8)?;
    for i in 0..index {
        at += word(file, 12 + i * 4)?;
    }
    Ok(at)
}

fn notice(
    old: &[u8],
    file: &mut [u8],
    block: usize,
    ds_id: usize,
    redux_id: usize,
    expected: u8,
    capacity: u32,
) -> Result<()> {
    let at = member(old, block)?;
    let len = word(old, 12 + block * 4)?;
    let text = unpack(&old[at..at + len]).ok_or("Invalid DS bridge messages")?;
    let table = word(&text, 16)?;
    let first = word(&text, table + 16)?;
    if !text[table..].starts_with(b"MTBL")
        || ds_id < first
        || ds_id - first >= word(&text, table + 12)?
    {
        return Err("Missing DS capacity announcement".into());
    }
    let line = table + 16 + word(&text, table + 20 + 4 * (ds_id - first))?;
    let section = member(file, block)?;
    let table = section + word(file, section + 16)?;
    let entry = table + word(file, table + 20)? + 16 * redux_id;
    let target = table + word(file, entry + 8)?;
    if !file[table + 4..].starts_with(b"MSG2")
        || word(file, entry)? != redux_id
        || word(file, entry + 4)? != 90
        || file[target + 60..target + 64] != [0x82, 0x50, 0x82, 0x4f + expected % 10]
    {
        return Err("Unexpected Redux capacity announcement".into());
    }
    // US DS digits start at 11h, full-width CP932 digits at 824Fh.
    let mut value = 0;
    for (i, digit) in text[line + 46..line + 48].iter().copied().enumerate() {
        if !(0x11..=0x1a).contains(&digit) {
            return Err("Unexpected DS capacity numeral".into());
        }
        value = value * 10 + u32::from(digit - 0x11);
        file[target + 61 + 2 * i] = 0x4f + (digit - 0x11);
    }
    if value != capacity {
        return Err("DS stock announcement and runtime limit disagree".into());
    }
    Ok(())
}

pub(super) fn messages(ds: &Cartridge, mut file: Vec<u8>, bootes: bool) -> Result<Vec<u8>> {
    let old = ds.file("Data/Event/EventMessageControlRoom.bin")?;
    verify(
        old,
        "190a09fdd59cec52fe87d6b4c71e91207a326b818e3cb2d4240ffb580767ec1d",
    )?;
    verify(
        &file,
        "3e18696f5c1e46ed6756526341dbd60804a3efbeadb5fec827b11a6acc09474d",
    )?;
    if bootes {
        notice(old, &mut file, 1, 75, 93, 12, capacity::BOOTES)?;
    }
    notice(old, &mut file, 2, 92, 114, 15, capacity::CARINA)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ds::romfs;
    use std::path::Path;
    use zakuro_fs::Title;

    #[test]
    fn reject_missing_message_section() {
        assert!(member(b"FBIN", 2).is_err());
        assert!(member(b"bad", 1).is_err());
    }

    #[test]
    #[ignore = "requires the player's BMTE and AJ9E cartridges"]
    fn translated_capacity_notices_change_only_the_requested_digits() -> Result<()> {
        let ds = Cartridge::open(Path::new(
            &std::env::var_os("DEMONICA_TEST_DS").ok_or("Missing DS test image")?,
        ))?;
        let game = Title::load(Path::new(
            &std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing Redux test image")?,
        ))?;
        let original = romfs(&game, MESSAGES)?;
        let carina = messages(&ds, original.to_vec(), false)?;
        verify(
            &carina,
            "be6643ea7ef638e6b488c5cee1139f9fc88208f0535a950775ed1aaf303e3d31",
        )?;
        let both = messages(&ds, original.to_vec(), true)?;
        verify(
            &both,
            "2df1c9fce5af2bdd3f6bd7ade118186b1bd871cc90fc44d37a7620ac92103448",
        )?;
        let mut check = original.to_vec();
        check[226398 + 63] = 0x51;
        assert_eq!(carina, check);
        check[160486 + 63] = 0x4f;
        assert_eq!(both, check);
        assert!(messages(&ds, carina, true).is_err());
        Ok(())
    }
}
