//! 8-bit SPI master (DesignWare APB SSI, 8-entry FIFOs), blocking or interrupt-driven.
//!
//! The driver is a bus only: drive chip select with a GPIO
//! [`Output`](crate::gpio::Output), e.g. through `embedded-hal-bus`'s `ExclusiveDevice`.
//! Transfers can pause SCK between frames. Cancelling aborts the transfer, including
//! any queued frames, but cannot undo clocks already sent or release the caller's CS.
//!
//! Async SPI uses `embassy-time` for stall timeouts and checking final bus idle.
//! With the HAL's `time-driver` feature disabled, supply an external Embassy time
//! driver and compatible timer queue.

use crate::dma::{self, DmaChannel};
use crate::gpio::{AnyPin, Pin, Pull, SealedPin};
use crate::interrupt::InterruptExt;
use crate::interrupt::typelevel::{Binding, Handler, Interrupt};
use crate::pac;
use crate::pac::iomux::vals::Fmux;
use crate::{Peri, PeripheralType, interrupt, rom, sys};
use core::cell::Cell;
use core::future::{Future, poll_fn};
use core::marker::PhantomData;
use core::pin::pin;
use core::task::{Poll, Waker};
use embassy_time::{Duration, Timer, with_timeout};
use embedded_hal::spi::ErrorKind;
pub use embedded_hal::spi::{MODE_0, MODE_1, MODE_2, MODE_3, Mode, Phase, Polarity};

const FIFO_DEPTH: usize = 8;
// Interrupt bits from the PHY6222 SDK's SPI_INT_STATUS_e (spi.h).
const TX_EMPTY: u32 = 1 << 0;
const TX_OVERFLOW: u32 = 1 << 1;
const RX_UNDERFLOW: u32 = 1 << 2;
const RX_OVERFLOW: u32 = 1 << 3;
const RX_THRESHOLD: u32 = 1 << 4;
const FAULTS: u32 = TX_OVERFLOW | RX_UNDERFLOW | RX_OVERFLOW;
// Leave room to observe the deadline before the 22-bit fine counter wraps.
const MAX_TIMEOUT_US: u32 = 1 << 21;

pub(crate) type IrqWaker = critical_section::Mutex<Cell<Option<Waker>>>;

/// SPI configuration.
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// SCK frequency in Hz; rounded to `pclk / even divider`, max `pclk / 2`.
    pub frequency: u32,
    /// Clock polarity and phase.
    pub mode: Mode,
    /// Time allowed without FIFO progress or for the bus to become idle, in
    /// microseconds. Use a value longer than one frame at the actual SCK rate.
    /// Clamped to 1–2,097,152 µs so the blocking driver's clock can measure
    /// it without ambiguity. Async timeouts have the time driver's resolution.
    pub timeout_us: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            frequency: 1_000_000,
            mode: MODE_0,
            timeout_us: 10_000,
        }
    }
}

/// SPI bus error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum Error {
    /// A received frame did not fit in the RX FIFO.
    Overrun,
    /// Another FIFO fault; contains the raw TX overflow/RX underflow bits.
    Fifo(u32),
    /// No FIFO progress, or the bus did not become idle, in time.
    Timeout,
    /// A DMA transfer parameter was rejected (e.g. buffer outside SRAM).
    Dma(dma::Error),
}

impl embedded_hal::spi::Error for Error {
    fn kind(&self) -> ErrorKind {
        match self {
            Self::Overrun => ErrorKind::Overrun,
            Self::Fifo(_) | Self::Timeout | Self::Dma(_) => ErrorKind::Other,
        }
    }
}

pub(crate) trait SealedInstance {
    fn regs() -> pac::spi::Spi;
    fn waker() -> &'static IrqWaker;
    fn enable_and_reset();
    fn disable_clock();
    /// Bit index in `COM.PERI_MASTER_SELECT`.
    const INDEX: u8;
    const SCK: Fmux;
    const MOSI: Fmux;
    const MISO: Fmux;
    const SSN: Fmux;
}

/// SPI instance.
#[allow(private_bounds)]
pub trait Instance: SealedInstance + PeripheralType + 'static + Send {
    /// The instance's interrupt.
    type Interrupt: Interrupt;
}

macro_rules! impl_instance {
    ($type:ident, $field:ident, $index:expr, $sck:ident, $mosi:ident, $miso:ident, $ssn:ident) => {
        impl $crate::spi::SealedInstance for $crate::peripherals::$type {
            fn regs() -> $crate::pac::spi::Spi {
                $crate::pac::$type
            }
            fn waker() -> &'static $crate::spi::IrqWaker {
                static WAKER: $crate::spi::IrqWaker = critical_section::Mutex::new(core::cell::Cell::new(None));
                &WAKER
            }
            fn enable_and_reset() {
                $crate::pac::PCR.sw_clk().modify(|w| w.$field(true));
                $crate::pac::PCR.sw_reset0().modify(|w| w.$field(false));
                $crate::pac::PCR.sw_reset0().modify(|w| w.$field(true));
            }
            fn disable_clock() {
                $crate::pac::PCR.sw_clk().modify(|w| w.$field(false));
            }
            const INDEX: u8 = $index;
            const SCK: $crate::pac::iomux::vals::Fmux = $crate::pac::iomux::vals::Fmux::$sck;
            const MOSI: $crate::pac::iomux::vals::Fmux = $crate::pac::iomux::vals::Fmux::$mosi;
            const MISO: $crate::pac::iomux::vals::Fmux = $crate::pac::iomux::vals::Fmux::$miso;
            const SSN: $crate::pac::iomux::vals::Fmux = $crate::pac::iomux::vals::Fmux::$ssn;
        }
        impl $crate::spi::Instance for $crate::peripherals::$type {
            type Interrupt = $crate::interrupt::typelevel::$type;
        }
    };
}
pub(crate) use impl_instance;

