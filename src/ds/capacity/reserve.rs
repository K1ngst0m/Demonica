//! BMTE 0211A504. A reserve gets one independently rounded share per
//! passive, based on the protagonist's award before any host multiplier.
use super::Change;

// AJ9E 1E92F4 starts r11 at 0. Only living nonparticipants enter here.
// Keep both six-slot skill checks (#398, #399). Replace the raw encounter
// lookup and second level adjustment with the award stored at 1E9180.
// The shared store is at 1E9334. Leave 1E93F8 intact: active demons still
// branch there from 1E9428 for their minimum 1 EXP.
pub(super) fn changes() -> impl Iterator<Item = Change> {
    [
        (0x1e9378, 0xe320f000, 0xe5940070), // ldr r0,[r4,#112]
        (0x1e937c, 0xeb00c5ed, 0xe3500000), // cmp r0,#0
        (0x1e9380, 0xe58d0018, 0x0affffeb), // beq done
        (0x1e93a0, 0x13a0b005, 0x13a0b019), // movne r11,#25
        (0x1e93ac, 0xe59d0018, 0xe5942070), // ldr r2,[r4,#112]
        (0x1e93b0, 0x128bb00f, 0x13a00032), // movne r0,#50
        (0x1e93b4, 0xe28b1005, 0xe59f1290), // ldr r1,[pc,#656]
        (0x1e93b8, 0xe5900064, 0xe35b0000), // cmp r11,#0
        (0x1e93bc, 0xe0010190, 0x0a000003), // beq second
        (0x1e93c0, 0xe59f0284, 0xe0030b92), // mul r3,r2,r11
        (0x1e93c4, 0xe0801190, 0xe08bc391), // umull r12,r11,r1,r3
        (0x1e93c8, 0xe59d100c, 0xe1b0b2ab), // lsrs r11,r11,#5
        (0x1e93cc, 0xe1a0b2a0, 0x03a0b001), // moveq r11,#1
        (0x1e93d0, 0xe59d0000, 0xe3500000), // cmp r0,#0
        (0x1e93d4, 0xe5d0003e, 0x0affffd6), // beq done
        (0x1e93d8, 0xeb008d6f, 0xe0030092), // mul r3,r2,r0
        (0x1e93dc, 0xe001009b, 0xe080c391), // umull r12,r0,r1,r3
        (0x1e93e0, 0xe59f0264, 0xe1b002a0), // lsrs r0,r0,#5
        (0x1e93e4, 0xe0801190, 0x03a00001), // moveq r0,#1
        (0x1e93e8, 0xe1b0b2a0, 0xe08bb000), // add r11,r11,r0
        (0x1e93ec, 0x1affffd0, 0xeaffffd0), // b done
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
    use super::super::{translate, verify_scene};
    use mido::Result;
    use std::path::Path;
    use zakuro_core::{
        memory::{MemoryState, Permission},
        System,
    };
    use zakuro_fs::Title;

    #[test]
    #[ignore = "requires the player's AJ9E cartridge"]
    fn reserve_awards_use_the_hero_and_stack_after_rounding() -> Result<()> {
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
        const RESULTS: u32 = 0x400000;
        const ACTOR: u32 = 0x401000;
        const ROW: u32 = RESULTS + 148;
        const SP: u32 = 0x403000;
        let guard = 0x1e93f8;
        let original = mem.plain_read32(guard).unwrap();
        assert!(mem.write32_privileged(guard, 0));
        assert!(translate(&code, base, mem).is_err());
        assert!(mem.write32_privileged(guard, original));
        translate(&code, base, mem)?;
        verify_scene(mem)?;
        // Enter before the KO and participation checks. Only substitute
        // the party lookup and, on the active path, the level factor.
        for skills in [[0u16, 0], [398, 0], [0, 399], [399, 398]] {
            mem.write_bytes(ACTOR + 44, &skills[0].to_le_bytes());
            mem.write_bytes(ACTOR + 54, &skills[1].to_le_bytes());
            for hero in [0u32, 1, 2, 3, 4, 5, 7, 11, 100, 1003, 14976] {
                mem.write_bytes(RESULTS + 112, &hero.to_le_bytes());
                for (state, active) in [(0u16, false), (1, false), (7, false), (0, true)] {
                    mem.write_bytes(ACTOR + 58, &state.to_le_bytes());
                    mem.write_bytes(ROW + 28, &[u8::from(active)]);
                    mem.write_bytes(ROW + 4, &u32::MAX.to_le_bytes());
                    // The active path consumes the encounter share at sp+8.
                    let share = if hero == 1 { 1u32 } else { 600 };
                    mem.write_bytes(SP + 8, &share.to_le_bytes());
                    cpu.regs[4] = RESULTS;
                    cpu.regs[5] = ROW;
                    cpu.regs[6] = ACTOR;
                    cpu.regs[8] = 0x402000;
                    cpu.regs[11] = u32::MAX;
                    cpu.regs[13] = SP;
                    cpu.regs[15] = 0x1e92ec;
                    for _ in 0..140 {
                        match cpu.regs[15] {
                            0x1e933c => break,
                            0x249dd0 | 0x2580ec | 0x20c99c => {
                                cpu.regs[0] = match cpu.regs[15] {
                                    0x249dd0 => ACTOR,
                                    0x2580ec => 0x402000,
                                    _ => 50,
                                };
                                cpu.regs[15] = cpu.regs[14];
                            }
                            _ => assert!(cpu.step(mem).is_none()),
                        }
                    }
                    assert_eq!(cpu.regs[15], 0x1e933c);
                    let expected = if active {
                        (share / 2).max(1)
                    } else if state != 0 || hero == 0 {
                        0
                    } else {
                        u32::from(skills.contains(&398)) * (hero / 4).max(1)
                            + u32::from(skills.contains(&399)) * (hero / 2).max(1)
                    };
                    assert_eq!(
                        mem.plain_read32(ROW + 4),
                        Some(expected),
                        "{skills:?} {hero} {state} {active}"
                    );
                    assert_eq!(mem.plain_read32(RESULTS + 112), Some(hero));
                }
            }
        }
        Ok(())
    }
}
