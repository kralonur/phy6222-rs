//! UART drivers: [`BufferedUart`] (interrupt-driven, ring-buffered RX + async I/O)
//! and [`Uart`] (lightweight polling driver requiring no IRQ binding or RX ring).
//!
//! Both blocking and async embedded I/O are supported. Async transmit waits
//! for FIFO space using the UART interrupt. Async flush also uses Embassy time
//! to wait for the last byte to leave the shift register; without the HAL's
//! `time-driver` feature, provide an Embassy time driver to use async flush.
//! Any pin can carry TX or RX.

use crate::gpio::{AnyPin, Pin, Pull, SealedPin};
use crate::interrupt::typelevel::{Binding, Interrupt};
use crate::pac;
use crate::pac::iomux::vals::Fmux;
use crate::pac::uart::regs::Lsr;
use crate::pac::uart::vals::{DataBits, Iid, RxTrigger};
use crate::{Peri, PeripheralType, rom};
use core::cell::Cell;
use core::future::poll_fn;
use core::marker::PhantomData;
use core::task::{Poll, Waker};
use critical_section::{CriticalSection, Mutex};
use embassy_hal_internal::atomic_ring_buffer::RingBuffer;
use embassy_hal_internal::drop::OnDrop;

const FIFO_DEPTH: usize = 16;

/// A UART receive error. Transmitting does not consume pending receive errors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum Error {
    /// The hardware RX FIFO overran and lost data.
    Overrun,
    /// A byte had incorrect parity and was discarded.
    Parity,
    /// A byte had an invalid stop bit and was discarded.
    Framing,
    /// A break was detected on the RX line.
    Break,
    /// The software RX buffer was full and a byte was discarded.
    BufferOverflow,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Overrun => "UART receive FIFO overrun",
            Self::Parity => "UART parity error",
            Self::Framing => "UART framing error",
            Self::Break => "UART break detected",
            Self::BufferOverflow => "UART receive buffer overflow",
        })
    }
}

impl core::error::Error for Error {}

impl embedded_io::Error for Error {
    fn kind(&self) -> embedded_io::ErrorKind {
        match self {
            Self::Parity | Self::Framing | Self::Break => embedded_io::ErrorKind::InvalidData,
            Self::Overrun | Self::BufferOverflow => embedded_io::ErrorKind::Other,
        }
    }
}

impl Error {
    const BAD_BYTE: u8 = Self::Break.bit() | Self::Framing.bit() | Self::Parity.bit();
    const ALL: [Self; 5] = [
        Self::Overrun,
        Self::Break,
        Self::Framing,
        Self::Parity,
        Self::BufferOverflow,
    ];

    const fn bit(self) -> u8 {
        1 << self as u8
    }

    fn take_pending(bits: &Cell<u8>) -> Option<Self> {
        let pending = bits.get();
        let error = Self::ALL.into_iter().find(|e| pending & e.bit() != 0)?;
        bits.set(pending & !error.bit());
        Some(error)
    }
}

fn rx_line_errors(lsr: Lsr) -> u8 {
    // Break can also set the framing/parity flags for the same byte.
    let mut bits = if lsr.oe() { Error::Overrun.bit() } else { 0 };
    if lsr.bi() {
        bits |= Error::Break.bit();
    } else {
        if lsr.fe() {
            bits |= Error::Framing.bit();
        }
        if lsr.pe() {
            bits |= Error::Parity.bit();
        }
    }
    bits
}

fn frame_time_us(config: Config) -> u64 {
    let bits = if config.parity == Parity::None { 10 } else { 11 };
    (bits * 1_000_000u64).div_ceil(u64::from(config.baudrate))
}

type WakerSlot = Mutex<Cell<Option<Waker>>>;

fn register_waker(slot: &Cell<Option<Waker>>, waker: &Waker) {
    slot.set(Some(match slot.take() {
        Some(old) if old.will_wake(waker) => old,
        _ => waker.clone(),
    }));
}

/// Parity.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Parity {
    /// No parity bit.
    None,
    /// Even parity.
    Even,
    /// Odd parity.
    Odd,
}