/// SPI interrupt handler; bind it with [`crate::bind_interrupts!`].
pub struct InterruptHandler<T: Instance>(PhantomData<T>);

impl<T: Instance> Handler<T::Interrupt> for InterruptHandler<T> {
    unsafe fn on_interrupt() {
        let waker = critical_section::with(|cs| {
            let r = T::regs();
            if r.isr().read() == 0 {
                return None; // stale NVIC pending bit
            }
            // FIFO interrupts are level-triggered. Mask before waking and let
            // the task service the FIFOs and arm the next wait.
            r.imr().write_value(0);
            T::waker().borrow(cs).take()
        });
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// Blocking driver mode.
pub struct Blocking;
/// Interrupt-driven driver mode.
pub struct Async;

#[derive(Clone, Copy)]
struct Irq {
    line: interrupt::Interrupt,
    waker: &'static IrqWaker,
}

impl Irq {
    fn new<T: Instance>() -> Self {
        Self {
            line: T::Interrupt::IRQ,
            waker: T::waker(),
        }
    }
}

/// SPI master, implementing blocking `SpiBus` and, in [`Async`] mode, async `SpiBus`.
pub struct Spi<'d, M = Blocking> {
    regs: pac::spi::Spi,
    index: u8,
    pins: [Option<Peri<'d, AnyPin>>; 3],
    reset: fn(),
    disable_clock: fn(),
    irq: Option<Irq>,
    timeout_us: u32,
    _mode: PhantomData<M>,
}

impl<'d> Spi<'d, Blocking> {
    /// Full-duplex master on `sck`, `mosi`, `miso`.
    pub fn new<T: Instance>(
        p: Peri<'d, T>,
        sck: Peri<'d, impl Pin>,
        mosi: Peri<'d, impl Pin>,
        miso: Peri<'d, impl Pin>,
        config: Config,
    ) -> Self {
        Self::new_inner(p, sck.into(), mosi.into(), Some(miso.into()), config, None)
    }

    /// Transmit-only master on `sck`, `mosi` (reads return 0).
    pub fn new_txonly<T: Instance>(
        p: Peri<'d, T>,
        sck: Peri<'d, impl Pin>,
        mosi: Peri<'d, impl Pin>,
        config: Config,
    ) -> Self {
        Self::new_inner(p, sck.into(), mosi.into(), None, config, None)
    }
}

impl<'d> Spi<'d, Async> {
    /// Full-duplex interrupt-driven master on `sck`, `mosi`, `miso`.
    pub fn new_async<T: Instance>(
        p: Peri<'d, T>,
        _irq: impl Binding<T::Interrupt, InterruptHandler<T>> + 'd,
        sck: Peri<'d, impl Pin>,
        mosi: Peri<'d, impl Pin>,
        miso: Peri<'d, impl Pin>,
        config: Config,
    ) -> Self {
        Self::new_inner(
            p,
            sck.into(),
            mosi.into(),
            Some(miso.into()),
            config,
            Some(Irq::new::<T>()),
        )
    }

    /// Transmit-only interrupt-driven master on `sck`, `mosi` (reads return 0).
    pub fn new_txonly_async<T: Instance>(
        p: Peri<'d, T>,
        _irq: impl Binding<T::Interrupt, InterruptHandler<T>> + 'd,
        sck: Peri<'d, impl Pin>,
        mosi: Peri<'d, impl Pin>,
        config: Config,
    ) -> Self {
        Self::new_inner(p, sck.into(), mosi.into(), None, config, Some(Irq::new::<T>()))
    }

    async fn run(&mut self, mut transfer: Transfer<'_>) -> Result<(), Error> {
        let mut op = Operation::new(self);
        let irq = self.irq.unwrap();
        let timeout = Duration::from_micros(u64::from(self.timeout_us));
        while !transfer.done() {
            transfer.advance(self.regs, self.pins[2].is_some())?;
            if !transfer.done() {
                let mask = FAULTS
                    | if transfer.sent != transfer.got {
                        RX_THRESHOLD
                    } else {
                        TX_EMPTY
                    };
                with_timeout(timeout, wait_interrupt(self.regs, irq, mask))
                    .await
                    .map_err(|_| Error::Timeout)?;
            }
        }
        // TX-empty can assert while the final frame is still shifting. There
        // is no BUSY-clear IRQ, so yield on the time driver for this tail only.
        if !is_idle(self.regs)? {
            with_timeout(timeout, async {
                loop {
                    Timer::after_ticks(1).await;
                    if is_idle(self.regs)? {
                        return Ok(());
                    }
                }
            })
            .await
            .map_err(|_| Error::Timeout)??;
        }
        op.complete = true;
        Ok(())
    }
}

impl<'d, M> Spi<'d, M> {
    fn new_inner<T: Instance>(
        _p: Peri<'d, T>,
        sck: Peri<'d, AnyPin>,
        mosi: Peri<'d, AnyPin>,
        miso: Option<Peri<'d, AnyPin>>,
        config: Config,
        irq: Option<Irq>,
    ) -> Self {
        if let Some(irq) = irq {
            irq.line.disable();
        }
        critical_section::with(|_| {
            T::enable_and_reset();
            pac::COM
                .peri_master_select()
                .modify(|v| *v |= (1 << T::INDEX) | (1 << (T::INDEX + 4)));
        });
        let r = T::regs();
        let mut cr0 = pac::spi::regs::Cr0::default();
        cr0.set_dfs(7);
        cr0.set_scpol(config.mode.polarity == Polarity::IdleHigh);
        cr0.set_scph(config.mode.phase == Phase::CaptureOnSecondTransition);
        cr0.set_tmod(pac::spi::vals::Tmod::TX_RX);
        let pclk = unsafe { rom::clk_get_pclk() };
        configure(r, cr0, divider(pclk, config.frequency));

        sck.set_function(T::SCK);
        mosi.set_function(T::MOSI);
        if let Some(p) = &miso {
            p.set_pull(Pull::None);
            p.set_function(T::MISO);
        }
        if let Some(irq) = irq {
            irq.line.set_priority(interrupt::Priority::P2);
            irq.line.unpend();
            unsafe { irq.line.enable() };
        }
        Self {
            regs: r,
            index: T::INDEX,
            pins: [Some(sck), Some(mosi), miso],
            reset: T::enable_and_reset,
            disable_clock: T::disable_clock,
            irq,
            timeout_us: config.timeout_us.clamp(1, MAX_TIMEOUT_US),
            _mode: PhantomData,
        }
    }

    fn tx_dma_request(&self) -> dma::TxRequest {
        if self.index == 0 {
            dma::TxRequest::Spi0
        } else {
            dma::TxRequest::Spi1
        }
    }

    fn rx_dma_request(&self) -> dma::RxRequest {
        if self.index == 0 {
            dma::RxRequest::Spi0
        } else {
            dma::RxRequest::Spi1
        }
    }

    /// Reads `rx` (which must reside in main SRAM) over SPI using a blocking
    /// DMA channel in RX-only mode (`Tmod::RX`). Automatically chunks buffers
    /// larger than `dma_ch.max_len()`.
    pub fn blocking_read_dma<DM>(&mut self, dma_ch: &mut DmaChannel<'_, DM>, rx: &mut [u8]) -> Result<(), Error> {
        if rx.is_empty() {
            return Ok(());
        }
        let r = self.regs;
        let saved_cr0 = r.cr0().read();
        let baud = r.baudr().read();
        let mut rx_cr0 = saved_cr0;
        rx_cr0.set_tmod(pac::spi::vals::Tmod::RX);

        let mut op = Operation::new(self);
        let req = self.rx_dma_request();
        let max = dma_ch.max_len();
        for chunk in rx.chunks_mut(max) {
            configure(r, rx_cr0, baud);
            r.ssienr().write_value(0);
            r.cr1().write_value((chunk.len() - 1) as u32);
            r.dmardlr().write_value(0);
            r.dmacr().write_value(0x01); // RDMAE
            r.ssienr().write_value(1);
            // Writing one dummy byte triggers `chunk.len()` SCK frames in Tmod::RX.
            let budget = u64::from(self.timeout_us) + wire_time_us(sys::pclk_hz(), baud, chunk.len());
            unsafe {
                dma_ch.read_triggered(req, chunk, || {
                    r.dr().write_value(0);
                    Some(budget)
                })
            }
            .map_err(blocking_dma_error)?;
            let start = sys::fine_time();
            while !is_idle(r)? {
                if sys::fine_delta(sys::fine_time(), start) >= self.timeout_us {
                    return Err(Error::Timeout);
                }
            }
        }
        r.dmacr().write_value(0);
        configure(r, saved_cr0, baud);
        op.complete = true;
        Ok(())
    }

    /// Reads `rx` (which must reside in main SRAM) over SPI using an async DMA
    /// channel (`DMAC` interrupt-driven, RX-only mode `Tmod::RX`). Automatically
    /// chunks buffers larger than `dma_ch.max_len()`.
    ///
    /// # Safety
    /// Once polled, the future must complete or be dropped in place before
    /// reusing the channel or buffers. Never leak a pending transfer.
    pub async unsafe fn read_dma_async(
        &mut self,
        dma_ch: &mut DmaChannel<'_, dma::Async>,
        rx: &mut [u8],
    ) -> Result<(), Error> {
        if rx.is_empty() {
            return Ok(());
        }
        let r = self.regs;
        let saved_cr0 = r.cr0().read();
        let baud = r.baudr().read();
        let mut rx_cr0 = saved_cr0;
        rx_cr0.set_tmod(pac::spi::vals::Tmod::RX);

        let mut op = Operation::new(self);
        let req = self.rx_dma_request();
        let max = dma_ch.max_len();
        let timeout = Duration::from_micros(u64::from(self.timeout_us));
        for chunk in rx.chunks_mut(max) {
            configure(r, rx_cr0, baud);
            r.ssienr().write_value(0);
            r.cr1().write_value((chunk.len() - 1) as u32);
            r.dmardlr().write_value(0);
            r.dmacr().write_value(0x01); // RDMAE
            r.ssienr().write_value(1);
            with_timeout(dma_deadline(timeout, baud, chunk.len()), unsafe {
                dma_ch.read_triggered_async(req, chunk, || r.dr().write_value(0))
            })
            .await
            .map_err(|_| Error::Timeout)?
            .map_err(Error::Dma)?;
            if !is_idle(r)? {
                with_timeout(timeout, async {
                    loop {
                        Timer::after_ticks(1).await;
                        if is_idle(r)? {
                            return Ok(());
                        }
                    }
                })
                .await
                .map_err(|_| Error::Timeout)??;
            }
        }
        r.dmacr().write_value(0);
        configure(r, saved_cr0, baud);
        op.complete = true;
        Ok(())
    }

    /// Full-duplex simultaneous SPI DMA transfer using two independent async
    /// DMA channels (`tx_dma` and `rx_dma`).
    ///
    /// Both `rx` and `tx` must have equal lengths and reside in main SRAM.
    /// Automatically chunks transfers to `tx_dma.max_len().min(rx_dma.max_len())`.
    ///
    /// # Safety
    /// Once polled, the future must complete or be dropped in place before
    /// reusing the channel or buffers. Never leak a pending transfer.
    pub async unsafe fn transfer_dma_async(
        &mut self,
        tx_dma: &mut DmaChannel<'_, dma::Async>,
        rx_dma: &mut DmaChannel<'_, dma::Async>,
        rx: &mut [u8],
        tx: &[u8],
    ) -> Result<(), Error> {
        if rx.len() != tx.len() {
            return Err(Error::Dma(dma::Error::LengthMismatch));
        }
        if tx.is_empty() {
            return Ok(());
        }
        if !dma::in_sram(tx.as_ptr() as usize, tx.len()) || !dma::in_sram(rx.as_ptr() as usize, rx.len()) {
            return Err(Error::Dma(dma::Error::NotInSram));
        }
        let timeout = Duration::from_micros(u64::from(self.timeout_us));
        let r = self.regs;
        let saved_cr0 = r.cr0().read();
        let baud = r.baudr().read();
        let mut op = Operation::new(self);
        configure(r, saved_cr0, baud);
        r.dmatdlr().write_value(0);
        r.dmardlr().write_value(0);
        r.dmacr().write_value(0x03); // TDMAE | RDMAE

        let tx_req = self.tx_dma_request();
        let rx_req = self.rx_dma_request();
        let max = tx_dma.max_len().min(rx_dma.max_len());
        for (rx_chunk, tx_chunk) in rx.chunks_mut(max).zip(tx.chunks(max)) {
            with_timeout(
                dma_deadline(timeout, baud, rx_chunk.len()),
                try_join_dma(unsafe { rx_dma.read_peripheral_async(rx_req, rx_chunk) }, unsafe {
                    tx_dma.write_peripheral_async(tx_req, tx_chunk)
                }),
            )
            .await
            .map_err(|_| Error::Timeout)?
            .map_err(Error::Dma)?;
        }

        if !is_idle(r)? {
            with_timeout(timeout, async {
                loop {
                    Timer::after_ticks(1).await;
                    if is_idle(r)? {
                        return Ok(());
                    }
                }
            })
            .await
            .map_err(|_| Error::Timeout)??;
        }
        r.dmacr().write_value(0);
        op.complete = true;
        Ok(())
    }

    /// Streams `tx` (which must reside in main SRAM) over SPI using a blocking
    /// DMA channel (TX-only mode; received bytes are ignored). Automatically
    /// chunks buffers larger than `dma_ch.max_len()`.
    pub fn blocking_write_dma<DM>(&mut self, dma_ch: &mut DmaChannel<'_, DM>, tx: &[u8]) -> Result<(), Error> {
        if tx.is_empty() {
            return Ok(());
        }
        let r = self.regs;
        let saved_cr0 = r.cr0().read();
        let baud = r.baudr().read();
        let mut tx_cr0 = saved_cr0;
        tx_cr0.set_tmod(pac::spi::vals::Tmod::TX);

        let mut op = Operation::new(self);
        configure(r, tx_cr0, baud);
        r.dmatdlr().write_value(0);
        r.dmacr().write_value(0x02); // TDMAE

        let req = self.tx_dma_request();
        let max = dma_ch.max_len();
        for chunk in tx.chunks(max) {
            let budget = u64::from(self.timeout_us) + wire_time_us(sys::pclk_hz(), baud, chunk.len());
            unsafe { dma_ch.write_timed(req, chunk, Some(budget)) }.map_err(blocking_dma_error)?;
        }

        let start = sys::fine_time();
        while !is_idle(r)? {
            if sys::fine_delta(sys::fine_time(), start) >= self.timeout_us {
                return Err(Error::Timeout);
            }
        }
        r.dmacr().write_value(0);
        configure(r, saved_cr0, baud);
        op.complete = true;
        Ok(())
    }

    /// Streams `tx` (which must reside in main SRAM) over SPI using an async
    /// DMA channel (`DMAC` interrupt-driven, TX-only mode; received bytes are
    /// ignored). Automatically chunks buffers larger than `dma_ch.max_len()`.
    ///
    /// # Safety
    /// Once polled, the future must complete or be dropped in place before
    /// reusing the channel or buffers. Never leak a pending transfer.
    pub async unsafe fn write_dma_async(
        &mut self,
        dma_ch: &mut DmaChannel<'_, dma::Async>,
        tx: &[u8],
    ) -> Result<(), Error> {
        if tx.is_empty() {
            return Ok(());
        }
        let r = self.regs;
        let saved_cr0 = r.cr0().read();
        let baud = r.baudr().read();
        let mut tx_cr0 = saved_cr0;
        tx_cr0.set_tmod(pac::spi::vals::Tmod::TX);

        let mut op = Operation::new(self);
        configure(r, tx_cr0, baud);
        r.dmatdlr().write_value(0);
        r.dmacr().write_value(0x02); // TDMAE

        let req = self.tx_dma_request();
        let max = dma_ch.max_len();
        let timeout = Duration::from_micros(u64::from(self.timeout_us));
        for chunk in tx.chunks(max) {
            with_timeout(dma_deadline(timeout, baud, chunk.len()), unsafe {
                dma_ch.write_peripheral_async(req, chunk)
            })
            .await
            .map_err(|_| Error::Timeout)?
            .map_err(Error::Dma)?;
        }

        if !is_idle(r)? {
            with_timeout(timeout, async {
                loop {
                    Timer::after_ticks(1).await;
                    if is_idle(r)? {
                        return Ok(());
                    }
                }
            })
            .await
            .map_err(|_| Error::Timeout)??;
        }
        r.dmacr().write_value(0);
        configure(r, saved_cr0, baud);
        op.complete = true;
        Ok(())
    }

    /// Clocks out `tx` while filling `rx`; the longer one sets the length
    /// (missing TX bytes are 0x00, extra RX bytes are discarded).
    pub fn blocking_transfer(&mut self, rx: &mut [u8], tx: &[u8]) -> Result<(), Error> {
        self.run_blocking(Transfer::new(Buffers::Separate { rx, tx }))
    }

    /// Transfers `buf` in place.
    pub fn blocking_transfer_in_place(&mut self, buf: &mut [u8]) -> Result<(), Error> {
        self.run_blocking(Transfer::new(Buffers::InPlace(buf)))
    }

    /// Writes `tx`, discarding received bytes.
    pub fn blocking_write(&mut self, tx: &[u8]) -> Result<(), Error> {
        self.blocking_transfer(&mut [], tx)
    }

    /// Reads into `rx`, sending 0x00.
    pub fn blocking_read(&mut self, rx: &mut [u8]) -> Result<(), Error> {
        self.blocking_transfer(rx, &[])
    }

    /// Waits until the last frame has left the shift register.
    pub fn blocking_flush(&mut self) -> Result<(), Error> {
        self.blocking_transfer(&mut [], &[])
    }

    fn run_blocking(&mut self, mut transfer: Transfer<'_>) -> Result<(), Error> {
        let mut op = Operation::new(self);
        let mut last_progress = sys::fine_time();
        while !transfer.done() {
            if transfer.advance(self.regs, self.pins[2].is_some())? {
                last_progress = sys::fine_time();
            } else if sys::fine_delta(sys::fine_time(), last_progress) >= self.timeout_us {
                return Err(Error::Timeout);
            }
        }
        while !is_idle(self.regs)? {
            if sys::fine_delta(sys::fine_time(), last_progress) >= self.timeout_us {
                return Err(Error::Timeout);
            }
        }
        op.complete = true;
        Ok(())
    }
}

// DMA reports only block completion. Allow the entire wire time in
// addition to the configured no-progress timeout.
fn dma_deadline(timeout: Duration, divider: u32, bytes: usize) -> Duration {
    timeout + Duration::from_micros(wire_time_us(sys::pclk_hz(), divider, bytes))
}

fn wire_time_us(pclk: u32, divider: u32, bytes: usize) -> u64 {
    let cycles = bytes as u64 * 8 * u64::from(divider);
    (cycles * 1_000_000).div_ceil(u64::from(pclk))
}

fn blocking_dma_error(error: dma::Error) -> Error {
    match error {
        dma::Error::Timeout => Error::Timeout,
        other => Error::Dma(other),
    }
}

fn divider(pclk: u32, sck: u32) -> u32 {
    pclk.div_ceil(sck.max(1)).clamp(2, 65534).next_multiple_of(2)
}

fn configure(r: pac::spi::Spi, cr0: pac::spi::regs::Cr0, baud: u32) {
    r.ssienr().write_value(0);
    r.imr().write_value(0);
    r.dmacr().write_value(0);
    let _ = r.icr().read();
    r.cr0().write_value(cr0);
    r.baudr().write_value(baud);
    r.rxftlr().write_value(0); // RX interrupt as soon as any frame is ready
    r.txftlr().write_value(0); // TX interrupt when the FIFO is empty
    r.ser().write_value(1);
    r.ssienr().write_value(1);
}

fn fifo_error(raw: u32) -> Result<(), Error> {
    match raw & FAULTS {
        0 => Ok(()),
        faults if faults & RX_OVERFLOW != 0 => Err(Error::Overrun),
        faults => Err(Error::Fifo(faults)),
    }
}

fn is_idle(r: pac::spi::Spi) -> Result<bool, Error> {
    let sr = r.sr().read();
    fifo_error(r.risr().read())?;
    Ok(sr.tfe() && !sr.busy())
}

async fn wait_interrupt(r: pac::spi::Spi, irq: Irq, mask: u32) {
    let mut armed = false;
    poll_fn(|cx| {
        critical_section::with(|cs| {
            if armed && r.imr().read() == 0 {
                return Poll::Ready(()); // acknowledged by the IRQ handler
            }
            let slot = irq.waker.borrow(cs);
            let old = slot.take();
            slot.set(match old {
                Some(old) if old.will_wake(cx.waker()) => Some(old),
                _ => Some(cx.waker().clone()),
            });
            if !armed {
                // The level IRQ stays asserted if the event happened before
                // arming. Publish the waker before unmasking the source.
                armed = true;
                r.imr().write_value(mask);
            }
            Poll::Pending
        })
    })
    .await
}

// Kept across every await; dropping a pending transfer, or returning an error,
// masks the IRQ, discards its waker and resets/reconfigures the SSI (both FIFOs).
struct Operation {
    regs: pac::spi::Spi,
    irq: Option<Irq>,
    reset: fn(),
    complete: bool,
}

impl Operation {
    fn new<M>(spi: &Spi<'_, M>) -> Self {
        Self {
            regs: spi.regs,
            irq: spi.irq,
            reset: spi.reset,
            complete: false,
        }
    }
}

impl Drop for Operation {
    fn drop(&mut self) {
        if self.complete {
            return; // last event was already masked and waker consumed
        }
        let r = self.regs;
        let waker = critical_section::with(|cs| {
            r.imr().write_value(0);
            r.dmacr().write_value(0);
            r.ssienr().write_value(0);
            let mut cr0 = r.cr0().read();
            cr0.set_tmod(pac::spi::vals::Tmod::TX_RX);
            let baud = r.baudr().read();
            (self.reset)();
            configure(r, cr0, baud);
            self.irq.and_then(|irq| {
                irq.line.unpend();
                irq.waker.borrow(cs).take()
            })
        });
        drop(waker);
    }
}

impl<M> Drop for Spi<'_, M> {
    fn drop(&mut self) {
        let waker = critical_section::with(|cs| {
            self.regs.imr().write_value(0);
            self.regs.ssienr().write_value(0);
            (self.disable_clock)();
            self.irq.and_then(|irq| {
                irq.line.disable();
                irq.line.unpend();
                irq.waker.borrow(cs).take()
            })
        });
        drop(waker);
        for p in self.pins.iter().flatten() {
            p.set_as_gpio();
        }
    }
}

enum Buffers<'a> {
    Separate { rx: &'a mut [u8], tx: &'a [u8] },
    InPlace(&'a mut [u8]),
}

struct Transfer<'a> {
    buffers: Buffers<'a>,
    len: usize,
    sent: usize,
    got: usize,
}

