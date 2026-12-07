//! Entropy from 32 kHz RC oscillator jitter.
//!
//! Each 32-bit word takes sixteen 2-bit samples of the RC32K tracking counter
//! (16 MHz ticks per 16 RC cycles), one every 17 RTC ticks: about 8 ms per
//! word. The bits are raw and unwhitened, so use them to seed a CSPRNG
//! (the vendor stack seeds AES with them), not directly as keys.

use crate::{Peri, pac, peripherals, rtc};

/// Jitter entropy source. Implements `rand_core` 0.9 `RngCore`.
pub struct Rng<'d> {
    _p: Peri<'d, peripherals::RNG>,
}

impl<'d> Rng<'d> {
    /// Takes the entropy source.
    pub fn new(p: Peri<'d, peripherals::RNG>) -> Self {
        Self { _p: p }
    }

    /// One 32-bit raw sample (blocks about 8 ms).
    pub fn next_u32(&mut self) -> u32 {
        let aon = pac::AON;
        let saved = aon.cal_rw().read();
        // Tracking on, 16 RC cycles per measurement.
        aon.cal_rw().write_value((saved & 0xFFFE_FE00) | 0x0108);
        let mut v = 0;
        for i in 0..16 {
            wait_rtc_ticks(17);
            v |= (aon.cal_ro(1).read() & 3) << (2 * i);
        }
        aon.cal_rw().write_value(saved);
        v
    }

    /// Fills `buf` with raw samples.
    pub fn fill_bytes(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(4) {
            let v = self.next_u32().to_le_bytes();
            chunk.copy_from_slice(&v[..chunk.len()]);
        }
    }
}

fn wait_rtc_ticks(n: u32) {
    let t0 = rtc::count();
    while rtc::elapsed_ticks(t0, rtc::count()) < n {}
}

impl rand_core::RngCore for Rng<'_> {
    fn next_u32(&mut self) -> u32 {
        Rng::next_u32(self)
    }
    fn next_u64(&mut self) -> u64 {
        u64::from(Rng::next_u32(self)) | (u64::from(Rng::next_u32(self)) << 32)
    }
    fn fill_bytes(&mut self, dst: &mut [u8]) {
        Rng::fill_bytes(self, dst)
    }
}
