//! On BMTE a demon can give its first Source on level-up, once
//! analysis is complete. AJ9E checks the whole roster after combat.
use super::Change;

pub(super) fn changes() -> impl Iterator<Item = Change> {
    [
        // The level-up predicate already checks the unlock flag, held
        // item and gift history. Only reroute its first-gift branch.
        (0x2af0a0, 0x0a000016, 0x0a01202b), // beq 0x2f7154
        // Keep the separate scan only at level 99, where another
        // level-up is impossible. Use the actor already in r5. Keep
        // the empty and incapacitated checks at 2F711C..2F7130.
        (0x2f710c, 0xe1d400f6, 0xe5d5003e), // ldrb r0, [r5, #62]
        (0x2f7110, 0xebfd4b2e, 0xe3500063), // cmp r0, #99
        (0x2f7114, 0xe320f000, 0x1afffffa), // bne 0x2f7104
        (0x2f7118, 0xe320f000, 0xe1a00005), // mov r0, r5
        // History returns 0 or 1. Read analysis only for a first gift.
        (0x2f7134, 0xe1d400f6, 0xe1d503bc), // ldrh r0, [r5, #60]
        (0x2f7138, 0xebfd4b24, 0xebfc34cb), // bl 0x20446c
        (0x2f713c, 0xe1d003bc, 0xe3500000), // cmp r0, #0
        (0x2f7140, 0xe320f000, 0x01d503bc), // ldrheq r0, [r5, #60]
        (0x2f7144, 0xebfd1c14, 0x0bfd4afd), // bleq 0x249d40
        (0x2f7148, 0xe3500003, 0xe3500064), // cmp r0, #100
        (0x2f714c, 0xe320f000, 0x3affffec), // blo 0x2f7104
        (0x2f7150, 0x1affffeb, 0xea000007), // b 0x2f7174
        // In the space saved above, select the BMTE 020E5DCC
        // threshold. GrowEventTable[2] uses 0 for no levels gained
        // or analysis below 100, otherwise 100. Return to the same
        // roll per level. Repeat gifts still use the normal Sub App.
        (0x2f7154, 0xe1d400f6, 0xe5d4003f), // ldrb r0, [r4, #63]
        (0x2f7158, 0xebfd4b1c, 0xe3500000), // cmp r0, #0
        (0x2f715c, 0xe1d003bc, 0x11d403bc), // ldrhne r0, [r4, #60]
        (0x2f7160, 0xe320f000, 0x1bfd4af6), // blne 0x249d40
        (0x2f7164, 0xebfc34c0, 0xe3500064), // cmp r0, #100
        (0x2f7168, 0xe3500000, 0x33a04000), // movlo r4, #0
        (0x2f716c, 0xe320f000, 0x23a04064), // movhs r4, #100
        (0x2f7170, 0x1affffe3, 0xeafedfd3), // b 0x2af0c4
    ]
    .into_iter()
    .map(|(address, original, revised)| Change {
        address,
        original,
        revised,
    })
}

#[cfg(test)]
mod tests {
    use super::super::translate;
    use mido::Result;
    use std::path::Path;
    use zakuro_core::{
        memory::{MemoryState, Permission},
        System,
    };
    use zakuro_fs::Title;

    #[test]
    #[ignore = "requires the player's AJ9E cartridge"]
    fn first_source_needs_growth_or_the_level_cap() -> Result<()> {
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
        translate(&code, base, mem)?;
        const SAVE: u32 = 0x400000;
        const ACTOR: u32 = SAVE + 0x1ac;
        const ENTRY: u32 = SAVE + 0x261c + 40 * 16;
        const SCAN: u32 = SAVE + 0xb000;
        const SP: u32 = SAVE + 0xe000;
        mem.write_bytes(0x3a2e78, &SAVE.to_le_bytes());
        mem.write_bytes(ACTOR + 60, &16u16.to_le_bytes());
        mem.write_bytes(SCAN + 6, &0u16.to_le_bytes());
        // Exercise the cartridge's real readers, both offer gates and
        // the level-up loop. Stub the unlock, inventory, base record,
        // repeat coefficient, Sub App and random draw.
        for (progress, previous, gained, held, roll, offer, draws) in [
            (99, 0, 2, 0, 0, false, 2),
            (100, 0, 2, 0, 99, true, 1),
            (100, 0, 0, 0, 1, false, 0),
            (100, 0, 1, 1, 1, false, 0),
            (100, 1, 1, 0, 5, true, 1),
            (100, 1, 1, 0, 6, false, 1),
        ] {
            mem.write_bytes(ENTRY + 11, &[0x80 | previous]);
            mem.write_bytes(ENTRY + 30, &[0x80 | progress]);
            mem.write_bytes(ACTOR + 62, &[23, 3]);
            cpu.regs[0] = ACTOR;
            cpu.regs[1] = gained;
            cpu.regs[13] = SP;
            cpu.regs[14] = 0;
            cpu.regs[15] = 0x2af058;
            let mut count = 0;
            for _ in 0..160 {
                cpu.regs[0] = match cpu.regs[15] {
                    0 => break,
                    0x245560 => 1,
                    0x24c704 => SCAN,
                    0x2356f8 => held,
                    0x2c6e8c => 2,
                    0x23f460 => 0,
                    0x255460 => {
                        assert_eq!(&cpu.regs[..2], &[1, 99]);
                        count += 1;
                        roll
                    }
                    _ => {
                        assert!(cpu.step(mem).is_none());
                        continue;
                    }
                };
                cpu.regs[15] = cpu.regs[14];
            }
            assert_eq!((cpu.regs[15], cpu.regs[13]), (0, SP));
            assert_eq!((cpu.regs[0], count), (u32::from(offer), draws));
        }
        for (level, progress, previous, state, ready) in [
            (98, 100, 0, 0u16, false),
            (99, 100, 0, 0, true),
            (99, 99, 0, 0, false),
            (99, 100, 1, 0, false),
            (99, 100, 0, 1, false),
            (99, 100, 0, 7, false),
        ] {
            mem.write_bytes(ENTRY + 11, &[previous]);
            mem.write_bytes(ENTRY + 30, &[progress]);
            mem.write_bytes(ACTOR + 58, &state.to_le_bytes());
            mem.write_bytes(ACTOR + 62, &[level]);
            mem.write_bytes(SCAN + 4, &1u16.to_le_bytes());
            cpu.regs[0] = SCAN;
            cpu.regs[13] = SP;
            cpu.regs[14] = 0;
            cpu.regs[15] = 0x2f70a8;
            for _ in 0..130 {
                match cpu.regs[15] {
                    0 | 0x2f7174 => break,
                    0x24c704 => {
                        cpu.regs[0] = SCAN;
                        cpu.regs[15] = cpu.regs[14];
                    }
                    _ => assert!(cpu.step(mem).is_none()),
                }
            }
            assert_eq!(cpu.regs[15], if ready { 0x2f7174 } else { 0 });
        }
        Ok(())
    }
}