impl<'a> Transfer<'a> {
    fn new(buffers: Buffers<'a>) -> Self {
        let len = match &buffers {
            Buffers::Separate { rx, tx } => rx.len().max(tx.len()),
            Buffers::InPlace(buf) => buf.len(),
        };
        Self {
            buffers,
            len,
            sent: 0,
            got: 0,
        }
    }

    fn take_tx(&mut self) -> u8 {
        let byte = match &self.buffers {
            Buffers::Separate { tx, .. } => tx.get(self.sent).copied().unwrap_or(0),
            Buffers::InPlace(buf) => buf[self.sent],
        };
        self.sent += 1;
        byte
    }

    fn put_rx(&mut self, byte: u8) {
        let rx = match &mut self.buffers {
            Buffers::Separate { rx, .. } => rx,
            Buffers::InPlace(rx) => rx,
        };
        if let Some(dst) = rx.get_mut(self.got) {
            *dst = byte;
        }
        self.got += 1;
    }

    fn done(&self) -> bool {
        self.got == self.len
    }

    fn can_send(&self) -> bool {
        // Counting frames from enqueue through RX drain includes the frame in
        // the shift register and prevents RX overflow even if polling is delayed.
        self.sent < self.len && self.sent - self.got < FIFO_DEPTH
    }

