//! Always-on power management: system-off, timed RTC sleep-reset, flash deep
//! sleep, reset cause, and retained scratchpad registers.
//!
//! Unlike the vendor SDK's OSAL sleep (which relies on ROM BLE Link Layer
//! callbacks), [`system_off`] and [`sleep_rtc_reset`] put the chip into its
//! lowest-power AON states and resume through a clean reboot on wakeup. Two
//! 32-bit AON scratchpad registers ([`retained_read`] / [`retained_write`])
//! survive across sleep and warm resets.

use crate::{Peri, gpio, pac, rom, rtc};

const PWROFF_MAGIC: u32 = 0x5a5a_a5a5;
const PWRSLEEP_MAGIC: u32 = 0xa5a5_5a5a;

const RSTC_OFF_MODE: u32 = 2;
const RSTC_WARM_RESET: u32 = 4;

const RTC_MASK: u32 = 0x00ff_ffff;
const RTC_MIN_TICKS: u32 = 2;
const RTC_MAX_TICKS: u32 = RTC_MASK - 1;
const RTC_CMP0_EN_BITS: u32 = (1 << 15) | (1 << 18) | (1 << 20);
const SRAM_RET_MASK: u32 = 0x1f << 17;

/// Edge that wakes the chip from [`system_off`] or [`sleep_rtc_reset`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum WakeupPolarity {
    /// Wake on a low-to-high edge (configures an internal pull-down).
    Rising,
    /// Wake on a high-to-low edge (configures an internal strong pull-up).
    Falling,
}

/// A GPIO pin configured to wake the SoC from sleep or system-off.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct WakeupPin {
    pin: u8,
    polarity: WakeupPolarity,
}

impl WakeupPin {
    /// Creates a wakeup configuration for a GPIO pin.
    pub fn new(pin: Peri<'_, impl gpio::Pin>, polarity: WakeupPolarity) -> Self {
        Self {
            pin: pin.number(),
            polarity,
        }
    }

    /// Returns the dense pin index (`0..=22`).
    pub const fn pin_number(&self) -> u8 {
        self.pin
    }

    /// Returns the configured wakeup edge polarity.
    pub const fn polarity(&self) -> WakeupPolarity {
        self.polarity
    }
}

/// Cause of the most recent boot, decoded from `AON.SLEEP_R[0]`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum ResetReason {
    /// Cold power-on or external reset (`SLEEP_R[0] == 0`).
    ColdBoot,
    /// Wakeup from [`system_off`] (`SLEEP_R[0] == 2`).
    SystemOffWake,
    /// Software reset (`sys::reset`) or wakeup from [`sleep_rtc_reset`] (`SLEEP_R[0] == 4`).
    WarmReset,
    /// Unrecognized `SLEEP_R[0]` value.
    Other(u32),
}

/// Decodes a raw `AON.SLEEP_R[0]` value into a [`ResetReason`].
pub const fn decode_reset_reason(raw: u32) -> ResetReason {
    match raw {
        0 => ResetReason::ColdBoot,
        RSTC_OFF_MODE => ResetReason::SystemOffWake,
        RSTC_WARM_RESET => ResetReason::WarmReset,
        other => ResetReason::Other(other),
    }
}

/// Returns the reason the SoC most recently booted.
pub fn reset_reason() -> ResetReason {
    decode_reset_reason(pac::AON.sleep_r(0).read())
}

/// Returns the 64-bit hardware pad wakeup source bitmap captured by AON
/// (`P0..P31` in bits `0..=31`, `P32..P34` in bits `32..=34`).
pub fn wakeup_source_mask() -> u64 {
    let lo = u64::from(pac::AON.gpio_wakeup_src(0).read());
    let hi = u64::from(pac::AON.gpio_wakeup_src(1).read());
    lo | (hi << 32)
}

/// Returns `true` if `pin` was latched as a wakeup source on the last boot.
pub fn woke_by_pin(pin: &impl gpio::Pin) -> bool {
    let pad = gpio::PAD_INDEX[usize::from(pin.number())];
    (wakeup_source_mask() & (1u64 << pad)) != 0
}

/// User-available retained AON scratchpad slot (`AON.SLEEP_R[2..=3]`).
///
/// `SLEEP_R[0]` and `SLEEP_R[1]` are reserved by the ROM and HAL for reset
/// cause and crystal tracking state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum RetainedSlot {
    /// `AON.SLEEP_R[2]`.
    Slot0 = 2,
    /// `AON.SLEEP_R[3]`.
    Slot1 = 3,
}

/// Reads a 32-bit value preserved across sleep and warm reset.
pub fn retained_read(slot: RetainedSlot) -> u32 {
    pac::AON.sleep_r(slot as usize).read()
}

/// Writes a 32-bit value preserved across sleep and warm reset.
pub fn retained_write(slot: RetainedSlot, value: u32) {
    pac::AON.sleep_r(slot as usize).write_value(value);
}