/// UART configuration (8 data bits, 1 stop bit).
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Config {
    /// Baud rate.
    pub baudrate: u32,
    /// Parity.
    pub parity: Parity,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            baudrate: 115_200,
            parity: Parity::None,
        }
    }
}

/// Per-instance driver state shared with the interrupt.
#[doc(hidden)]
pub struct State {
    rx_buf: RingBuffer,
    rx_errors: Mutex<Cell<u8>>,
    rx_waker: WakerSlot,
    tx_waker: WakerSlot,
    refs: Mutex<Cell<u8>>,
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

impl State {
    /// Empty state.
    pub const fn new() -> Self {
        Self {
            rx_buf: RingBuffer::new(),
            rx_errors: Mutex::new(Cell::new(0)),
            rx_waker: Mutex::new(Cell::new(None)),
            tx_waker: Mutex::new(Cell::new(None)),
            refs: Mutex::new(Cell::new(0)),
        }
    }

    fn set_refs(&self, count: u8) {
        critical_section::with(|cs| self.refs.borrow(cs).set(count));
    }

    /// Decrements the active handle count and returns `true` when the last
    /// owned handle has been dropped.
    fn release_ref(&self) -> bool {
        critical_section::with(|cs| {
            let cell = self.refs.borrow(cs);
            let remaining = cell.get().saturating_sub(1);
            cell.set(remaining);
            remaining == 0
        })
    }

    fn clear_pending(&self) {
        let wakers = critical_section::with(|cs| {
            self.rx_errors.borrow(cs).set(0);
            (self.rx_waker.borrow(cs).take(), self.tx_waker.borrow(cs).take())
        });
        drop(wakers);
    }

    fn service_rx(&self, regs: pac::uart::Uart, cs: CriticalSection<'_>) -> (bool, Option<Waker>) {
        // LSR reads acknowledge RX errors. Keep reads here (including TEMT
        // probes from flush), and sample LSR before popping each FIFO byte.
        // The critical section serializes RX servicing by the task and ISR.
        let Some(mut writer) = (unsafe { self.rx_buf.try_writer() }) else {
            return (false, None);
        };
        let mut temt = false;
        let mut errors = 0;
        let mut received = false;
        for _ in 0..FIFO_DEPTH {
            let lsr = regs.lsr().read();
            temt = lsr.temt();
            let line_errors = rx_line_errors(lsr);
            errors |= line_errors;
            if !lsr.dr() {
                break;
            }
            let byte = regs.rbr().read() as u8;
            if line_errors & Error::BAD_BYTE == 0 {
                if writer.push_one(byte) {
                    received = true;
                } else {
                    errors |= Error::BufferOverflow.bit();
                }
            }
        }
        let pending = self.rx_errors.borrow(cs);
        pending.set(pending.get() | errors);
        let waker = if received || errors != 0 {
            self.rx_waker.borrow(cs).take()
        } else {
            None
        };
        (temt, waker)
    }
}

pub(crate) trait SealedInstance {
    fn regs() -> pac::uart::Uart;
    fn state() -> &'static State;
    fn enable_and_reset();
    const TX: Fmux;
    const RX: Fmux;
}

/// UART instance.
#[allow(private_bounds)]
pub trait Instance: SealedInstance + PeripheralType + 'static + Send {
    /// The instance's interrupt.
    type Interrupt: Interrupt;
}

macro_rules! impl_instance {
    ($type:ident, $irq:ident, $field:ident, $tx:ident, $rx:ident) => {
        impl $crate::uart::SealedInstance for $crate::peripherals::$type {
            fn regs() -> $crate::pac::uart::Uart {
                $crate::pac::$type
            }
            fn state() -> &'static $crate::uart::State {
                static STATE: $crate::uart::State = $crate::uart::State::new();
                &STATE
            }
            fn enable_and_reset() {
                $crate::pac::PCR.sw_clk().modify(|w| w.$field(true));
                $crate::pac::PCR.sw_reset0().modify(|w| w.$field(false));
                $crate::pac::PCR.sw_reset0().modify(|w| w.$field(true));
            }
            const TX: $crate::pac::iomux::vals::Fmux = $crate::pac::iomux::vals::Fmux::$tx;
            const RX: $crate::pac::iomux::vals::Fmux = $crate::pac::iomux::vals::Fmux::$rx;
        }
        impl $crate::uart::Instance for $crate::peripherals::$type {
            type Interrupt = $crate::interrupt::typelevel::$irq;
        }
    };
}
pub(crate) use impl_instance;

