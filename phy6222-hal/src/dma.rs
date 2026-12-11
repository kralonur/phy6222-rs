//! Multi-channel blocking and interrupt-driven async DMA copies and fills in
//! main SRAM (channels 0–3).
//!
//! Each channel supports single-block transfers of up to [`MAX_COPY_LEN`] items
//! (2,047 bytes for byte operations or 2,047 words / 8,188 bytes for 32-bit
//! word operations). Use [`Dma::new`] for blocking channel-0 transfers,
//! [`Dma::new_async`] for `DMAC` interrupt-driven async transfers, and
//! [`Dma::split`] to hand out all four independent hardware channels
//! (`ch0`..=`ch3`) to concurrent Embassy tasks.
//!
//! Safety guarantee: a hardware error or timeout **after starting a transfer
//! resets the SoC**, and dropping an in-flight async transfer waits for the
//! channel to finish before releasing borrowed buffers, preventing DMA
//! use-after-free.

use crate::interrupt::typelevel::{Binding, DMAC, Handler, Interrupt as TypeInterrupt};
use crate::interrupt::{InterruptExt, Priority};
use crate::{Peri, pac, peripherals};
use core::cell::Cell;
use core::future::poll_fn;
use core::marker::PhantomData;
use core::sync::atomic::{AtomicU8, Ordering};
use core::task::{Poll, Waker};
use critical_section::Mutex;
use embassy_hal_internal::drop::OnDrop;

/// Number of hardware DMA channels exposed by the PHY6222 DMAC.
pub const NUM_CHANNELS: usize = 4;
/// Maximum number of items (bytes or 32-bit words) per single DMA transfer
/// (the SDK's channel block limit).
pub const MAX_COPY_LEN: usize = 0x7ff;

// PHY6222 datasheet v1.2, figure 3: contiguous SRAM0, SRAM1 and SRAM2.
const SRAM_START: usize = 0x1fff_0000;
const SRAM_END: usize = 0x2000_0000;
const CONTROLLER_ENABLE: u32 = 1;
const ALL_CHANNELS_WE: u32 = 0x0F << 8;

// SDK dma.h/dma.c CTL bitfields:
//   [0]     INT_EN (produces raw completion status; unmasked per channel in async mode)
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

/// Bit mask for hardware channel `ch` (`0..4`).
const fn ch_bit(ch: u8) -> u32 {
    1u32 << (ch & 0x03)
}

/// Write-enable bit mask (`bit 8 + ch`) used by DMAC `mask_*` and `ch_en`.
const fn ch_we(ch: u8) -> u32 {
    1u32 << (8 + (ch & 0x03))
}

/// Blocking mode marker for [`Dma`] and [`DmaChannel`].
pub struct Blocking;
/// Interrupt-driven async mode marker for [`Dma`] and [`DmaChannel`].
pub struct Async;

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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum IrqResult {
    Done,
    Error,
}

struct IrqState {
    result: Mutex<Cell<Option<IrqResult>>>,
    waker: Mutex<Cell<Option<Waker>>>,
}

impl IrqState {
    const fn new() -> Self {
        Self {
            result: Mutex::new(Cell::new(None)),
            waker: Mutex::new(Cell::new(None)),
        }
    }

    fn clear(&self) {
        critical_section::with(|cs| {
            self.result.borrow(cs).set(None);
        });
    }

    fn complete(&self, res: IrqResult) {
        critical_section::with(|cs| {
            self.result.borrow(cs).set(Some(res));
            if let Some(w) = self.waker.borrow(cs).take() {
                w.wake();
            }
        });
    }

    fn poll_result(&self, cx: &core::task::Context<'_>) -> Poll<IrqResult> {
        critical_section::with(|cs| {
            if let Some(res) = self.result.borrow(cs).take() {
                Poll::Ready(res)
            } else {
                let slot = self.waker.borrow(cs);
                slot.set(Some(match slot.take() {
                    Some(old) if old.will_wake(cx.waker()) => old,
                    _ => cx.waker().clone(),
                }));
                Poll::Pending
            }
        })
    }
}

static CHANNEL_IRQS: [IrqState; NUM_CHANNELS] = [const { IrqState::new() }; NUM_CHANNELS];
static DMA_REFS: AtomicU8 = AtomicU8::new(0);

/// Interrupt handler for the `DMAC` interrupt. Bind with [`crate::bind_interrupts!`]
/// when using [`Dma::new_async`].
pub struct InterruptHandler;

