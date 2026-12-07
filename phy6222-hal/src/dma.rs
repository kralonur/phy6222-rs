//! Blocking, single-block DMA copies between nonoverlapping SRAM byte slices.
//!
//! Only channel 0 is used. Peripheral requests, linked lists, flash and
//! interrupt-driven transfers are not exposed.

use crate::{Peri, pac, peripherals};

/// Maximum size of a single copy, in bytes (the SDK's channel 0 block limit).
pub const MAX_COPY_LEN: usize = 0x7ff;

// PHY6222 datasheet v1.2, figure 3: contiguous SRAM0, SRAM1 and SRAM2.
const SRAM_START: usize = 0x1fff_0000;
const SRAM_END: usize = 0x2000_0000;
const CH: u32 = 1;
const CH_WRITE_ENABLE: u32 = CH << 8;
const CONTROLLER_ENABLE: u32 = 1;

// SDK dma.h/dma.c: M2M flow, incrementing addresses, byte widths, one-beat
// bursts are all zero in CTL. Set INT_EN to produce the raw completion bit;
// the interrupt itself is masked at the controller.
const CTL: u32 = 1;
const CFG_H_PERIPHERALS: u32 = 0x1ff << 7;

// Bound the number of register observations without depending on a system
// timer. This is a fault-detection budget, not a wall-clock timeout.
const POLL_LIMIT: usize = 100_000;

/// Copy rejected before the DMA channel was started.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Error {
    /// Source and destination lengths differ.
    LengthMismatch,
    /// The copy exceeds [`MAX_COPY_LEN`].
    TooLong,
    /// A nonempty buffer is not wholly within main SRAM.
    NotInSram,
    /// The channel is active or its pending status could not be cleared.
    NotReady,
}

/// Exclusive blocking access to the DMA controller.
pub struct Dma<'d> {
    _peripheral: Peri<'d, peripherals::DMAC>,
}

impl<'d> Dma<'d> {
    /// Enable the clock, reset the DMA controller and configure channel 0 for polling.
    pub fn new(peripheral: Peri<'d, peripherals::DMAC>) -> Self {
        critical_section::with(|_| {
            pac::PCR.sw_clk().modify(|w| w.set_dma(true));
            pac::PCR.sw_reset0().modify(|w| w.set_dma(false));
            pac::PCR.sw_reset0().modify(|w| w.set_dma(true));
        });

        let d = pac::DMAC;
        d.cfg().write_value(CONTROLLER_ENABLE);
        d.mask_tfr().write_value(CH_WRITE_ENABLE);
        d.mask_block().write_value(CH_WRITE_ENABLE);
        d.mask_src_tran().write_value(CH_WRITE_ENABLE);
        d.mask_dst_tran().write_value(CH_WRITE_ENABLE);
        d.mask_err().write_value(CH_WRITE_ENABLE);
        Self {
            _peripheral: peripheral,
        }
    }

    /// Copy equal-length slices, both in main SRAM, up to [`MAX_COPY_LEN`] bytes.
    ///
    /// Empty slices succeed without programming DMA. A hardware error or a
    /// timeout **after starting the transfer resets the SoC**. The SDK uses
    /// channel-disable for cleanup but does not establish that a disabled channel
    /// or a peripheral reset drains outstanding bus accesses from an interrupted
    /// transfer. Only normal completion releases the caller's buffers.
    pub fn copy(&mut self, src: &[u8], dst: &mut [u8]) -> Result<(), Error> {
        let src_addr = src.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate(src_addr, src.len(), dst_addr, dst.len())?;
        if src.is_empty() {
            return Ok(());
        }

        let d = pac::DMAC;
        if d.ch_en().read() & CH != 0 {
            return Err(Error::NotReady);
        }
        clear_status();
        if (d.raw_tfr().read() | d.raw_err().read()) & CH != 0 {
            return Err(Error::NotReady);
        }

        let ch = d.ch(0);
        ch.sar().write_value(src_addr as u32);
        ch.dar().write_value(dst_addr as u32);
        ch.llp().write_value(0);
        ch.ctl_h().write_value(src.len() as u32);
        // Clear both peripheral-select fields and preserve the other reset settings.
        ch.cfg_h().modify(|w| *w &= !CFG_H_PERIPHERALS);
        ch.cfg().write_value(0);
        ch.ctl().write_value(CTL);

        // Publish all buffer initialization and register writes before enabling DMA.
        cortex_m::asm::dmb();
        d.ch_en().write_value(CH_WRITE_ENABLE | CH);

        // From here, there is no path back to the caller without completion and
        // acknowledgement of channel disable. No borrowed buffers escape to a
        // transfer handle, IRQ, or future that could be dropped or forgotten.
        wait_for(|| d.raw_tfr().read() & CH != 0);
        d.ch_en().write_value(CH_WRITE_ENABLE);
        wait_for(|| d.ch_en().read() & CH == 0);
        clear_status();
        cortex_m::asm::dmb();
        Ok(())
    }
}