/// UART interrupt handler; bind it with [`crate::bind_interrupts!`].
pub struct InterruptHandler<T: Instance> {
    _t: PhantomData<T>,
}

impl<T: Instance> crate::interrupt::typelevel::Handler<T::Interrupt> for InterruptHandler<T> {
    unsafe fn on_interrupt() {
        let r = T::regs();
        let s = T::state();
        let waker = critical_section::with(|cs| match r.iir().read().iid() {
            Iid::BUSY_DETECT => {
                let _ = r.usr().read();
                None
            }
            Iid::LINE_STATUS | Iid::RECEIVED_DATA | Iid::CHARACTER_TIMEOUT => s.service_rx(r, cs).1,
            Iid::THR_EMPTY => {
                // At the FIFO-empty threshold the interrupt can remain
                // asserted until disabled or new data is written.
                r.ier().modify(|w| w.set_etbei(false));
                s.tx_waker.borrow(cs).take()
            }
            _ => None,
        });
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// Buffered UART: bytes are received into a ring buffer by the interrupt.
///
/// Reads report pending receive errors before returning buffered bytes. Valid
/// buffered bytes are retained, but errors do not identify a position in the
/// stream. Repeated errors of the same kind may be coalesced.
pub struct BufferedUart<'d> {
    regs: pac::uart::Uart,
    state: &'static State,
    irq: crate::interrupt::Interrupt,
    frame_time_us: u64,
    _p: PhantomData<&'d mut ()>,
}

impl<'d> BufferedUart<'d> {
    /// Sets up the UART on `tx`/`rx` (weak pull-ups) and starts receiving
    /// into `rx_buffer`. Bytes arriving with the buffer full are dropped and
    /// reported as [`Error::BufferOverflow`]. The buffer must be static because
    /// the interrupt can outlive a forgotten UART handle. A stack buffer is
    /// rejected even if the UART handle stays in the function:
    ///
    /// ```compile_fail,E0597
    /// use phy6222_hal::{Peripherals, bind_interrupts, peripherals, uart};
    ///
    /// bind_interrupts!(struct Irqs {
    ///     UART0 => uart::InterruptHandler<peripherals::UART0>;
    /// });
    ///
    /// fn setup(p: Peripherals) {
    ///     let mut buffer = [0u8; 64];
    ///     let _uart = uart::BufferedUart::new(
    ///         p.UART0, Irqs, p.P9, p.P10, &mut buffer, uart::Config::default(),
    ///     );
    /// }
    /// ```
    ///
    /// Panics for an empty RX buffer or a zero or unrepresentable baud rate.
    pub fn new<T: Instance>(
        _uart: Peri<'d, T>,
        _irq: impl Binding<T::Interrupt, InterruptHandler<T>> + 'd,
        tx: Peri<'d, impl Pin>,
        rx: Peri<'d, impl Pin>,
        rx_buffer: &'static mut [u8],
        config: Config,
    ) -> Self {
        assert!(!rx_buffer.is_empty(), "UART RX buffer must be nonempty");
        assert!(config.baudrate != 0, "UART baud rate must be nonzero");
        let pclk = unsafe { rom::clk_get_pclk() };
        let div = ((pclk >> 4) + (config.baudrate >> 1)) / config.baudrate;
        assert!((1..=0xFFFF).contains(&div), "UART baud rate out of range");

        T::Interrupt::disable();
        critical_section::with(|_| T::enable_and_reset());
        let r = T::regs();
        let s = T::state();
        // Reset software state even if a previous reborrowed handle was forgotten.
        s.clear_pending();
        s.set_refs(1);
        // SAFETY: the buffer is static and exclusive, and its sole ISR is disabled.
        unsafe { s.rx_buf.init(rx_buffer.as_mut_ptr(), rx_buffer.len()) };

        for (p, f) in [(tx.into(), T::TX), (rx.into(), T::RX)] {
            let p: Peri<'d, AnyPin> = p;
            p.set_pull(Pull::Up);
            p.set_function(f);
        }

        r.lcr().write_value(Default::default());
        r.mcr().write_value(0);
        r.lcr().write(|w| w.set_dlab(true));
        r.dlh().write_value((div >> 8) & 0xFF);
        r.dll().write_value(div & 0xFF);
        r.lcr().write(|w| {
            w.set_dls(DataBits::BITS8);
            w.set_pen(config.parity != Parity::None);
            w.set_eps(config.parity == Parity::Even);
        });
        r.fcr().write(|w| {
            w.set_fifoe(true);
            w.set_rfifor(true);
            w.set_xfifor(true);
            // Same programmable THRE mode and empty trigger as the vendor SDK.
            w.set_tet(0);
            w.set_rt(RxTrigger::HALF);
        });
        r.ier().write(|w| {
            w.set_erbfi(true);
            w.set_elsi(true);
            w.set_ptime(true);
        });

        T::Interrupt::set_priority(crate::interrupt::Priority::P1);
        T::Interrupt::unpend();
        unsafe { T::Interrupt::enable() };
        Self {
            regs: r,
            state: s,
            irq: T::Interrupt::IRQ,
            frame_time_us: frame_time_us(config),
            _p: PhantomData,
        }
    }

