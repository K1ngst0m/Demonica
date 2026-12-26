//! US DS stock grows from 8 to 10 to 12. Redux stores the same counter
//! in a larger roster. Preserve that layout and its monotone upgrades.
mod mutation;
mod reserve;
mod source;

use mido::Result;
use zakuro_core::memory::Memory;

const INITIAL: u32 = 8;
pub(super) const BOOTES: u32 = 10;
pub(super) const CARINA: u32 = 12;

#[derive(Clone, Copy)]
struct Change {
    address: u32,
    original: u32,
    revised: u32,
}

fn immediate(address: u32, opcode: u32, from: u32, to: u32) -> Change {
    Change {
        address,
        original: opcode | from,
        revised: opcode | to,
    }
}

// AJ9E has two flag setters plus a copy loop for inherited progress.
// All three use CMP / MOVLO so no occupied slot in an older preview is
// lost. Keep Redux flag IDs (70B/C) and the storage for all 18 records.
// The extra Fornax award (70D) has no DS counterpart. An inherited flag
// can still be encountered when replaying a previous cycle.
fn changes() -> impl Iterator<Item = Change> {
    [
        immediate(0x245e00, 0xe3a01000, 9, INITIAL), // new game
        immediate(0x1e33c8, 0xe3500000, 9, INITIAL), // minimum on load
        immediate(0x1e33cc, 0x33a00000, 9, INITIAL),
    ]
    .into_iter()
    .chain(
        [(0x20c7a4, 4), (0x22348c, 4), (0x29cec4, 5)]
            .into_iter()
            .flat_map(|(base, reg)| {
                [(0, 12, BOOTES), (12, 15, CARINA), (24, 18, CARINA)]
                    .into_iter()
                    .flat_map(move |(offset, from, to)| {
                        let pc = base + offset;
                        [
                            immediate(pc, 0xe3500000 | reg << 16, from, to),
                            immediate(pc + 4, 0x33a00000 | reg << 12, from, to),
                        ]
                    })
            }),
    )
}

fn edits() -> impl Iterator<Item = Change> {
    changes()
        .chain(mutation::changes())
        .chain(reserve::changes())
        .chain(source::changes())
}

fn check(source: &[u8], base: u32, read: impl Fn(u32) -> Option<u32>) -> Result<()> {
    for c in edits() {
        let offset = c
            .address
            .checked_sub(base)
            .ok_or("Invalid Classic code address")? as usize;
        if source.get(offset..offset + 4) != Some(&c.original.to_le_bytes())
            || read(c.address) != Some(c.original)
        {
            return Err(format!(
                "Unexpected Classic instruction at {:#x}. Check the US revision and code mods.",
                c.address
            )
            .into());
        }
    }
    Ok(())
}

// The two AJ9E level-up paths pass the event in r5. The selector saves
// that register at sp+16 and restores it before each caller stores the
// result at event+32. Check both callers, the selector and the offer test
// against the executable verified at startup before relying on this ABI.
fn check_context(source: &[u8], base: u32, memory: &Memory) -> Result<()> {
    for range in [
        // Active slots, the protagonist's award, the shared minimum,
        // the two skill literals and the six-slot skill predicate.
        0x1e9180u32..0x1e9184,
        0x1e9280..0x1e9430,
        0x1e964c..0x1e9658,
        0x1e1c78..0x1e1cc8,
        // First Source and repeat gifts share the level-up roll.
        // Verify the two callers, roster scan and Compendium readers.
        0x20446c..0x2044a4,
        0x249d40..0x249d78,
        0x249dd0..0x249e08,
        0x2af058..0x2af10c,
        0x2f70a8..0x2f71ac,
        0x1cf6a8..0x1cf740,
        0x1cf864..0x1cf8fc,
        0x2bba14..0x2bbe38,
        0x22a17c..0x22a188,
    ] {
        for pc in range.step_by(4) {
            let offset = pc
                .checked_sub(base)
                .ok_or("Invalid Classic battle address")? as usize;
            let expected = source
                .get(offset..offset + 4)
                .ok_or("Short Classic battle code")?;
            if memory.plain_read32(pc) != Some(u32::from_le_bytes(expected.try_into()?)) {
                return Err(format!("Unexpected Classic battle code at {pc:#x}").into());
            }
        }
    }
    Ok(())
}

pub fn translate(source: &[u8], base: u32, memory: &mut Memory) -> Result<Vec<u8>> {
    check(source, base, |pc| memory.plain_read32(pc))?;
    check_context(source, base, memory)?;
    let mut copy = source.to_vec();
    for c in edits() {
        let offset = (c.address - base) as usize;
        copy[offset..offset + 4].copy_from_slice(&c.revised.to_le_bytes());
        if !memory.write32_privileged(c.address, c.revised)
            || memory.plain_read32(c.address) != Some(c.revised)
        {
            return Err("Cannot apply Classic rules".into());
        }
    }
    Ok(copy)
}

// Developer checkpoints include code pages. A checkpoint restored after
// compilation must agree with the translated image. Normal saves contain
// no code and remain readable across preview revisions.
pub fn verify_scene(memory: &Memory) -> Result<()> {
    if edits().any(|c| memory.plain_read32(c.address) != Some(c.revised)) {
        return Err(
            "Incompatible Classic checkpoint. Start a fresh replay from the matching save.".into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use zakuro_fs::Title;

    #[test]
    fn upgrades_use_unsigned_max_and_match_the_announcement() {
        let edits = changes().collect::<Vec<_>>();
        assert_eq!(edits.len(), 21);
        assert_eq!(edits[0].revised, 0xe3a01008);
        for (pair, expected) in edits[1..]
            .chunks_exact(2)
            .zip([8, 10, 12, 12, 10, 12, 12, 10, 12, 12])
        {
            assert_eq!(pair[0].address + 4, pair[1].address);
            assert_eq!(pair[0].revised & 0xfff0_ff00, 0xe3500000);
            assert_eq!(pair[1].revised & 0xffff_0f00, 0x33a00000);
            assert_eq!((pair[0].revised >> 16) & 15, (pair[1].revised >> 12) & 15);
            assert_eq!(pair[0].revised & 255, expected);
            assert_eq!(pair[1].revised & 255, expected);
        }
        assert!(check(&[], 0x100000, |_| None).is_err());
    }

    #[test]
    #[ignore = "requires the player's AJ9E cartridge"]
    fn translated_stock_requires_consistent_source_and_loaded_code() -> Result<()> {
        let title = Title::load(Path::new(
            &std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing test image")?,
        ))?;
        let base = title.exheader.text.address;
        let source = title.code()?;
        let read = |pc: u32| {
            let start = (pc - base) as usize;
            Some(u32::from_le_bytes(
                source[start..start + 4].try_into().unwrap(),
            ))
        };
        check(&source, base, read)?;
        for change in edits() {
            assert!(check(&source, base, |pc| if pc == change.address {
                Some(change.revised)
            } else {
                read(pc)
            })
            .is_err());
        }
        Ok(())
    }
}