impl Drop for Dma<'_> {
    fn drop(&mut self) {
        // A transfer that did not complete normally never returns to its caller.
        pac::DMAC.cfg().write_value(0);
        critical_section::with(|_| pac::PCR.sw_clk().modify(|w| w.set_dma(false)));
    }
}

fn clear_status() {
    let d = pac::DMAC;
    d.clear_tfr().write_value(CH);
    d.clear_block().write_value(CH);
    d.clear_src_tran().write_value(CH);
    d.clear_dst_tran().write_value(CH);
    d.clear_err().write_value(CH);
}

fn wait_for(mut done: impl FnMut() -> bool) {
    for _ in 0..POLL_LIMIT {
        let done = done();
        if pac::DMAC.raw_err().read() & CH != 0 {
            break;
        }
        if done {
            return;
        }
    }
    // A channel-disable readback or a peripheral reset is not documented as a
    // substitute for RawTfr when accesses may still be outstanding. Do not
    // resume Rust execution with the borrowed buffers in either failure case.
    crate::sys::reset();
}

fn validate(src: usize, src_len: usize, dst: usize, dst_len: usize) -> Result<(), Error> {
    if src_len != dst_len {
        return Err(Error::LengthMismatch);
    }
    if src_len == 0 {
        return Ok(());
    }
    if src_len > MAX_COPY_LEN {
        return Err(Error::TooLong);
    }
    if !in_sram(src, src_len) || !in_sram(dst, dst_len) {
        return Err(Error::NotInSram);
    }
    Ok(())
}

fn in_sram(addr: usize, len: usize) -> bool {
    addr >= SRAM_START && addr.checked_add(len).is_some_and(|end| end <= SRAM_END)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_lengths() {
        assert_eq!(validate(0, 0, 1, 0), Ok(()));
        assert_eq!(validate(SRAM_START, 1, SRAM_START + 4, 0), Err(Error::LengthMismatch));
        assert_eq!(
            validate(SRAM_START, MAX_COPY_LEN, SRAM_END - MAX_COPY_LEN, MAX_COPY_LEN),
            Ok(())
        );
        assert_eq!(
            validate(SRAM_START, MAX_COPY_LEN + 1, SRAM_START + 0x1000, MAX_COPY_LEN + 1),
            Err(Error::TooLong)
        );
    }

    #[test]
    fn complete_ranges_must_be_inside_main_sram() {
        assert_eq!(validate(SRAM_START, 1, SRAM_END - 1, 1), Ok(()));
        assert_eq!(validate(SRAM_START + 1, 3, SRAM_END - 3, 3), Ok(()));
        assert_eq!(validate(SRAM_START - 1, 1, SRAM_START, 1), Err(Error::NotInSram));
        assert_eq!(validate(SRAM_START, 2, SRAM_END - 1, 2), Err(Error::NotInSram));
        assert_eq!(validate(SRAM_START, 1, SRAM_END, 1), Err(Error::NotInSram));
        assert_eq!(validate(0x1100_0000, 1, SRAM_START, 1), Err(Error::NotInSram));
        assert_eq!(validate(SRAM_START, 1, usize::MAX, 1), Err(Error::NotInSram));
    }
}