    /// Splits the UART into independent transmit and receive halves.
    ///
    /// Both halves can be moved into separate Embassy tasks. The underlying
    /// UART interrupt and RX ring buffer are torn down once both halves drop.
    pub fn split(self) -> (BufferedUartTx<'d>, BufferedUartRx<'d>) {
        let this = core::mem::ManuallyDrop::new(self);
        this.state.set_refs(2);
        let tx = BufferedUartTx {
            regs: this.regs,
            state: this.state,
            irq: this.irq,
            frame_time_us: this.frame_time_us,
            owned: true,
            _p: PhantomData,
        };
        let rx = BufferedUartRx {
            regs: this.regs,
            state: this.state,
            irq: this.irq,
            owned: true,
            _p: PhantomData,
        };
        (tx, rx)
    }

    /// Borrows independent transmit and receive halves without consuming the
    /// [`BufferedUart`].
    pub fn split_ref(&mut self) -> (BufferedUartTx<'_>, BufferedUartRx<'_>) {
        let tx = BufferedUartTx {
            regs: self.regs,
            state: self.state,
            irq: self.irq,
            frame_time_us: self.frame_time_us,
            owned: false,
            _p: PhantomData,
        };
        let rx = BufferedUartRx {
            regs: self.regs,
            state: self.state,
            irq: self.irq,
            owned: false,
            _p: PhantomData,
        };
        (tx, rx)
    }

    /// Writes all of `buf`, waiting for FIFO space.
    pub fn blocking_write(&mut self, buf: &[u8]) {
        blocking_write_inner(self.regs, buf);
    }

    /// Waits until everything written has left the transmitter.
    pub fn blocking_flush(&mut self) {
        while !tx_idle_inner(self.regs, self.state) {}
    }