    fn advance(&mut self, r: pac::spi::Spi, capture_rx: bool) -> Result<bool, Error> {
        fifo_error(r.risr().read())?;
        let before = (self.sent, self.got);
        while self.got < self.sent && r.sr().read().rfne() {
            let byte = r.dr().read() as u8;
            self.put_rx(if capture_rx { byte } else { 0 });
        }
        while self.can_send() && r.sr().read().tfnf() {
            r.dr().write_value(u32::from(self.take_tx()));
        }
        fifo_error(r.risr().read())?;
        Ok(before != (self.sent, self.got))
    }
}

impl<M> embedded_hal::spi::ErrorType for Spi<'_, M> {
    type Error = Error;
}

impl<M> embedded_hal::spi::SpiBus<u8> for Spi<'_, M> {
    fn read(&mut self, words: &mut [u8]) -> Result<(), Error> {
        self.blocking_read(words)
    }
    fn write(&mut self, words: &[u8]) -> Result<(), Error> {
        self.blocking_write(words)
    }
    fn transfer(&mut self, read: &mut [u8], write: &[u8]) -> Result<(), Error> {
        self.blocking_transfer(read, write)
    }
    fn transfer_in_place(&mut self, words: &mut [u8]) -> Result<(), Error> {
        self.blocking_transfer_in_place(words)
    }
    fn flush(&mut self) -> Result<(), Error> {
        self.blocking_flush()
    }
}

