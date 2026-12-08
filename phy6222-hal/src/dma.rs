//! Blocking, single-block DMA copies and fills in main SRAM.
//!
//! Only channel 0 is used (up to [`MAX_COPY_LEN`] items per transfer: 2,047
//! bytes for byte operations or 2,047 words / 8,188 bytes for 32-bit word
//! operations). Peripheral requests, linked lists, flash and interrupt-driven
//! transfers are not exposed.

use crate::{Peri, pac, peripherals};

/// Maximum number of items (bytes or 32-bit words) per single DMA transfer
/// (the SDK's channel 0 block limit).
pub const MAX_COPY_LEN: usize = 0x7ff;

// PHY6222 datasheet v1.2, figure 3: contiguous SRAM0, SRAM1 and SRAM2.
const SRAM_START: usize = 0x1fff_0000;
const SRAM_END: usize = 0x2000_0000;
const CH: u32 = 1;
const CH_WRITE_ENABLE: u32 = CH << 8;
const CONTROLLER_ENABLE: u32 = 1;

// SDK dma.h/dma.c CTL bitfields:
//   [0]     INT_EN (produces raw completion status; masked at the controller)
//   [3:1]   DST_TR_WIDTH (0 = byte, 2 = 32-bit word)
//   [6:4]   SRC_TR_WIDTH (0 = byte, 2 = 32-bit word)
//   [8:7]   DINC (0 = inc, 2 = no change)
//   [10:9]  SINC (0 = inc, 2 = no change)
//   [22:20] TT_FC (0 = M2M)
const CTL_INT_EN: u32 = 1;
const WIDTH_BYTE: u32 = 0;
const WIDTH_WORD: u32 = 2;
const INC_INCREMENT: u32 = 0;
const INC_NO_CHANGE: u32 = 2;

const fn ctl_m2m(width: u32, src_inc: u32, dst_inc: u32) -> u32 {
    CTL_INT_EN | (width << 1) | (width << 4) | (dst_inc << 7) | (src_inc << 9)
}