    fn read_buffered(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        read_buffered_inner(self.state, buf)
    }
}

fn blocking_write_inner(regs: pac::uart::Uart, buf: &[u8]) {
    for &b in buf {
        while !regs.usr().read().tfnf() {}
        regs.thr().write_value(u32::from(b));
    }
}

fn tx_idle_inner(regs: pac::uart::Uart, state: &State) -> bool {
    if !regs.usr().read().tfe() {
        return false;
    }
    let (temt, waker) = critical_section::with(|cs| state.service_rx(regs, cs));
    if let Some(waker) = waker {
        waker.wake();
    }
    temt
}

async fn wait_tx_inner(regs: pac::uart::Uart, state: &State, ready: impl Fn(pac::uart::regs::Usr) -> bool) {
    let _cleanup = OnDrop::new(|| {
        let waker = critical_section::with(|cs| {
            let waker = state.tx_waker.borrow(cs).take();
            if waker.is_some() {
                regs.ier().modify(|w| w.set_etbei(false));
            }
            waker
        });
        drop(waker);
    });
    poll_fn(|cx| {
        critical_section::with(|cs| {
            if ready(regs.usr().read()) {
                Poll::Ready(())
            } else {
                register_waker(state.tx_waker.borrow(cs), cx.waker());
                // The FIFO-empty condition triggers even if the FIFO
                // drains between the readiness check and enabling ETBEI.
                regs.ier().modify(|w| w.set_etbei(true));
                Poll::Pending
            }
        })
    })
    .await;
}

async fn async_write_inner(regs: pac::uart::Uart, state: &State, buf: &[u8]) -> Result<usize, Error> {
    if buf.is_empty() {
        return Ok(0);
    }
    wait_tx_inner(regs, state, |usr| usr.tfnf()).await;
    let mut n = 0;
    for &b in buf.iter().take(FIFO_DEPTH) {
        if !regs.usr().read().tfnf() {
            break;
        }
        regs.thr().write_value(u32::from(b));
        n += 1;
    }
    Ok(n)
}

async fn async_flush_inner(regs: pac::uart::Uart, state: &State, frame_time_us: u64) -> Result<(), Error> {
    wait_tx_inner(regs, state, |usr| usr.tfe()).await;
    // FIFO empty is signaled by the UART interrupt, but the shift register
    // can still be busy sending the last frame. Only TEMT confirms wire idle.
    while !tx_idle_inner(regs, state) {
        embassy_time::Timer::after_micros(frame_time_us).await;
    }
    Ok(())
}

fn read_ready_inner(state: &State) -> bool {
    critical_section::with(|cs| state.rx_errors.borrow(cs).get() != 0 || !state.rx_buf.is_empty())
}

fn read_buffered_inner(state: &State, buf: &mut [u8]) -> Result<usize, Error> {
    if let Some(error) = critical_section::with(|cs| Error::take_pending(state.rx_errors.borrow(cs))) {
        return Err(error);
    }
    let mut r = unsafe { state.rx_buf.reader() };
    Ok(r.pop(|data| {
        let n = data.len().min(buf.len());
        buf[..n].copy_from_slice(&data[..n]);
        n
    }))
}

fn blocking_read_inner(state: &State, buf: &mut [u8]) -> Result<usize, Error> {
    if buf.is_empty() {
        return Ok(0);
    }
    loop {
        let n = read_buffered_inner(state, buf)?;
        if n > 0 {
            return Ok(n);
        }
    }
}

async fn async_read_inner(state: &State, buf: &mut [u8]) -> Result<usize, Error> {
    if buf.is_empty() {
        return Ok(0);
    }
    let slot = &state.rx_waker;
    let _cleanup = OnDrop::new(|| drop(critical_section::with(|cs| slot.borrow(cs).take())));
    poll_fn(|cx| {
        critical_section::with(|cs| register_waker(slot.borrow(cs), cx.waker()));
        match read_buffered_inner(state, buf) {
            Ok(0) => Poll::Pending,
            result => Poll::Ready(result),
        }
    })
    .await
}

fn teardown_instance(regs: pac::uart::Uart, state: &State, irq: crate::interrupt::Interrupt) {
    use crate::interrupt::InterruptExt;
    irq.disable();
    regs.ier().write_value(Default::default());
    irq.unpend();
    state.clear_pending();
    // SAFETY: interrupts are off for this instance and all owned halves are dropped.
    unsafe { state.rx_buf.deinit() };
}

impl Drop for BufferedUart<'_> {
    fn drop(&mut self) {
        if self.state.release_ref() {
            teardown_instance(self.regs, self.state, self.irq);
        }
    }
}

/// Transmit half of a split [`BufferedUart`].
pub struct BufferedUartTx<'d> {
    regs: pac::uart::Uart,
    state: &'static State,
    irq: crate::interrupt::Interrupt,
    frame_time_us: u64,
    owned: bool,
    _p: PhantomData<&'d mut ()>,
}

impl BufferedUartTx<'_> {
    /// Writes all of `buf`, waiting for FIFO space.
    pub fn blocking_write(&mut self, buf: &[u8]) {
        blocking_write_inner(self.regs, buf);
    }

    /// Waits until everything written has left the transmitter.
    pub fn blocking_flush(&mut self) {
        while !tx_idle_inner(self.regs, self.state) {}
    }
}