impl embedded_hal_async::spi::SpiBus<u8> for Spi<'_, Async> {
    async fn read(&mut self, words: &mut [u8]) -> Result<(), Error> {
        self.transfer(words, &[]).await
    }
    async fn write(&mut self, words: &[u8]) -> Result<(), Error> {
        self.transfer(&mut [], words).await
    }
    async fn transfer(&mut self, read: &mut [u8], write: &[u8]) -> Result<(), Error> {
        self.run(Transfer::new(Buffers::Separate { rx: read, tx: write })).await
    }
    async fn transfer_in_place(&mut self, words: &mut [u8]) -> Result<(), Error> {
        self.run(Transfer::new(Buffers::InPlace(words))).await
    }
    async fn flush(&mut self) -> Result<(), Error> {
        self.transfer(&mut [], &[]).await
    }
}

async fn try_join_dma(
    rx: impl Future<Output = Result<(), dma::Error>>,
    tx: impl Future<Output = Result<(), dma::Error>>,
) -> Result<(), dma::Error> {
    let mut rx = pin!(rx);
    let mut tx = pin!(tx);
    let (mut rx_done, mut tx_done) = (false, false);
    poll_fn(|cx| {
        // Always arm RX first. An error drops the other transfer immediately.
        if !rx_done {
            rx_done = rx.as_mut().poll(cx)?.is_ready();
        }
        if !tx_done {
            tx_done = tx.as_mut().poll(cx)?.is_ready();
        }
        if rx_done && tx_done {
            Poll::Ready(Ok(()))
        } else {
            Poll::Pending
        }
    })
    .await
}

