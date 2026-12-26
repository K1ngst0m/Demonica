//! AJ9E victory rewards. Keep the guest's level, difficulty, reserve share,
//! sub-app and random adjustments, then scale the final integer awards.
use zakuro_aot::{
    runtime::{mem_read32, mem_write32},
    AotExecContext, OverrideFn, PluginState,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Boost {
    pub exp: u32,
    pub macca: u32,
}

impl Default for Boost {
    fn default() -> Self {
        Self { exp: 1, macca: 1 }
    }
}

const ADD_MONEY: u32 = 0x24bd58;
const VICTORY_RETURN: u32 = 0x2de4f0;
const PROFILE: u32 = 0x3a2e78;
const MAX_MONEY: u32 = 99_999_999;

impl Boost {
    pub fn hooks(self) -> &'static [(u32, OverrideFn)] {
        if self == Self::default() {
            &[]
        } else {
            &[(ADD_MONEY, add_money)]
        }
    }

    pub fn state(self) -> PluginState {
        PluginState([self.exp.into(), self.macca.into(), 0, 0])
    }
}

fn scaled(amount: u32, factor: u32, ceiling: u32) -> u32 {
    if amount as i32 <= 0 {
        return amount;
    }
    amount.saturating_mul(factor).min(ceiling)
}

// Only this call to the shared wallet routine is a battle payout. At this
// point r5 owns the results, including the already constructed TOTAL label.
// The guest consumes the EXP rows next (0x2de518, 0x2de614 and 0x1cf154).
// A level-up can visit the subsequent award code more than once.
unsafe fn victory(ec: &mut AotExecContext) {
    let ctx = &mut ec.ctx;
    let results = ctx.r[5];
    let count = mem_read32(ctx, results + 0x364);
    let money = ctx.r[0];
    if count > 18 || mem_read32(ctx, results + 0x68) != money {
        return;
    }
    let [exp, macca, ..] = ec.plugin_state.0;
    if exp > 1 {
        // One protagonist row followed by the populated demon records.
        for i in 0..=count {
            let address = results + 0x70 + 0x28 * i;
            let original = mem_read32(ctx, address);
            let award = scaled(original, exp as u32, i32::MAX as u32);
            if award != original {
                mem_write32(ctx, address, award);
            }
        }
    }
    if macca > 1 && money as i32 > 0 {
        let profile = mem_read32(ctx, PROFILE);
        let balance = mem_read32(ctx, profile + 0x704);
        let award = scaled(money, macca as u32, MAX_MONEY.saturating_sub(balance));
        ctx.r[0] = award;
        mem_write32(ctx, results + 0x68, award);
        let label = mem_read32(ctx, results + 0x3fc);
        if label != 0 {
            mem_write32(ctx, label + 0x50, award);
        }
    }
}

// Mido passes the live guest context and original ARM body. Follow the
// direct-call depth protocol and release Rust borrows before re-entry.
unsafe fn dispatch(ec: *mut AotExecContext, body: *const u8) {
    let ctx = &mut (*ec).ctx;
    ctx.r[15] = ADD_MONEY;
    ctx.thumb = 0;
    if ctx.depth >= 2048 {
        ctx.exit = recomp_abi::EXIT_UNWIND;
        return;
    }
    if ctx.r[14] == VICTORY_RETURN {
        victory(&mut *ec);
    }
    let enter: OverrideFn = std::mem::transmute((*ec).aot_enter_ptr);
    (*ec).ctx.depth += 1;
    enter(ec, body);
    (*ec).ctx.depth -= 1;
}

#[cfg(target_arch = "x86_64")]
unsafe extern "sysv64" fn add_money(ec: *mut AotExecContext, body: *const u8) {
    dispatch(ec, body)
}

#[cfg(not(target_arch = "x86_64"))]
unsafe extern "C" fn add_money(ec: *mut AotExecContext, body: *const u8) {
    dispatch(ec, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_after_rounding_and_never_turn_a_debit_into_income() {
        for factor in 2..=8 {
            assert_eq!(scaled(159, factor, i32::MAX as u32), 159 * factor);
            assert_eq!(scaled(46, factor, i32::MAX as u32), 46 * factor);
            assert_eq!(scaled(0, factor, MAX_MONEY), 0);
            assert_eq!(scaled((-200i32) as u32, factor, MAX_MONEY) as i32, -200);
        }
    }

    #[test]
    fn limit_winnings_to_wallet_space_without_overflow() {
        assert_eq!(scaled(861, 8, MAX_MONEY - 1134), 6888);
        assert_eq!(scaled(861, 8, 50), 50);
        assert_eq!(scaled(861, 8, 0), 0);
        assert_eq!(scaled(i32::MAX as u32, 8, MAX_MONEY), MAX_MONEY);
    }
}