impl Drop for BufferedUartTx<'_> {
    fn drop(&mut self) {
        if !self.owned {
            return;
        }
        let waker = critical_section::with(|cs| {
            self.regs.ier().modify(|w| w.set_etbei(false));
            self.state.tx_waker.borrow(cs).take()
        });
        drop(waker);
        if self.state.release_ref() {
            teardown_instance(self.regs, self.state, self.irq);
        }
    }
}

impl embedded_io::ErrorType for BufferedUartTx<'_> {
    type Error = Error;
}

impl embedded_io::Write for BufferedUartTx<'_> {
    fn write(&mut self, buf: &[u8]) -> Result<usize, Error> {
        self.blocking_write(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> Result<(), Error> {
        self.blocking_flush();
        Ok(())
    }
}

impl embedded_io_async::Write for BufferedUartTx<'_> {
    async fn write(&mut self, buf: &[u8]) -> Result<usize, Error> {
        async_write_inner(self.regs, self.state, buf).await
    }

    async fn flush(&mut self) -> Result<(), Error> {
        async_flush_inner(self.regs, self.state, self.frame_time_us).await
    }
}

/// Receive half of a split [`BufferedUart`].
pub struct BufferedUartRx<'d> {
    regs: pac::uart::Uart,
    state: &'static State,
    irq: crate::interrupt::Interrupt,
    owned: bool,
    _p: PhantomData<&'d mut ()>,
}

impl Drop for BufferedUartRx<'_> {
    fn drop(&mut self) {
        if !self.owned {
            return;
        }
        let waker = critical_section::with(|cs| {
            self.regs.ier().modify(|w| {
                w.set_erbfi(false);
                w.set_elsi(false);
            });
            self.state.rx_waker.borrow(cs).take()
        });
        drop(waker);
        if self.state.release_ref() {
            teardown_instance(self.regs, self.state, self.irq);
        }
    }
}

impl embedded_io::ErrorType for BufferedUartRx<'_> {
    type Error = Error;
}

impl embedded_io::ReadReady for BufferedUartRx<'_> {
    fn read_ready(&mut self) -> Result<bool, Error> {
        Ok(read_ready_inner(self.state))
    }
}

impl embedded_io::Read for BufferedUartRx<'_> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        blocking_read_inner(self.state, buf)
    }
}

impl embedded_io_async::Read for BufferedUartRx<'_> {
    async fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        async_read_inner(self.state, buf).await
    }
}

impl embedded_io::ErrorType for BufferedUart<'_> {
    type Error = Error;
}

impl embedded_io::Write for BufferedUart<'_> {
    fn write(&mut self, buf: &[u8]) -> Result<usize, Error> {
        self.blocking_write(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> Result<(), Error> {
        self.blocking_flush();
        Ok(())
    }
}

impl embedded_io::ReadReady for BufferedUart<'_> {
    fn read_ready(&mut self) -> Result<bool, Error> {
        Ok(read_ready_inner(self.state))
    }
}

impl embedded_io::Read for BufferedUart<'_> {
    /// Blocks until at least one byte or a receive error is available.
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            let n = self.read_buffered(buf)?;
            if n > 0 {
                return Ok(n);
            }
        }
    }
}

impl embedded_io_async::Read for BufferedUart<'_> {
    async fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        async_read_inner(self.state, buf).await
    }
}

impl embedded_io_async::Write for BufferedUart<'_> {
    /// Waits for FIFO space, then writes a prefix without waiting for more space.
    /// Cancelling a pending `write` does not enqueue any bytes.
    async fn write(&mut self, buf: &[u8]) -> Result<usize, Error> {
        async_write_inner(self.regs, self.state, buf).await
    }

    /// Waits until everything written has left the transmitter. Cancelling
    /// `flush` does not interrupt transmission of already queued bytes.
    async fn flush(&mut self) -> Result<(), Error> {
        async_flush_inner(self.regs, self.state, self.frame_time_us).await
    }
}