impl Handler<DMAC> for InterruptHandler {
    unsafe fn on_interrupt() {
        let d = pac::DMAC;
        let tfr = d.status_tfr().read();
        let err = d.status_err().read();
        for ch in 0..NUM_CHANNELS as u8 {
            let bit = ch_bit(ch);
            if (tfr | err) & bit == 0 {
                continue;
            }
            let we = ch_we(ch);
            // Mask and clear this channel's interrupts before waking its task.
            d.mask_tfr().write_value(we);
            d.mask_err().write_value(we);
            d.clear_tfr().write_value(bit);
            d.clear_err().write_value(bit);
            let res = if err & bit != 0 {
                IrqResult::Error
            } else {
                IrqResult::Done
            };
            CHANNEL_IRQS[usize::from(ch)].complete(res);
        }
    }
}

fn release_dma_ref() -> bool {
    let prev = DMA_REFS.load(Ordering::Relaxed);
    if prev <= 1 {
        DMA_REFS.store(0, Ordering::Relaxed);
        true
    } else {
        DMA_REFS.store(prev - 1, Ordering::Relaxed);
        false
    }
}

fn shutdown_dmac() {
    crate::interrupt::Interrupt::DMAC.disable();
    pac::DMAC.cfg().write_value(0);
    critical_section::with(|_| pac::PCR.sw_clk().modify(|w| w.set_dma(false)));
}

/// Four independent hardware DMA channels returned by [`Dma::split`].
pub struct DmaChannels<'d, M = Blocking> {
    /// Hardware DMA channel 0.
    pub ch0: DmaChannel<'d, M>,
    /// Hardware DMA channel 1.
    pub ch1: DmaChannel<'d, M>,
    /// Hardware DMA channel 2.
    pub ch2: DmaChannel<'d, M>,
    /// Hardware DMA channel 3.
    pub ch3: DmaChannel<'d, M>,
}

/// Exclusive ownership of a single hardware DMA channel (`0..4`).
pub struct DmaChannel<'d, M = Blocking> {
    ch: u8,
    _lifetime: PhantomData<&'d mut peripherals::DMAC>,
    _mode: PhantomData<M>,
}

impl<'d, M> DmaChannel<'d, M> {
    /// Hardware channel index (`0..4`).
    pub const fn index(&self) -> u8 {
        self.ch
    }

    /// Blocking byte copy in main SRAM (up to [`MAX_COPY_LEN`] bytes).
    pub fn copy(&mut self, src: &[u8], dst: &mut [u8]) -> Result<(), Error> {
        let src_addr = src.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_copy(src_addr, src.len(), dst_addr, dst.len(), 1)?;
        if src.is_empty() {
            return Ok(());
        }
        transfer_blocking(self.ch, src_addr as u32, dst_addr as u32, src.len() as u32, CTL_COPY_U8)
    }

    /// Blocking 32-bit word copy in main SRAM (up to [`MAX_COPY_LEN`] words / 8,188 bytes).
    pub fn copy_u32(&mut self, src: &[u32], dst: &mut [u32]) -> Result<(), Error> {
        let src_addr = src.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_copy(src_addr, src.len(), dst_addr, dst.len(), 4)?;
        if src.is_empty() {
            return Ok(());
        }
        transfer_blocking(
            self.ch,
            src_addr as u32,
            dst_addr as u32,
            src.len() as u32,
            CTL_COPY_U32,
        )
    }

    /// Blocking byte fill in main SRAM (up to [`MAX_COPY_LEN`] bytes).
    pub fn fill(&mut self, value: u8, dst: &mut [u8]) -> Result<(), Error> {
        let pattern = Cell::new(value);
        let src_addr = pattern.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_fill(src_addr, dst_addr, dst.len(), 1)?;
        if dst.is_empty() {
            return Ok(());
        }
        let res = transfer_blocking(self.ch, src_addr as u32, dst_addr as u32, dst.len() as u32, CTL_FILL_U8);
        let _ = unsafe { core::ptr::read_volatile(pattern.as_ptr()) };
        res
    }

    /// Blocking 32-bit word fill in main SRAM (up to [`MAX_COPY_LEN`] words / 8,188 bytes).
    pub fn fill_u32(&mut self, value: u32, dst: &mut [u32]) -> Result<(), Error> {
        let pattern = Cell::new(value);
        let src_addr = pattern.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_fill(src_addr, dst_addr, dst.len(), 4)?;
        if dst.is_empty() {
            return Ok(());
        }
        let res = transfer_blocking(
            self.ch,
            src_addr as u32,
            dst_addr as u32,
            dst.len() as u32,
            CTL_FILL_U32,
        );
        let _ = unsafe { core::ptr::read_volatile(pattern.as_ptr()) };
        res
    }
}