const CTL_COPY_U8: u32 = ctl_m2m(WIDTH_BYTE, INC_INCREMENT, INC_INCREMENT);
const CTL_COPY_U32: u32 = ctl_m2m(WIDTH_WORD, INC_INCREMENT, INC_INCREMENT);
const CTL_FILL_U8: u32 = ctl_m2m(WIDTH_BYTE, INC_NO_CHANGE, INC_INCREMENT);
const CTL_FILL_U32: u32 = ctl_m2m(WIDTH_WORD, INC_NO_CHANGE, INC_INCREMENT);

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
        validate_copy(src_addr, src.len(), dst_addr, dst.len(), 1)?;
        if src.is_empty() {
            return Ok(());
        }
        self.transfer_raw(src_addr as u32, dst_addr as u32, src.len() as u32, CTL_COPY_U8)
    }

    /// Copy equal-length 32-bit word slices in main SRAM, up to [`MAX_COPY_LEN`]
    /// words (8,188 bytes).
    ///
    /// Uses 32-bit bus transfers (`4x` throughput vs [`Self::copy`]). Follows
    /// the same fault-reset guarantee as [`Self::copy`].
    pub fn copy_u32(&mut self, src: &[u32], dst: &mut [u32]) -> Result<(), Error> {
        let src_addr = src.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_copy(src_addr, src.len(), dst_addr, dst.len(), 4)?;
        if src.is_empty() {
            return Ok(());
        }
        self.transfer_raw(src_addr as u32, dst_addr as u32, src.len() as u32, CTL_COPY_U32)
    }

    /// Fill `dst` (in main SRAM, up to [`MAX_COPY_LEN`] bytes) with `value`
    /// using a fixed-source-address DMA transfer.
    pub fn fill(&mut self, value: u8, dst: &mut [u8]) -> Result<(), Error> {
        let pattern = core::cell::Cell::new(value);
        let src_addr = pattern.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_fill(src_addr, dst_addr, dst.len(), 1)?;
        if dst.is_empty() {
            return Ok(());
        }
        let res = self.transfer_raw(src_addr as u32, dst_addr as u32, dst.len() as u32, CTL_FILL_U8);
        // Keep `pattern` materialized in SRAM until after DMA completes.
        let _ = unsafe { core::ptr::read_volatile(pattern.as_ptr()) };
        res
    }

    /// Fill `dst` (in main SRAM, up to [`MAX_COPY_LEN`] 32-bit words / 8,188 bytes)
    /// with `value` using a fixed-source-address 32-bit DMA transfer.
    pub fn fill_u32(&mut self, value: u32, dst: &mut [u32]) -> Result<(), Error> {
        let pattern = core::cell::Cell::new(value);
        let src_addr = pattern.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_fill(src_addr, dst_addr, dst.len(), 4)?;
        if dst.is_empty() {
            return Ok(());
        }
        let res = self.transfer_raw(src_addr as u32, dst_addr as u32, dst.len() as u32, CTL_FILL_U32);
        let _ = unsafe { core::ptr::read_volatile(pattern.as_ptr()) };
        res
    }

    fn transfer_raw(&mut self, src_addr: u32, dst_addr: u32, count: u32, ctl: u32) -> Result<(), Error> {
        let d = pac::DMAC;
        if d.ch_en().read() & CH != 0 {
            return Err(Error::NotReady);
        }
        clear_status();
        if (d.raw_tfr().read() | d.raw_err().read()) & CH != 0 {
            return Err(Error::NotReady);
        }

        let ch = d.ch(0);
        ch.sar().write_value(src_addr);
        ch.dar().write_value(dst_addr);
        ch.llp().write_value(0);
        ch.ctl_h().write_value(count);
        // Clear both peripheral-select fields and preserve the other reset settings.
        ch.cfg_h().modify(|w| *w &= !CFG_H_PERIPHERALS);
        ch.cfg().write_value(0);
        ch.ctl().write_value(ctl);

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

fn validate_copy(src: usize, src_len: usize, dst: usize, dst_len: usize, elem_size: usize) -> Result<(), Error> {
    if src_len != dst_len {
        return Err(Error::LengthMismatch);
    }
    if src_len == 0 {
        return Ok(());
    }
    if src_len > MAX_COPY_LEN {
        return Err(Error::TooLong);
    }
    let bytes = src_len.checked_mul(elem_size).ok_or(Error::TooLong)?;
    if !in_sram(src, bytes) || !in_sram(dst, bytes) {
        return Err(Error::NotInSram);
    }
    Ok(())
}

fn validate_fill(src: usize, dst: usize, dst_len: usize, elem_size: usize) -> Result<(), Error> {
    if dst_len == 0 {
        return Ok(());
    }
    if dst_len > MAX_COPY_LEN {
        return Err(Error::TooLong);
    }
    let bytes = dst_len.checked_mul(elem_size).ok_or(Error::TooLong)?;
    if !in_sram(src, elem_size) || !in_sram(dst, bytes) {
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
    fn ctl_bitfields_match_sdk() {
        assert_eq!(CTL_COPY_U8, 0x0001);
        assert_eq!(CTL_COPY_U32, 0x0025);
        assert_eq!(CTL_FILL_U8, 0x0401);
        assert_eq!(CTL_FILL_U32, 0x0425);
    }

    #[test]
    fn copy_lengths() {
        assert_eq!(validate_copy(0, 0, 1, 0, 1), Ok(()));
        assert_eq!(
            validate_copy(SRAM_START, 1, SRAM_START + 4, 0, 1),
            Err(Error::LengthMismatch)
        );
        assert_eq!(
            validate_copy(SRAM_START, MAX_COPY_LEN, SRAM_END - MAX_COPY_LEN, MAX_COPY_LEN, 1),
            Ok(())
        );
        assert_eq!(
            validate_copy(SRAM_START, MAX_COPY_LEN + 1, SRAM_START + 0x1000, MAX_COPY_LEN + 1, 1),
            Err(Error::TooLong)
        );
    }

    #[test]
    fn word_copy_and_fill_validate_byte_spans() {
        assert_eq!(
            validate_copy(SRAM_START, MAX_COPY_LEN, SRAM_START + 0x4000, MAX_COPY_LEN, 4),
            Ok(())
        );
        assert_eq!(validate_copy(SRAM_START, 2, SRAM_END - 4, 2, 4), Err(Error::NotInSram));
        assert_eq!(validate_fill(0, 0, 0, 1), Ok(()));
        assert_eq!(validate_fill(SRAM_START, SRAM_START + 4, 16, 4), Ok(()));
        assert_eq!(validate_fill(0x1100_0000, SRAM_START + 4, 16, 4), Err(Error::NotInSram));
        assert_eq!(
            validate_fill(SRAM_START, SRAM_START + 4, MAX_COPY_LEN + 1, 4),
            Err(Error::TooLong)
        );
    }

    #[test]
    fn complete_ranges_must_be_inside_main_sram() {
        assert_eq!(validate_copy(SRAM_START, 1, SRAM_END - 1, 1, 1), Ok(()));
        assert_eq!(validate_copy(SRAM_START + 1, 3, SRAM_END - 3, 3, 1), Ok(()));
        assert_eq!(
            validate_copy(SRAM_START - 1, 1, SRAM_START, 1, 1),
            Err(Error::NotInSram)
        );
        assert_eq!(validate_copy(SRAM_START, 2, SRAM_END - 1, 2, 1), Err(Error::NotInSram));
        assert_eq!(validate_copy(SRAM_START, 1, SRAM_END, 1, 1), Err(Error::NotInSram));
        assert_eq!(validate_copy(0x1100_0000, 1, SRAM_START, 1, 1), Err(Error::NotInSram));
        assert_eq!(validate_copy(SRAM_START, 1, usize::MAX, 1, 1), Err(Error::NotInSram));
    }
}