fn configure_uart_regs(r: pac::uart::Uart, config: Config) {
    assert!(config.baudrate != 0, "UART baud rate must be nonzero");
    let pclk = unsafe { rom::clk_get_pclk() };
    let div = ((pclk >> 4) + (config.baudrate >> 1)) / config.baudrate;
    assert!((1..=0xFFFF).contains(&div), "UART baud rate out of range");

    r.lcr().write_value(Default::default());
    r.mcr().write_value(0);
    r.lcr().write(|w| w.set_dlab(true));
    r.dlh().write_value((div >> 8) & 0xFF);
    r.dll().write_value(div & 0xFF);
    r.lcr().write(|w| {
        w.set_dls(DataBits::BITS8);
        w.set_pen(config.parity != Parity::None);
        w.set_eps(config.parity == Parity::Even);
    });
    r.fcr().write(|w| {
        w.set_fifoe(true);
        w.set_rfifor(true);
        w.set_xfifor(true);
        w.set_tet(0);
        w.set_rt(RxTrigger::HALF);
    });
}

/// Lightweight polling UART driver requiring no interrupt binding or static RX
/// ring buffer.
///
/// Implements [`embedded_io::Read`], [`embedded_io::ReadReady`],
/// [`embedded_io::Write`], and [`core::fmt::Write`]. Ideal for minimal-SRAM
/// firmware, early bring-up logging, or TX-only debug consoles.
pub struct Uart<'d> {
    regs: pac::uart::Uart,
    tx_pin: Peri<'d, AnyPin>,
    rx_pin: Option<Peri<'d, AnyPin>>,
    pending_err: Cell<u8>,
}

impl<'d> Uart<'d> {
    /// Initializes a blocking full-duplex UART on `tx` and `rx` (weak pull-ups).
    pub fn new<T: Instance>(
        _uart: Peri<'d, T>,
        tx: Peri<'d, impl Pin>,
        rx: Peri<'d, impl Pin>,
        config: Config,
    ) -> Self {
        Self::init_inner::<T>(tx.into(), Some(rx.into()), config)
    }

    /// Initializes a blocking TX-only UART on `tx` (no RX pin consumed).
    pub fn new_tx_only<T: Instance>(_uart: Peri<'d, T>, tx: Peri<'d, impl Pin>, config: Config) -> Self {
        Self::init_inner::<T>(tx.into(), None, config)
    }

    fn init_inner<T: Instance>(tx: Peri<'d, AnyPin>, rx: Option<Peri<'d, AnyPin>>, config: Config) -> Self {
        T::Interrupt::disable();
        critical_section::with(|_| T::enable_and_reset());
        let r = T::regs();
        r.ier().write_value(Default::default());

        tx.set_pull(Pull::Up);
        tx.set_function(T::TX);
        if let Some(ref rx_pin) = rx {
            rx_pin.set_pull(Pull::Up);
            rx_pin.set_function(T::RX);
        }

        configure_uart_regs(r, config);
        Self {
            regs: r,
            tx_pin: tx,
            rx_pin: rx,
            pending_err: Cell::new(0),
        }
    }

    /// Non-blocking single-byte read from the hardware RX FIFO.
    ///
    /// Returns `Ok(None)` when the FIFO is empty.
    pub fn try_read(&self) -> Result<Option<u8>, Error> {
        if let Some(err) = Error::take_pending(&self.pending_err) {
            return Err(err);
        }
        let lsr = self.sample_status();
        if let Some(err) = Error::take_pending(&self.pending_err) {
            return Err(err);
        }
        if lsr.dr() {
            Ok(Some(self.regs.rbr().read() as u8))
        } else {
            Ok(None)
        }
    }

    // All LSR reads acknowledge errors, even when only checking TX idle.
    fn sample_status(&self) -> Lsr {
        let lsr = self.regs.lsr().read();
        let errors = rx_line_errors(lsr);
        self.pending_err.set(self.pending_err.get() | errors);
        if lsr.dr() && errors & Error::BAD_BYTE != 0 {
            let _ = self.regs.rbr().read();
        }
        lsr
    }

    /// Writes all bytes in `buf` by polling the TX FIFO.
    pub fn blocking_write(&mut self, buf: &[u8]) {
        for &b in buf {
            while !self.regs.usr().read().tfnf() {}
            self.regs.thr().write_value(u32::from(b));
        }
    }