impl DmaChannel<'_, Async> {
    /// Interrupt-driven async byte copy in main SRAM (up to [`MAX_COPY_LEN`] bytes).
    ///
    /// Cancellation-safe: dropping the future mid-transfer waits until the
    /// hardware channel finishes before releasing the borrowed slices.
    pub async fn copy_async(&mut self, src: &[u8], dst: &mut [u8]) -> Result<(), Error> {
        let src_addr = src.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_copy(src_addr, src.len(), dst_addr, dst.len(), 1)?;
        if src.is_empty() {
            return Ok(());
        }
        transfer_async(self.ch, src_addr as u32, dst_addr as u32, src.len() as u32, CTL_COPY_U8).await
    }

    /// Interrupt-driven async 32-bit word copy in main SRAM (up to [`MAX_COPY_LEN`]
    /// words / 8,188 bytes).
    pub async fn copy_u32_async(&mut self, src: &[u32], dst: &mut [u32]) -> Result<(), Error> {
        let src_addr = src.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_copy(src_addr, src.len(), dst_addr, dst.len(), 4)?;
        if src.is_empty() {
            return Ok(());
        }
        transfer_async(
            self.ch,
            src_addr as u32,
            dst_addr as u32,
            src.len() as u32,
            CTL_COPY_U32,
        )
        .await
    }

    /// Interrupt-driven async byte fill in main SRAM (up to [`MAX_COPY_LEN`] bytes).
    pub async fn fill_async(&mut self, value: u8, dst: &mut [u8]) -> Result<(), Error> {
        let pattern = Cell::new(value);
        let src_addr = pattern.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_fill(src_addr, dst_addr, dst.len(), 1)?;
        if dst.is_empty() {
            return Ok(());
        }
        let res = transfer_async(self.ch, src_addr as u32, dst_addr as u32, dst.len() as u32, CTL_FILL_U8).await;
        let _ = unsafe { core::ptr::read_volatile(pattern.as_ptr()) };
        res
    }

    /// Interrupt-driven async 32-bit word fill in main SRAM (up to [`MAX_COPY_LEN`]
    /// words / 8,188 bytes).
    pub async fn fill_u32_async(&mut self, value: u32, dst: &mut [u32]) -> Result<(), Error> {
        let pattern = Cell::new(value);
        let src_addr = pattern.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_fill(src_addr, dst_addr, dst.len(), 4)?;
        if dst.is_empty() {
            return Ok(());
        }
        let res = transfer_async(
            self.ch,
            src_addr as u32,
            dst_addr as u32,
            dst.len() as u32,
            CTL_FILL_U32,
        )
        .await;
        let _ = unsafe { core::ptr::read_volatile(pattern.as_ptr()) };
        res
    }
}

impl<M> Drop for DmaChannel<'_, M> {
    fn drop(&mut self) {
        if critical_section::with(|_| release_dma_ref()) {
            shutdown_dmac();
        }
    }
}

/// Exclusive access to the DMA controller (blocking or async).
pub struct Dma<'d, M = Blocking> {
    _peripheral: Peri<'d, peripherals::DMAC>,
    _mode: PhantomData<M>,
}

impl<'d> Dma<'d, Blocking> {
    /// Enable the clock, reset the DMA controller and configure all channels for polling.
    pub fn new(peripheral: Peri<'d, peripherals::DMAC>) -> Self {
        init_dmac();
        Self {
            _peripheral: peripheral,
            _mode: PhantomData,
        }
    }
}

impl<'d> Dma<'d, Async> {
    /// Enable the clock, reset the DMA controller and enable the `DMAC` interrupt
    /// for async transfers across all 4 hardware channels.
    pub fn new_async(peripheral: Peri<'d, peripherals::DMAC>, _irq: impl Binding<DMAC, InterruptHandler> + 'd) -> Self {
        init_dmac();
        for irq in &CHANNEL_IRQS {
            irq.clear();
        }
        DMAC::set_priority(Priority::P2);
        DMAC::unpend();
        unsafe { DMAC::enable() };
        Self {
            _peripheral: peripheral,
            _mode: PhantomData,
        }
    }

