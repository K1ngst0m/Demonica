//! Restore individual DS triggers. Keep Redux procedures and message IDs.
//! Dispatch by procedure name and flags, since several triggers share a tile.
use super::Cartridge;
use mido::Result;
use sha2::{Digest, Sha256};
use std::ops::Range;

pub const ANTLIA: &str = "Event/DUN01_03F.bin";
pub const BOOTES: &str = "Event/DUN02_01F.bin";

pub(super) fn verify(file: &[u8], digest: &str) -> Result<()> {
    if format!("{:x}", Sha256::digest(file)) != digest {
        return Err("Unsupported DS or Redux event revision".into());
    }
    Ok(())
}

pub(super) fn word(file: &[u8], at: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(file.get(at..at + 4).ok_or("Truncated event")?.try_into()?) as usize)
}

// Both releases store these event pairs as FBIN(T2B1, FLW0). T2B1 has
// its own directory of offsets, while FLW0 has local procedure numbers.
pub(super) fn trigger(
    file: &[u8],
    row: usize,
    name: &str,
    xy: [u8; 2],
    start: u32,
    end: u32,
) -> Result<Range<usize>> {
    let table = word(file, 8)?;
    let flow = table + word(file, 12)?;
    let pos = table + word(file, table + 20 + row * 4)?;
    let entry = file.get(pos..pos + 48).ok_or("Missing event trigger")?;
    let proc = flow + word(file, flow + 44)? + 32 * usize::from(entry[0]);
    if word(file, table + 16)? != 48
        || word(file, table + 12)? <= row
        || pos + 48 > flow
        || file
            .get(proc..proc + 24)
            .and_then(|n| n.split(|b| *b == 0).next())
            != Some(name.as_bytes())
        || entry[3..5] != xy
        || entry[12..16] != start.to_le_bytes()
        || entry[16..20] != end.to_le_bytes()
    {
        return Err(format!("Unexpected event trigger {name}").into());
    }
    Ok(pos..pos + 48)
}

pub fn antlia(ds: &Cartridge, mut file: Vec<u8>) -> Result<Vec<u8>> {
    let old = ds.packed("Data/Event/DUN01_03F.cmp")?;
    verify(
        &old,
        "850fc8d03db1b17ad050c7752d10b0d45f138fa8e2a8d7ca474226b8c6f791fc",
    )?;
    verify(
        &file,
        "25c1988343ca4452052165ae0ffe5590d6efc0560dce3de0e07a7f62de88e933",
    )?;
    let mut lesson = old[trigger(&old, 14, "XRD009C02", [20, 29], u32::MAX, 0x6df)?].to_vec();
    trigger(&file, 13, "XRD009C01", [22, 31], u32::MAX, 0x61f)?;
    let table = word(&file, 8)?;
    let size = word(&file, 12)?;
    let flow = table + size;
    let count = word(&file, table + 12)?;
    let slot = table + 20 + count * 4;
    // Redux calls the second lesson immediately after the first one.
    // End the first procedure there. Reuse its callee at the DS tile.
    let call = flow + word(&file, flow + 76)? + 7319 * 4;
    if file[call..call + 8] != [11, 0, 74, 0, 9, 0, 0, 0]
        || file[slot..slot + 4] != [0xee; 4]
        || slot + 4 != table + word(&file, table + 4)?
        || count != 66
    {
        return Err("Unexpected Demon Co-Op event".into());
    }
    lesson[0] = file[call + 2];
    file.copy_within(call + 4..call + 8, call);
    // One four-byte directory slot is spare. Append the row so all
    // existing indices remain stable and move the whole FLW0 together.
    file[slot..slot + 4].copy_from_slice(&(size as u32).to_le_bytes());
    file[table + 12..table + 16].copy_from_slice(&((count + 1) as u32).to_le_bytes());
    file[12..16].copy_from_slice(&((size + lesson.len()) as u32).to_le_bytes());
    file.splice(flow..flow, lesson);
    trigger(&file, count, "XRD009C02", [20, 29], u32::MAX, 0x6df)?;
    Ok(file)
}

pub fn bootes(ds: &Cartridge, mut file: Vec<u8>) -> Result<Vec<u8>> {
    let old = ds.packed("Data/Event/DUN02_01F.cmp")?;
    verify(
        &old,
        "bd5f0e3d2f79f3eb69330e8f27811dadffbc4c74461db6e2eef1fdba24c75c92",
    )?;
    verify(
        &file,
        "277232fb8721403c18de0439788e51fc39ea8c863d88cf6e727800928ee8ff30",
    )?;
    let records = trigger(&old, 2, "EF_0202C01", [10, 30], u32::MAX, 0x6f7)?;
    trigger(&file, 2, "ES_0202", [10, 28], 0x430, 0x431)?;
    trigger(&file, 3, "ES_0203", [30, 25], 0x430, 0x432)?;
    trigger(&file, 8, "EM_0230", [10, 24], 0x43f, 0x450)?;
    let west = trigger(&file, 4, "XRD_SJR_001_01", [10, 24], 0x434, 0x1200)?;
    let east = trigger(&file, 5, "XRD_SJR_001_02", [28, 26], 0x434, 0x1200)?;
    // Both beacons already unlock the original mission 11 on the ship.
    // Restore the missing Records trigger in one extra Redux slot. In
    // both releases its local procedure is 51. Leave EM_0230 untouched.
    file[west].copy_from_slice(&old[records]);
    trigger(&file, 4, "EF_0202C01", [10, 30], u32::MAX, 0x6f7)?;
    // Require and exclude the same bit at the other ambush. No synthetic
    // completion flags, forced teleport, or changes to later triggers.
    let row = &mut file[east];
    row.copy_within(12..16, 16);
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_unknown_events() {
        assert!(verify(b"", "bad").is_err());
        assert!(trigger(&[], 4, "ES_0202", [10, 28], 0x430, 0x431).is_err());
    }
}