/// SPI slave configuration.
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
pub struct SlaveConfig {
    /// Clock polarity and phase (must match the bus master).
    pub mode: Mode,
    /// Enable driving the MISO output line (`SLV_OE = 0` when `true`,
    /// tristated when `false`). Defaults to `true`.
    pub output_enable: bool,
}

impl Default for SlaveConfig {
    fn default() -> Self {
        Self {
            mode: MODE_0,
            output_enable: true,
        }
    }
}

/// 8-bit SPI slave (DesignWare APB SSI), blocking or interrupt-driven.
///
/// Per PHY6222 pin-mux conventions, `miso` (slave transmit) is routed to
/// `FMUX_SPIx_TX`, `mosi` (slave receive) to `FMUX_SPIx_RX`, `sck` to
/// `FMUX_SPIx_SCK`, and active-low `cs` to `FMUX_SPIx_SSN`.
pub struct SpiSlave<'d, M = Blocking> {
    regs: pac::spi::Spi,
    pins: [Peri<'d, AnyPin>; 4],
    reset: fn(),
    disable_clock: fn(),
    irq: Option<Irq>,
    _mode: PhantomData<M>,
}

impl<'d> SpiSlave<'d, Blocking> {
    /// Initializes a blocking SPI slave on `sck`, `mosi`, `miso`, and active-low `cs`.
    pub fn new<T: Instance>(
        p: Peri<'d, T>,
        sck: Peri<'d, impl Pin>,
        mosi: Peri<'d, impl Pin>,
        miso: Peri<'d, impl Pin>,
        cs: Peri<'d, impl Pin>,
        config: SlaveConfig,
    ) -> Self {
        Self::new_inner(p, sck.into(), mosi.into(), miso.into(), cs.into(), config, None)
    }
}