    /// Interrupt-driven async byte copy on channel 0 (up to [`MAX_COPY_LEN`] bytes).
    pub async fn copy_async(&mut self, src: &[u8], dst: &mut [u8]) -> Result<(), Error> {
        let src_addr = src.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_copy(src_addr, src.len(), dst_addr, dst.len(), 1)?;
        if src.is_empty() {
            return Ok(());
        }
        transfer_async(0, src_addr as u32, dst_addr as u32, src.len() as u32, CTL_COPY_U8).await
    }

    /// Interrupt-driven async 32-bit word copy on channel 0 (up to [`MAX_COPY_LEN`] words).
    pub async fn copy_u32_async(&mut self, src: &[u32], dst: &mut [u32]) -> Result<(), Error> {
        let src_addr = src.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_copy(src_addr, src.len(), dst_addr, dst.len(), 4)?;
        if src.is_empty() {
            return Ok(());
        }
        transfer_async(0, src_addr as u32, dst_addr as u32, src.len() as u32, CTL_COPY_U32).await
    }

    /// Interrupt-driven async byte fill on channel 0 (up to [`MAX_COPY_LEN`] bytes).
    pub async fn fill_async(&mut self, value: u8, dst: &mut [u8]) -> Result<(), Error> {
        let pattern = Cell::new(value);
        let src_addr = pattern.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_fill(src_addr, dst_addr, dst.len(), 1)?;
        if dst.is_empty() {
            return Ok(());
        }
        let res = transfer_async(0, src_addr as u32, dst_addr as u32, dst.len() as u32, CTL_FILL_U8).await;
        let _ = unsafe { core::ptr::read_volatile(pattern.as_ptr()) };
        res
    }

    /// Interrupt-driven async 32-bit word fill on channel 0 (up to [`MAX_COPY_LEN`] words).
    pub async fn fill_u32_async(&mut self, value: u32, dst: &mut [u32]) -> Result<(), Error> {
        let pattern = Cell::new(value);
        let src_addr = pattern.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_fill(src_addr, dst_addr, dst.len(), 4)?;
        if dst.is_empty() {
            return Ok(());
        }
        let res = transfer_async(0, src_addr as u32, dst_addr as u32, dst.len() as u32, CTL_FILL_U32).await;
        let _ = unsafe { core::ptr::read_volatile(pattern.as_ptr()) };
        res
    }
}

impl<'d, M> Dma<'d, M> {
    /// Splits the DMA controller into four independent channel handles
    /// (`ch0`..=`ch3`) that can be used concurrently from separate Embassy tasks.
    pub fn split(self) -> DmaChannels<'d, M> {
        critical_section::with(|_| DMA_REFS.store(NUM_CHANNELS as u8, Ordering::Relaxed));
        core::mem::forget(self);
        DmaChannels {
            ch0: DmaChannel {
                ch: 0,
                _lifetime: PhantomData,
                _mode: PhantomData,
            },
            ch1: DmaChannel {
                ch: 1,
                _lifetime: PhantomData,
                _mode: PhantomData,
            },
            ch2: DmaChannel {
                ch: 2,
                _lifetime: PhantomData,
                _mode: PhantomData,
            },
            ch3: DmaChannel {
                ch: 3,
                _lifetime: PhantomData,
                _mode: PhantomData,
            },
        }
    }

    /// Copy equal-length slices, both in main SRAM, up to [`MAX_COPY_LEN`] bytes
    /// (channel 0, blocking).
    ///
    /// Empty slices succeed without programming DMA. A hardware error or a
    /// timeout **after starting the transfer resets the SoC**.
    pub fn copy(&mut self, src: &[u8], dst: &mut [u8]) -> Result<(), Error> {
        let src_addr = src.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_copy(src_addr, src.len(), dst_addr, dst.len(), 1)?;
        if src.is_empty() {
            return Ok(());
        }
        transfer_blocking(0, src_addr as u32, dst_addr as u32, src.len() as u32, CTL_COPY_U8)
    }

    /// Copy equal-length 32-bit word slices in main SRAM, up to [`MAX_COPY_LEN`]
    /// words (8,188 bytes, channel 0, blocking).
    pub fn copy_u32(&mut self, src: &[u32], dst: &mut [u32]) -> Result<(), Error> {
        let src_addr = src.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_copy(src_addr, src.len(), dst_addr, dst.len(), 4)?;
        if src.is_empty() {
            return Ok(());
        }
        transfer_blocking(0, src_addr as u32, dst_addr as u32, src.len() as u32, CTL_COPY_U32)
    }

    /// Fill `dst` (in main SRAM, up to [`MAX_COPY_LEN`] bytes) with `value`
    /// using a fixed-source-address DMA transfer (channel 0, blocking).
    pub fn fill(&mut self, value: u8, dst: &mut [u8]) -> Result<(), Error> {
        let pattern = Cell::new(value);
        let src_addr = pattern.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_fill(src_addr, dst_addr, dst.len(), 1)?;
        if dst.is_empty() {
            return Ok(());
        }
        let res = transfer_blocking(0, src_addr as u32, dst_addr as u32, dst.len() as u32, CTL_FILL_U8);
        // Keep `pattern` materialized in SRAM until after DMA completes.
        let _ = unsafe { core::ptr::read_volatile(pattern.as_ptr()) };
        res
    }

    /// Fill `dst` (in main SRAM, up to [`MAX_COPY_LEN`] 32-bit words / 8,188 bytes)
    /// with `value` using a fixed-source-address 32-bit DMA transfer (channel 0, blocking).
    pub fn fill_u32(&mut self, value: u32, dst: &mut [u32]) -> Result<(), Error> {
        let pattern = Cell::new(value);
        let src_addr = pattern.as_ptr() as usize;
        let dst_addr = dst.as_mut_ptr() as usize;
        validate_fill(src_addr, dst_addr, dst.len(), 4)?;
        if dst.is_empty() {
            return Ok(());
        }
        let res = transfer_blocking(0, src_addr as u32, dst_addr as u32, dst.len() as u32, CTL_FILL_U32);
        let _ = unsafe { core::ptr::read_volatile(pattern.as_ptr()) };
        res
    }
}

