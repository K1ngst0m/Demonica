//! Both games fall back to a known skill when every candidate is already
//! learned. This becomes easier to trigger with just three rank 14 targets.
use super::{Change, Memory, Result};

// The two AJ9E level-up paths pass the event in r5. The selector saves
// that register at sp+16 and restores it before each caller stores the
// result at event+32. Check both callers, the selector and the offer test
// against the executable verified at startup before relying on this ABI.
pub(super) fn check_context(source: &[u8], base: u32, memory: &Memory) -> Result<()> {
    for range in [
        0x1cf6a8u32..0x1cf708,
        0x1cf864..0x1cf8c4,
        0x2bba14..0x2bbe38,
        0x22a17c..0x22a188,
    ] {
        for pc in range.step_by(4) {
            let offset = pc.checked_sub(base).ok_or("Invalid skill change address")? as usize;
            let expected = source
                .get(offset..offset + 4)
                .ok_or("Short skill change code")?;
            if memory.plain_read32(pc) != Some(u32::from_le_bytes(expected.try_into()?)) {
                return Err(format!("Unexpected skill change code at {pc:#x}").into());
            }
        }
    }
    Ok(())
}

// At 2BBDFC a new candidate branches here with Z clear and its ID in
// r1. Exhaustion falls through from 2BBE18 with Z set. Clear only the
// mutation offer bit and set its slot to -1. The caller still stores a
// candidate, ignored in that state, and proceeds to the Source check.
// Reuse the selector's other free(r6) and return sequence at 2BBD70.
pub(super) fn changes() -> impl Iterator<Item = Change> {
    [
        (0xe0860080, 0x059d3010), // ldreq r3, [sp, #16]
        (0xe1d040b0, 0x05d3201c), // ldrbeq r2, [r3, #28]
        (0xe1a00006, 0x03c22002), // biceq r2, r2, #2
        (0xebfece13, 0x03822cff), // orreq r2, r2, #0xff00
        (0xe28dd00c, 0x01c321bc), // strheq r2, [r3, #28]
        (0xe1a00004, 0xe1a04001), // mov r4, r1
        (0xe8bd8ff0, 0xeaffffcd), // b 0x2bbd70
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (original, revised))| Change {
        address: 0x2bbe1c + i as u32 * 4,
        original,
        revised,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use zakuro_core::{
        memory::{MemoryState, Permission},
        System,
    };
    use zakuro_fs::Title;

    // Run the cartridge's callers, prologue, full six-slot scan, return,
    // and offer gate. Supply the pool and random start directly and
    // intercept the guest allocator's free. No save or live roster needed.
    #[test]
    #[ignore = "requires the player's AJ9E cartridge"]
    fn skip_only_exhausted_mutations() -> Result<()> {
        let title = Title::load(Path::new(
            &std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing test image")?,
        ))?;
        let code = title.code()?;
        let base = title.exheader.text.address;
        let mut sys = System::new(Default::default());
        let mem = &mut sys.memory;
        let cpu = &mut sys.cpu;
        mem.map(
            base,
            0x20000000,
            0x400000,
            Permission::RW | Permission::EXECUTE,
            MemoryState::Private,
        );
        mem.write_bytes(base, &code);
        assert!(super::super::verify_scene(mem).is_err());
        let caller = 0x1cf6f4;
        let store = mem.plain_read32(caller).unwrap();
        assert!(mem.write32_privileged(caller, 0));
        assert!(super::super::translate(&code, base, mem).is_err());
        assert!(mem.write32_privileged(caller, store));
        let translated = super::super::translate(&code, base, mem)?;
        super::super::verify_scene(mem)?;
        for c in changes() {
            let at = (c.address - base) as usize;
            assert_eq!(translated[at..at + 4], c.revised.to_le_bytes());
        }
        const EVENT: u32 = 0x400000;
        const ACTOR: u32 = 0x401000;
        const POOL: u32 = 0x402000;
        const SP: u32 = 0x403000;
        for pool in [
            &[41u16, 107, 395][..],
            &[39, 120, 147, 156, 192, 394],
            &[9, 18, 27, 36, 40, 183, 390],
        ] {
            mem.write_bytes(
                POOL,
                &pool
                    .iter()
                    .flat_map(|id| id.to_le_bytes())
                    .collect::<Vec<_>>(),
            );
            for caller in [0x1cf6e8, 0x1cf8a4] {
                for held in 0..1usize << pool.len() {
                    let mut known = [0u16; 6];
                    if held.count_ones() > 6 {
                        continue;
                    }
                    for (slot, &id) in pool
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| held & (1 << i) != 0)
                        .map(|(_, x)| x)
                        .enumerate()
                    {
                        known[slot] = id;
                    }
                    let skills = known.map(u16::to_le_bytes).as_flattened().to_owned();
                    for draw in 0..pool.len() {
                        let next = pool
                            .iter()
                            .cycle()
                            .skip(draw)
                            .take(pool.len())
                            .find(|id| !known.contains(id));
                        mem.write_bytes(ACTOR + 44, &skills);
                        let flags = 0xaf;
                        mem.write_bytes(EVENT + 28, &[flags, 2, 0x34, 0x12, 0, 0, 0x55, 0xaa]);
                        cpu.regs[5] = EVENT;
                        cpu.regs[6] = ACTOR;
                        cpu.regs[13] = SP;
                        cpu.regs[15] = caller;
                        let mut frees = 0;
                        for _ in 0..240 {
                            match cpu.regs[15] {
                                0x2bba30 => {
                                    assert_eq!(cpu.regs[5], ACTOR + 44);
                                    cpu.regs[0] = draw as u32;
                                    cpu.regs[4] = pool.len() as u32;
                                    cpu.regs[6] = POOL;
                                    cpu.regs[15] = 0x2bbdac;
                                }
                                0x26f67c => {
                                    assert_eq!(cpu.regs[0], POOL);
                                    frees += 1;
                                    cpu.regs[15] = cpu.regs[14];
                                }
                                pc if pc == caller + 16 => break,
                                _ => assert!(cpu.step(mem).is_none()),
                            }
                        }
                        assert_eq!(cpu.regs[15], caller + 16);
                        assert_eq!(
                            (cpu.regs[5], cpu.regs[6], cpu.regs[13], frees),
                            (EVENT, ACTOR, SP, 1)
                        );
                        let mut out = [0; 8];
                        mem.read_bytes(EVENT + 28, &mut out);
                        assert_eq!(out[2..4], [0x34, 0x12]);
                        assert_eq!(out[6..], [0x55, 0xaa]);
                        if let Some(id) = next {
                            assert_eq!(out[..2], [flags, 2]);
                            assert_eq!(out[4..6], id.to_le_bytes());
                        } else {
                            assert_eq!(out[..2], [flags & !2, 0xff]);
                        }
                        cpu.regs[15] = 0x22a17c;
                        for _ in 0..3 {
                            assert!(cpu.step(mem).is_none());
                        }
                        assert_eq!(
                            cpu.regs[15],
                            if next.is_some() { 0x22a188 } else { 0x22a274 }
                        );
                        let mut after = [0; 12];
                        mem.read_bytes(ACTOR + 44, &mut after);
                        assert_eq!(skills, after);
                    }
                }
            }
        }
        assert!(mem.fault_summary().is_empty());
        let first = changes().next().unwrap();
        assert!(mem.write32_privileged(first.address, first.original));
        assert!(super::super::verify_scene(mem).is_err());
        Ok(())
    }
}