impl<'d> SpiSlave<'d, Async> {
    /// Initializes an interrupt-driven async SPI slave on `sck`, `mosi`, `miso`,
    /// and active-low `cs`.
    pub fn new_async<T: Instance>(
        p: Peri<'d, T>,
        _irq: impl Binding<T::Interrupt, InterruptHandler<T>> + 'd,
        sck: Peri<'d, impl Pin>,
        mosi: Peri<'d, impl Pin>,
        miso: Peri<'d, impl Pin>,
        cs: Peri<'d, impl Pin>,
        config: SlaveConfig,
    ) -> Self {
        Self::new_inner(
            p,
            sck.into(),
            mosi.into(),
            miso.into(),
            cs.into(),
            config,
            Some(Irq::new::<T>()),
        )
    }

    /// Asynchronously exchanges `tx` and `rx` bytes while clocked by an
    /// external SPI master.
    pub async fn transfer_async(&mut self, rx: &mut [u8], tx: &[u8]) -> Result<(), Error> {
        let r = self.regs;
        let irq = self.irq.unwrap();
        let cleanup = embassy_hal_internal::drop::OnDrop::new(|| {
            let waker = critical_section::with(|cs| {
                r.imr().write_value(0);
                r.ssienr().write_value(0); // discard both FIFOs
                let _ = r.icr().read();
                irq.line.unpend();
                r.ssienr().write_value(1);
                irq.waker.borrow(cs).take()
            });
            drop(waker);
        });
        let mut transfer = Transfer::new(Buffers::Separate { rx, tx });
        while !transfer.done() {
            transfer.advance(r, true)?;
            if !transfer.done() {
                let mask = FAULTS
                    | if transfer.sent != transfer.got {
                        RX_THRESHOLD
                    } else {
                        TX_EMPTY
                    };
                wait_interrupt(r, irq, mask).await;
            }
        }
        core::mem::forget(cleanup);
        Ok(())
    }
}

impl<'d, M> SpiSlave<'d, M> {
    fn new_inner<T: Instance>(
        _p: Peri<'d, T>,
        sck: Peri<'d, AnyPin>,
        mosi: Peri<'d, AnyPin>,
        miso: Peri<'d, AnyPin>,
        cs: Peri<'d, AnyPin>,
        config: SlaveConfig,
        irq: Option<Irq>,
    ) -> Self {
        if let Some(irq) = irq {
            irq.line.disable();
        }
        critical_section::with(|_| {
            T::enable_and_reset();
            // Clear master-select bit for this SPI instance (slave mode).
            pac::COM.peri_master_select().modify(|v| *v &= !(1 << T::INDEX));
        });
        let r = T::regs();
        let mut cr0 = pac::spi::regs::Cr0::default();
        cr0.set_dfs(7);
        cr0.set_scpol(config.mode.polarity == Polarity::IdleHigh);
        cr0.set_scph(config.mode.phase == Phase::CaptureOnSecondTransition);
        cr0.set_tmod(pac::spi::vals::Tmod::TX_RX);
        cr0.set_slv_oe(!config.output_enable);

        r.ssienr().write_value(0);
        r.imr().write_value(0);
        r.dmacr().write_value(0);
        let _ = r.icr().read();
        r.cr0().write_value(cr0);
        r.rxftlr().write_value(0);
        r.txftlr().write_value(0);
        r.ssienr().write_value(1);

        // Slave pin mapping: TX = MISO (out), RX = MOSI (in), SCK & SSN (in).
        sck.set_pull(Pull::None);
        sck.set_function(T::SCK);
        mosi.set_pull(Pull::None);
        mosi.set_function(T::MISO);
        miso.set_function(T::MOSI);
        cs.set_pull(Pull::Up);
        cs.set_function(T::SSN);

        if let Some(irq) = irq {
            irq.line.set_priority(interrupt::Priority::P2);
            irq.line.unpend();
            unsafe { irq.line.enable() };
        }
        Self {
            regs: r,
            pins: [sck, mosi, miso, cs],
            reset: T::enable_and_reset,
            disable_clock: T::disable_clock,
            irq,
            _mode: PhantomData,
        }
    }