impl<M> Drop for Dma<'_, M> {
    fn drop(&mut self) {
        if critical_section::with(|_| release_dma_ref()) {
            shutdown_dmac();
        }
    }
}

fn init_dmac() {
    critical_section::with(|_| {
        pac::PCR.sw_clk().modify(|w| w.set_dma(true));
        pac::PCR.sw_reset0().modify(|w| w.set_dma(false));
        pac::PCR.sw_reset0().modify(|w| w.set_dma(true));
        DMA_REFS.store(1, Ordering::Relaxed);
    });

    let d = pac::DMAC;
    d.cfg().write_value(CONTROLLER_ENABLE);
    // Mask all channel interrupts initially.
    d.mask_tfr().write_value(ALL_CHANNELS_WE);
    d.mask_block().write_value(ALL_CHANNELS_WE);
    d.mask_src_tran().write_value(ALL_CHANNELS_WE);
    d.mask_dst_tran().write_value(ALL_CHANNELS_WE);
    d.mask_err().write_value(ALL_CHANNELS_WE);
}

fn program_channel(ch: u8, src_addr: u32, dst_addr: u32, count: u32, ctl: u32) -> Result<(), Error> {
    let d = pac::DMAC;
    let bit = ch_bit(ch);
    if d.ch_en().read() & bit != 0 {
        return Err(Error::NotReady);
    }
    clear_status(ch);
    if (d.raw_tfr().read() | d.raw_err().read()) & bit != 0 {
        return Err(Error::NotReady);
    }

    let reg = d.ch(usize::from(ch));
    reg.sar().write_value(src_addr);
    reg.dar().write_value(dst_addr);
    reg.llp().write_value(0);
    reg.ctl_h().write_value(count);
    // Clear both peripheral-select fields and preserve the other reset settings.
    reg.cfg_h().modify(|w| *w &= !CFG_H_PERIPHERALS);
    reg.cfg().write_value(0);
    reg.ctl().write_value(ctl);
    Ok(())
}

fn finish_channel(ch: u8) {
    let d = pac::DMAC;
    let bit = ch_bit(ch);
    let we = ch_we(ch);
    d.ch_en().write_value(we);
    wait_for(ch, || d.ch_en().read() & bit == 0);
    clear_status(ch);
    cortex_m::asm::dmb();
}

fn transfer_blocking(ch: u8, src_addr: u32, dst_addr: u32, count: u32, ctl: u32) -> Result<(), Error> {
    let d = pac::DMAC;
    let bit = ch_bit(ch);
    let we = ch_we(ch);
    // Ensure IRQ is masked for this channel during blocking polling.
    d.mask_tfr().write_value(we);
    d.mask_err().write_value(we);
    program_channel(ch, src_addr, dst_addr, count, ctl)?;

    // Publish all buffer initialization and register writes before enabling DMA.
    cortex_m::asm::dmb();
    d.ch_en().write_value(we | bit);

    // From here, there is no path back to the caller without completion and
    // acknowledgement of channel disable.
    wait_for(ch, || d.raw_tfr().read() & bit != 0);
    finish_channel(ch);
    Ok(())
}