    /// Waits until the TX FIFO and shift register are both empty.
    pub fn blocking_flush(&mut self) {
        while !self.sample_status().temt() {}
    }
}

impl Drop for Uart<'_> {
    fn drop(&mut self) {
        self.regs.ier().write_value(Default::default());
        self.tx_pin.set_as_gpio();
        if let Some(ref rx_pin) = self.rx_pin {
            rx_pin.set_as_gpio();
        }
    }
}

impl embedded_io::ErrorType for Uart<'_> {
    type Error = Error;
}

impl embedded_io::ReadReady for Uart<'_> {
    fn read_ready(&mut self) -> Result<bool, Error> {
        if self.pending_err.get() != 0 {
            return Ok(true);
        }
        Ok(self.sample_status().dr() || self.pending_err.get() != 0)
    }
}

impl embedded_io::Read for Uart<'_> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        read_polling(buf, &self.pending_err, || self.try_read())
    }
}

fn read_polling(
    buf: &mut [u8],
    pending: &Cell<u8>,
    mut next: impl FnMut() -> Result<Option<u8>, Error>,
) -> Result<usize, Error> {
    let mut n = 0;
    while n < buf.len() {
        match next() {
            Ok(Some(b)) => {
                buf[n] = b;
                n += 1;
            }
            Err(err) if n == 0 => return Err(err),
            Err(err) => {
                pending.set(pending.get() | err.bit());
                break;
            }
            Ok(None) if n > 0 => break,
            Ok(None) => core::hint::spin_loop(),
        }
    }
    Ok(n)
}

impl embedded_io::Write for Uart<'_> {
    fn write(&mut self, buf: &[u8]) -> Result<usize, Error> {
        self.blocking_write(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> Result<(), Error> {
        self.blocking_flush();
        Ok(())
    }
}

impl core::fmt::Write for Uart<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.blocking_write(s.as_bytes());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_polling_read_defers_error_without_losing_bytes() {
        let mut input = [Ok(Some(7)), Err(Error::Framing)].into_iter();
        let pending = Cell::new(0);
        let mut buf = [0; 2];
        assert_eq!(read_polling(&mut buf, &pending, || input.next().unwrap()), Ok(1));
        assert_eq!(buf, [7, 0]);
        assert_eq!(Error::take_pending(&pending), Some(Error::Framing));
        assert_eq!(Error::take_pending(&pending), None);
    }

    #[test]
    fn line_status_reports_head_errors_and_overrun() {
        let mut status = Lsr::default();
        status.set_rfe(true);
        assert_eq!(rx_line_errors(status), 0); // FIFO-wide summary is not a new error.
        status.set_oe(true);
        assert_eq!(rx_line_errors(status) & Error::BAD_BYTE, 0);
        status.set_fe(true);
        status.set_pe(true);
        let pending = Cell::new(rx_line_errors(status));
        assert_eq!(Error::take_pending(&pending), Some(Error::Overrun));
        assert_eq!(Error::take_pending(&pending), Some(Error::Framing));
        assert_eq!(Error::take_pending(&pending), Some(Error::Parity));
        assert_eq!(Error::take_pending(&pending), None);
        status.set_bi(true);
        assert_eq!(rx_line_errors(status), Error::Break.bit() | Error::Overrun.bit());
    }

    #[test]
    fn frame_delay_rounds_up_and_includes_parity() {
        let mut config = Config::default();
        assert_eq!(frame_time_us(config), 87);
        config.parity = Parity::Even;
        assert_eq!(frame_time_us(config), 96);
        config.parity = Parity::Odd;
        assert_eq!(frame_time_us(config), 96);
        config.baudrate = 1_000_000;
        assert_eq!(frame_time_us(config), 11);
    }

    #[test]
    fn split_refcount_tracks_both_halves() {
        fn assert_send<T: Send>() {}
        assert_send::<BufferedUart<'static>>();
        assert_send::<BufferedUartTx<'static>>();
        assert_send::<BufferedUartRx<'static>>();

        let state = State::new();
        state.set_refs(1);
        assert!(state.release_ref());

        state.set_refs(2);
        assert!(!state.release_ref());
        assert!(state.release_ref());
        assert!(state.release_ref()); // saturates at 0
    }
}
