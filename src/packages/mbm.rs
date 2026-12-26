//! Redux wraps MSG2 banks in a TBB1 with 16-byte alignment. Its count
//! includes vacant directory slots. Mido's IV codec counts live bodies.
use mido::{
    mods::{message, Message},
    Result,
};

fn word(data: &[u8], offset: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(
        data.get(offset..offset + 4)
            .ok_or("Truncated message table")?
            .try_into()?,
    ) as usize)
}
fn put(data: &mut [u8], offset: usize, value: usize) -> Result<()> {
    data[offset..offset + 4].copy_from_slice(&u32::try_from(value)?.to_le_bytes());
    Ok(())
}

fn banks(data: &[u8]) -> Result<Vec<usize>> {
    if !data.starts_with(b"TBB1") || word(data, 12)? != data.len() {
        return Err("Expected a Redux TBB1 message file".into());
    }
    let n = word(data, 8)?;
    if n == 0 || 16 + n * 4 > data.len() {
        return Err("Invalid TBB1 directory".into());
    }
    let mut offsets = (0..n)
        .map(|i| word(data, 16 + 4 * i))
        .collect::<Result<Vec<_>>>()?;
    offsets.push(data.len());
    if offsets[0] < 16 + n * 4
        || offsets
            .windows(2)
            .any(|p| p[0] % 16 != 0 || p[1] % 16 != 0 || p[0] + 32 > p[1])
    {
        return Err("Invalid TBB1 bank offsets".into());
    }
    Ok(offsets)
}

fn directory(bank: &[u8]) -> Result<&[u8]> {
    let start = word(bank, 20)?;
    let end = start + 16 * word(bank, 16)?;
    if bank.get(4..8) != Some(b"MSG2")
        || word(bank, 12)? != bank.len()
        || start < 32
        || end > bank.len()
    {
        return Err("Invalid Redux MSG2 header".into());
    }
    let mut next = end;
    for slot in bank[start..end].chunks_exact(16) {
        let size = word(slot, 4)?;
        if size == 0 {
            continue;
        }
        let pos = word(slot, 8)?;
        if size % 2 != 0 || pos < next || pos + size > bank.len() {
            return Err("Invalid Redux MSG2 body".into());
        }
        next = pos + size;
    }
    Ok(&bank[start..end])
}

pub(super) fn validate(old: &[u8], new: &[u8]) -> Result<()> {
    let a = banks(old)?;
    let b = banks(new)?;
    if a.len() != b.len() {
        return Err("Translation changed the bank count".into());
    }
    for (x, y) in a.windows(2).zip(b.windows(2)) {
        let ids = |slice: &[u8]| -> Result<Vec<_>> {
            Ok(directory(slice)?
                .chunks_exact(16)
                .map(|s| {
                    (
                        u32::from_le_bytes(s[..4].try_into().unwrap()),
                        s[4..8] != [0; 4],
                    )
                })
                .collect())
        };
        if ids(&old[x[0]..x[1]])? != ids(&new[y[0]..y[1]])? {
            return Err("Translation changed message IDs or empty slots".into());
        }
    }
    Ok(())
}

pub(super) fn patch(data: &[u8], index: usize, m: &Message) -> Result<Vec<u8>> {
    let offsets = banks(data)?;
    let span = offsets
        .windows(2)
        .nth(index)
        .ok_or("Missing message bank")?;
    let mut bank = data[span[0]..span[1]].to_vec();
    let slots = directory(&bank)?;
    let live = slots.chunks_exact(16).filter(|s| s[4..8] != [0; 4]).count();
    let count = slots.len() / 16;
    put(&mut bank, 16, live)?;
    let mut edited = message::patch(&Default::default(), &bank, m.id, &m.from, &m.to)?;
    put(&mut edited, 16, count)?;
    // Only the final alignment padding can shrink. Do not move a trailing
    // empty slot into the body or disturb embedded formatting commands.
    let last = directory(&edited)?
        .rchunks_exact(16)
        .find(|s| s[4..8] != [0; 4])
        .ok_or("Empty message bank")?;
    let end = word(last, 8)? + word(last, 4)?;
    if edited[end..].iter().any(|&b| b != 0) {
        return Err("Unknown MSG2 trailer".into());
    }
    let size = end.next_multiple_of(16);
    edited.resize(size, 0);
    put(&mut edited, 12, size)?;
    let mut out = data[..span[0]].to_vec();
    out.extend_from_slice(&edited);
    out.extend_from_slice(&data[span[1]..]);
    let len = out.len();
    put(&mut out, 12, len)?;
    for (i, p) in offsets[..offsets.len() - 1]
        .iter()
        .enumerate()
        .skip(index + 1)
    {
        put(&mut out, 16 + 4 * i, p - bank.len() + size)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_offsets_and_body_spans_are_rejected() {
        let mut data = [0; 96];
        data[..4].copy_from_slice(b"TBB1");
        put(&mut data, 8, 1).unwrap();
        put(&mut data, 12, 96).unwrap();
        put(&mut data, 16, 32).unwrap();
        data[36..40].copy_from_slice(b"MSG2");
        for (at, value) in [(44, 64), (48, 1), (52, 32), (68, 4), (72, 48)] {
            put(&mut data, at, value).unwrap();
        }
        validate(&data, &data).unwrap();
        for (at, value) in [
            (8, usize::from(u16::MAX)),
            (16, 16),
            (16, 33),
            (48, 4),
            (64, 7),
            (68, 0),
            (68, 5),
            (72, 32),
            (72, 64),
        ] {
            let mut invalid = data;
            put(&mut invalid, at, value).unwrap();
            assert!(validate(&data, &invalid).is_err(), "at {at} = {value}");
        }
    }

    #[test]
    #[ignore = "requires the US Redux image"]
    fn edits_keep_sparse_slots_and_relocate_later_banks() -> Result<()> {
        let path = std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing Redux")?;
        let t = zakuro_fs::Title::load(std::path::Path::new(&path))?;
        let src = mido::mods::original(&t, "SaveLoad/SaveLoadMess.mbm")?;
        let mut edit = Message {
            file: "SaveLoad/SaveLoadMess.mbm#3".into(),
            id: 5,
            from: "Failed".into(),
            to: "Could not complete the operation".into(),
        };
        let changed = patch(src, 3, &edit)?;
        validate(src, &changed)?;
        let a = banks(src)?;
        let b = banks(&changed)?;
        assert!(changed.len() > src.len());
        assert_eq!(&src[a[0]..a[3]], &changed[b[0]..b[3]]);
        assert_eq!(&src[a[4]..], &changed[b[4]..]);
        assert!(patch(&changed, 3, &edit).is_err());
        std::mem::swap(&mut edit.from, &mut edit.to);
        assert_eq!(patch(&changed, 3, &edit)?, src);
        Ok(())
    }
}