/// Puts the internal SPI NOR flash into deep power-down mode.
///
/// Safe when executing from SRAM (`link.x`). Do **not** call while executing
/// code from XIP flash (`--features xip`), except immediately before entering
/// sleep from `.ramfunc`. Call [`flash_wake`] before reading or writing flash
/// again.
#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
pub fn flash_deep_sleep() {
    unsafe { rom::spif_set_deep_sleep() };
}

/// Releases the internal SPI NOR flash from deep power-down mode and waits for
/// it to stabilize (~250 µs via the RTC).
#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
pub fn flash_wake() {
    unsafe {
        rom::spif_release_deep_sleep();
        rom::WaitRTCCount(8);
    }
}

/// Enters `SYSTEM_OFF` mode (lowest power; RTC stopped).
///
/// Only the listed `wakeup_pins` (or a power cycle / reset) can wake the SoC.
/// Wakeup triggers a clean reboot with [`reset_reason`] returning
/// [`ResetReason::SystemOffWake`].
#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
pub fn system_off(wakeup_pins: &[WakeupPin]) -> ! {
    cortex_m::interrupt::disable();
    pac::AON.pmctl2_0().modify(|w| w.set_sw_clk32k(false));
    pac::AON.wakeup_mask(0).write_value(0);
    pac::AON.wakeup_mask(1).write_value(0);
    for wp in wakeup_pins {
        gpio::configure_wakeup_raw(wp.pin, wp.polarity == WakeupPolarity::Falling);
    }
    pac::AON.sleep_r(1).write_value(0);
    pac::AON.sleep_r(0).write_value(RSTC_OFF_MODE);
    pac::AON.pwroff().write_value(PWROFF_MAGIC);
    loop {
        core::hint::spin_loop();
    }
}

/// Computes the 24-bit RTC comparator target from the current counter and a
/// requested tick delay (clamped to `2..=0x00ff_fffe`).
pub(crate) const fn rtc_wake_target(now: u32, ticks: u32) -> u32 {
    let clamped = if ticks < RTC_MIN_TICKS {
        RTC_MIN_TICKS
    } else if ticks > RTC_MAX_TICKS {
        RTC_MAX_TICKS
    } else {
        ticks
    };
    now.wrapping_add(clamped) & RTC_MASK
}

/// Enters `SYSTEM_SLEEP` without SRAM retention, waking via a clean warm reset
/// after `rtc_ticks` ticks of the 32.768 kHz RTC (up to ~512 s) or on any edge
/// listed in `wakeup_pins`.
///
/// `rtc_ticks` is clamped to `2..=0x00ff_fffe`. Use [`retained_write`] before
/// sleeping if you need small state to survive the reset.
#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
pub fn sleep_rtc_reset(rtc_ticks: u32, wakeup_pins: &[WakeupPin]) -> ! {
    cortex_m::interrupt::disable();
    pac::AON.pmctl2_0().modify(|w| w.set_sw_clk32k(false));
    pac::AON.wakeup_mask(0).write_value(0);
    pac::AON.wakeup_mask(1).write_value(0);
    for wp in wakeup_pins {
        gpio::configure_wakeup_raw(wp.pin, wp.polarity == WakeupPolarity::Falling);
    }

    // Align to an RTC clock edge before arming comparator 0 (matches SDK `config_RTC0`).
    let now = rtc::count();
    unsafe { rom::WaitRTCCount(1) };
    let target = rtc_wake_target(now, rtc_ticks);
    pac::AON.rtccc(0).write_value(target);
    pac::AON.rtcctl().modify(|v| *v |= RTC_CMP0_EN_BITS);

    // Clear SRAM retention bits [21:17] in PMCTL2_0 so sleep draws minimal current.
    let pmctl2_0 = unsafe { pac::common::Reg::<u32, pac::common::RW>::from_ptr(pac::AON.pmctl2_0().as_ptr().cast()) };
    pmctl2_0.modify(|v| *v &= !SRAM_RET_MASK);

    pac::AON.sleep_r(1).write_value(0);
    pac::AON.sleep_r(0).write_value(RSTC_WARM_RESET);
    pac::AON.pwrslp().write_value(PWRSLEEP_MAGIC);
    loop {
        core::hint::spin_loop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_reason_decoding() {
        assert_eq!(decode_reset_reason(0), ResetReason::ColdBoot);
        assert_eq!(decode_reset_reason(2), ResetReason::SystemOffWake);
        assert_eq!(decode_reset_reason(4), ResetReason::WarmReset);
        assert_eq!(decode_reset_reason(99), ResetReason::Other(99));
    }

    #[test]
    fn rtc_target_clamps_and_wraps_24_bits() {
        assert_eq!(rtc_wake_target(100, 0), 102);
        assert_eq!(rtc_wake_target(100, 1), 102);
        assert_eq!(rtc_wake_target(100, 32_768), 32_868);
        assert_eq!(rtc_wake_target(0x00ff_fff0, 0x20), 0x10);
        assert_eq!(rtc_wake_target(0, u32::MAX), 0x00ff_fffe);
    }
}
