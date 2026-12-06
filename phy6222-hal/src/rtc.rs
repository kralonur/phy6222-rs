//! Read-only access to the SoC's 24-bit always-on counter.
//!
//! The RTC runs from the nominal 32.768 kHz RC oscillator after [`crate::init`],
//! with or without `time-driver`. The counter also serves ROM and Embassy time;
//! this driver does not expose start/stop, resets, compare registers, or IRQs.

use crate::{Peri, pac, peripherals, rom};

/// Nominal RTC tick frequency in hertz (the internal RC oscillator can drift).
pub const TICK_HZ: u32 = 32_768;
const COUNTER_MASK: u32 = 0x00ff_ffff;

/// Read-only RTC counter handle.
pub struct Rtc<'d> {
    _p: Peri<'d, peripherals::RTC>,
}

impl<'d> Rtc<'d> {
    /// Takes the RTC handle without changing the counter or its clock.
    pub fn new(p: Peri<'d, peripherals::RTC>) -> Self {
        Self { _p: p }
    }

    /// Reads the current counter, which wraps after 2²⁴ ticks (nominally 512 s).
    pub fn count(&self) -> u32 {
        count()
    }
}

/// Returns the elapsed RTC ticks between two readings less than one wrap apart.
pub const fn elapsed_ticks(start: u32, end: u32) -> u32 {
    end.wrapping_sub(start) & COUNTER_MASK
}

pub(crate) fn count() -> u32 {
    // Use the same ROM read routine as the SDK's datetime code.
    unsafe { rom::rtc_get_counter() & COUNTER_MASK }
}

pub(crate) fn init() {
    // SDK clock.h: bit 0 runs the RTC; bit 1 clears the counter on write.
    // Preserve ROM/bootloader compare and IRQ configuration without requesting a clear.
    critical_section::with(|_| pac::AON.rtcctl().modify(|w| *w = (*w & !(1 << 1)) | 1));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elapsed_wraps_at_24_bits() {
        assert_eq!(elapsed_ticks(7, 8), 1);
        assert_eq!(elapsed_ticks(COUNTER_MASK - 1, 1), 3);
        assert_eq!(elapsed_ticks(100, 100), 0);
    }
}