    /// Blocking full-duplex slave exchange while clocked by an external master.
    pub fn blocking_transfer(&mut self, rx: &mut [u8], tx: &[u8]) -> Result<(), Error> {
        let mut transfer = Transfer::new(Buffers::Separate { rx, tx });
        while !transfer.done() {
            transfer.advance(self.regs, true)?;
        }
        Ok(())
    }

    /// Flushes the slave FIFOs by resetting and re-enabling the peripheral.
    pub fn reset_fifos(&mut self) {
        let r = self.regs;
        critical_section::with(|_| {
            r.imr().write_value(0);
            r.ssienr().write_value(0);
            let cr0 = r.cr0().read();
            (self.reset)();
            r.cr0().write_value(cr0);
            r.rxftlr().write_value(0);
            r.txftlr().write_value(0);
            r.ssienr().write_value(1);
        });
    }
}

impl<M> Drop for SpiSlave<'_, M> {
    fn drop(&mut self) {
        let waker = critical_section::with(|cs| {
            self.regs.imr().write_value(0);
            self.regs.ssienr().write_value(0);
            (self.disable_clock)();
            self.irq.and_then(|irq| {
                irq.line.disable();
                irq.line.unpend();
                irq.waker.borrow(cs).take()
            })
        });
        drop(waker);
        for p in &self.pins {
            p.set_as_gpio();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplex_error_does_not_wait_for_stalled_peer() {
        use core::future::{pending, ready};
        let mut cx = core::task::Context::from_waker(core::task::Waker::noop());
        let error = Err(dma::Error::NotInSram);
        let mut tx_failed = pin!(try_join_dma(pending(), ready(error)));
        assert_eq!(tx_failed.as_mut().poll(&mut cx), Poll::Ready(error));
        let mut rx_failed = pin!(try_join_dma(ready(error), async { panic!("TX must not start") }));
        assert_eq!(rx_failed.as_mut().poll(&mut cx), Poll::Ready(error));
    }

    #[test]
    fn blocking_dma_budget_includes_slow_wire_time() {
        assert_eq!(wire_time_us(16_000_000, 16, 2047), 16_376);
        assert_eq!(wire_time_us(48_000_000, 2, 1), 1);
        assert_eq!(wire_time_us(16_000_000, 65534, 2047), 32767 * 2047);
        assert_eq!(blocking_dma_error(dma::Error::Timeout), Error::Timeout);
        assert_eq!(
            blocking_dma_error(dma::Error::NotReady),
            Error::Dma(dma::Error::NotReady)
        );
    }

    #[test]
    fn divider_is_even_and_saturates() {
        assert_eq!(divider(16_000_000, 40_000_000), 2);
        assert_eq!(divider(16_000_000, 2_000_000), 8);
        assert_eq!(divider(16_000_000, 1_900_000), 10);
        assert_eq!(divider(u32::MAX, 1), 65534);
        assert_eq!(divider(16_000_000, 0), 65534);
    }

    #[test]
    fn fifo_levels_are_not_faults() {
        assert_eq!(fifo_error(TX_EMPTY | RX_THRESHOLD), Ok(()));
        assert_eq!(fifo_error(RX_OVERFLOW | TX_OVERFLOW), Err(Error::Overrun));
        assert_eq!(fifo_error(TX_EMPTY | RX_UNDERFLOW), Err(Error::Fifo(RX_UNDERFLOW)));
    }

    #[test]
    fn split_buffers_pad_and_discard() {
        let mut rx = [0; 3];
        let mut transfer = Transfer::new(Buffers::Separate { rx: &mut rx, tx: &[42] });
        assert_eq!(transfer.take_tx(), 42);
        transfer.put_rx(1);
        for byte in [2, 3] {
            assert_eq!(transfer.take_tx(), 0);
            transfer.put_rx(byte);
        }
        assert!(transfer.done());
        assert_eq!(rx, [1, 2, 3]);

        let mut rx = [0];
        let mut transfer = Transfer::new(Buffers::Separate {
            rx: &mut rx,
            tx: &[42, 43],
        });
        for byte in [42, 43] {
            assert_eq!(transfer.take_tx(), byte);
            transfer.put_rx(byte + 1);
        }
        assert!(transfer.done());
        assert_eq!(rx, [43]);
    }

    #[test]
    fn in_place_bounds_outstanding_frames() {
        let mut buf = [42; FIFO_DEPTH + 1];
        let mut transfer = Transfer::new(Buffers::InPlace(&mut buf));
        for _ in 0..FIFO_DEPTH {
            assert!(transfer.can_send());
            assert_eq!(transfer.take_tx(), 42);
        }
        assert!(!transfer.can_send());
        transfer.put_rx(2);
        assert!(transfer.can_send());
        assert_eq!(transfer.take_tx(), 42);
        for _ in 0..FIFO_DEPTH {
            transfer.put_rx(2);
        }
        assert!(!transfer.can_send());
        assert!(transfer.done());
        assert_eq!(buf, [2; FIFO_DEPTH + 1]);
    }
}