async fn transfer_async(ch: u8, src_addr: u32, dst_addr: u32, count: u32, ctl: u32) -> Result<(), Error> {
    let d = pac::DMAC;
    let bit = ch_bit(ch);
    let we = ch_we(ch);
    let irq = &CHANNEL_IRQS[usize::from(ch)];

    irq.clear();
    program_channel(ch, src_addr, dst_addr, count, ctl)?;

    // If this future is dropped before the ISR finishes, mask the channel's IRQ
    // and spin until hardware completion so borrowed buffers stay valid.
    let _guard = OnDrop::new(|| {
        d.mask_tfr().write_value(we);
        d.mask_err().write_value(we);
        if d.ch_en().read() & bit != 0 {
            wait_for(ch, || d.raw_tfr().read() & bit != 0);
        }
        finish_channel(ch);
        irq.clear();
    });

    // Unmask TFR + ERR interrupts for this channel and trigger DMA.
    d.mask_tfr().write_value(we | bit);
    d.mask_err().write_value(we | bit);
    cortex_m::asm::dmb();
    d.ch_en().write_value(we | bit);

    let res = poll_fn(|cx| irq.poll_result(cx)).await;
    core::mem::forget(_guard);
    if res == IrqResult::Error {
        crate::sys::reset();
    }
    finish_channel(ch);
    Ok(())
}

fn clear_status(ch: u8) {
    let d = pac::DMAC;
    let bit = ch_bit(ch);
    d.clear_tfr().write_value(bit);
    d.clear_block().write_value(bit);
    d.clear_src_tran().write_value(bit);
    d.clear_dst_tran().write_value(bit);
    d.clear_err().write_value(bit);
}

fn wait_for(ch: u8, mut done: impl FnMut() -> bool) {
    let bit = ch_bit(ch);
    for _ in 0..POLL_LIMIT {
        let done = done();
        if pac::DMAC.raw_err().read() & bit != 0 {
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
    use core::task::{Context, RawWaker, RawWakerVTable};

    #[test]
    fn ctl_bitfields_match_sdk() {
        assert_eq!(CTL_COPY_U8, 0x0001);
        assert_eq!(CTL_COPY_U32, 0x0025);
        assert_eq!(CTL_FILL_U8, 0x0401);
        assert_eq!(CTL_FILL_U32, 0x0425);
    }

    #[test]
    fn channel_masks_cover_all_four_hardware_channels() {
        for ch in 0..NUM_CHANNELS as u8 {
            assert_eq!(ch_bit(ch), 1 << ch);
            assert_eq!(ch_we(ch), 1 << (8 + ch));
        }
        assert_eq!(ALL_CHANNELS_WE, ch_we(0) | ch_we(1) | ch_we(2) | ch_we(3));
    }

    #[test]
    fn irq_state_notifies_done_and_error_independently_per_channel() {
        fn noop_waker() -> Waker {
            const VTABLE: RawWakerVTable = RawWakerVTable::new(|p| RawWaker::new(p, &VTABLE), |_| {}, |_| {}, |_| {});
            unsafe { Waker::from_raw(RawWaker::new(core::ptr::null(), &VTABLE)) }
        }
        let waker = noop_waker();
        let cx = Context::from_waker(&waker);

        let st = IrqState::new();
        assert_eq!(st.poll_result(&cx), Poll::Pending);
        st.complete(IrqResult::Done);
        assert_eq!(st.poll_result(&cx), Poll::Ready(IrqResult::Done));
        assert_eq!(st.poll_result(&cx), Poll::Pending);

        st.complete(IrqResult::Error);
        assert_eq!(st.poll_result(&cx), Poll::Ready(IrqResult::Error));
    }

    #[test]
    fn split_refcount_releases_only_on_last_channel() {
        DMA_REFS.store(NUM_CHANNELS as u8, Ordering::Relaxed);
        assert!(!release_dma_ref()); // 4 -> 3
        assert!(!release_dma_ref()); // 3 -> 2
        assert!(!release_dma_ref()); // 2 -> 1
        assert!(release_dma_ref()); // 1 -> 0
        assert!(release_dma_ref()); // saturates at 0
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
