//! Watchdog: resets the chip unless fed. Once started it cannot be stopped.
//!
//! Clocked from the 32 kHz RC oscillator; the timeout is `2 s << n`.

use crate::pac;
use crate::{Peri, peripherals};

/// Watchdog timeout.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u8)]
pub enum Timeout {
    /// About 2 s.
    S2 = 0,
    /// About 4 s.
    S4 = 1,
    /// About 8 s.
    S8 = 2,
    /// About 16 s.
    S16 = 3,
    /// About 32 s.
    S32 = 4,
    /// About 64 s.
    S64 = 5,
    /// About 128 s.
    S128 = 6,
    /// About 256 s.
    S256 = 7,
}

/// A running watchdog.
pub struct Watchdog<'d> {
    _p: Peri<'d, peripherals::WDT>,
}

impl<'d> Watchdog<'d> {
    /// Starts the watchdog in reset mode. It keeps running after this value
    /// is dropped; only a reset stops it.
    pub fn start(p: Peri<'d, peripherals::WDT>, timeout: Timeout) -> Self {
        // Watchdog clock follows the RTC: the 32 kHz RC oscillator.
        critical_section::with(|_| {
            pac::AON.clksel().modify(|v| *v &= !(1 << 16));
            pac::PCR.sw_clk1().modify(|w| w.set_wdt(true));
            pac::PCR.sw_reset2().modify(|w| w.set_wdt(false));
        });
        crate::sys::delay_us(2);
        critical_section::with(|_| pac::PCR.sw_reset2().modify(|w| w.set_wdt(true)));
        crate::sys::delay_us(2);
        let _ = pac::WDT.eoi().read();
        pac::WDT.torr().write_value(timeout as u32);
        pac::WDT.cr().write(|w| {
            w.set_wdt_en(true);
            w.set_rmod(false);
            w.set_rpl(7);
        });
        let w = Self { _p: p };
        w.feed();
        w
    }

    /// Restarts the countdown.
    pub fn feed(&self) {
        pac::WDT.crr().write_value(0x76);
    }
}
