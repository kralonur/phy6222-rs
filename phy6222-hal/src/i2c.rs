//! Blocking and interrupt-driven I2C master and slave (DesignWare APB I2C, 8-entry FIFOs).
//!
//! The controller sends STOP when it runs out of TX commands. The blocking
//! driver masks interrupts while feeding the FIFOs. The async driver wakes
//! its task on FIFO watermarks, STOP or errors; service it promptly, especially
//! at 400 kHz. A detected premature STOP is reported as a bus error.
//! With the HAL `time-driver` feature disabled, async timeouts require an
//! external `embassy-time` driver.

use crate::gpio::{Pin, Pull, SealedPin};
use crate::interrupt::InterruptExt;
use crate::interrupt::typelevel::{Binding, Handler, Interrupt};
use crate::pac::i2c::regs::{Intr, TxAbrtSource};
use crate::pac::iomux::vals::Fmux;
use crate::{Peri, PeripheralType, interrupt, pac, rom, sys};
use core::cell::RefCell;
use core::future::{Future, poll_fn};
use core::marker::PhantomData;
use core::pin::Pin as FuturePin;
use core::task::{Poll, Waker};
use critical_section::Mutex;
use embassy_time::{Duration, Instant, Timer};
use embedded_hal::i2c::{ErrorKind, NoAcknowledgeSource, Operation, SevenBitAddress};

const FIFO_DEPTH: usize = 8;

/// Bus speed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Frequency {
    /// 100 kHz.
    Standard,
    /// 400 kHz.
    Fast,
}

/// I2C configuration.
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Config {
    /// Bus speed.
    pub frequency: Frequency,
    /// Enable the internal weak pull-ups on SCL and SDA (~150 kΩ; external
    /// pull-ups are still recommended).
    pub pull_up: bool,
    /// Timeout in microseconds without observed transfer progress (including
    /// clock stretching). Async timeouts are rounded to the time driver's ticks.
    pub timeout_us: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            frequency: Frequency::Standard,
            pull_up: true,
            timeout_us: 1000,
        }
    }
}

/// I2C error.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum Error {
    /// The address was not acknowledged.
    AddressNack,
    /// A data byte was not acknowledged.
    DataNack,
    /// Lost arbitration to another master.
    ArbitrationLost,
    /// Another abort reason (raw `IC_TX_ABRT_SOURCE`).
    Abort(u32),
    /// The bus did not complete in time.
    Timeout,
    /// The transaction moves no bytes; the controller cannot do that.
    ZeroLength,
    /// The target address is outside the seven-bit range.
    InvalidAddress,
    /// The controller detected an unexpected STOP or invalid FIFO state.
    Bus,
    /// A FIFO overran.
    Overrun,
}

impl embedded_hal::i2c::Error for Error {
    fn kind(&self) -> ErrorKind {
        match self {
            Error::AddressNack => ErrorKind::NoAcknowledge(NoAcknowledgeSource::Address),
            Error::DataNack => ErrorKind::NoAcknowledge(NoAcknowledgeSource::Data),
            Error::ArbitrationLost => ErrorKind::ArbitrationLoss,
            Error::Bus => ErrorKind::Bus,
            Error::Overrun => ErrorKind::Overrun,
            Error::Abort(_) | Error::Timeout | Error::ZeroLength | Error::InvalidAddress => ErrorKind::Other,
        }
    }
}

pub(crate) trait SealedInstance {
    fn regs() -> pac::i2c::I2c;
    fn irq_state() -> &'static IrqState;
    fn enable_and_reset();
    fn disable_clock();
    const SCL: Fmux;
    const SDA: Fmux;
}

/// I2C instance.
#[allow(private_bounds)]
pub trait Instance: SealedInstance + PeripheralType + 'static + Send {
    /// The instance's interrupt.
    type Interrupt: Interrupt;
}

macro_rules! impl_instance {
    ($type:ident, $field:ident, $scl:ident, $sda:ident) => {
        impl $crate::i2c::SealedInstance for $crate::peripherals::$type {
            fn regs() -> $crate::pac::i2c::I2c {
                $crate::pac::$type
            }
            fn irq_state() -> &'static $crate::i2c::IrqState {
                static STATE: $crate::i2c::IrqState = $crate::i2c::IrqState::new();
                &STATE
            }
            fn enable_and_reset() {
                critical_section::with(|_| {
                    $crate::pac::PCR.sw_clk().modify(|w| w.$field(true));
                    $crate::pac::PCR.sw_reset0().modify(|w| w.$field(false));
                    $crate::pac::PCR.sw_reset0().modify(|w| w.$field(true));
                });
            }
            fn disable_clock() {
                critical_section::with(|_| $crate::pac::PCR.sw_clk().modify(|w| w.$field(false)));
            }
            const SCL: $crate::pac::iomux::vals::Fmux = $crate::pac::iomux::vals::Fmux::$scl;
            const SDA: $crate::pac::iomux::vals::Fmux = $crate::pac::iomux::vals::Fmux::$sda;
        }
        impl $crate::i2c::Instance for $crate::peripherals::$type {
            type Interrupt = $crate::interrupt::typelevel::$type;
        }
    };
}
pub(crate) use impl_instance;

pub(crate) struct IrqState(Mutex<RefCell<Option<Waker>>>);

impl IrqState {
    pub(crate) const fn new() -> Self {
        Self(Mutex::new(RefCell::new(None)))
    }

    fn take(&self) -> Option<Waker> {
        critical_section::with(|cs| self.0.borrow(cs).take())
    }

    fn register(&self, waker: &Waker) {
        let waker = waker.clone();
        let old = critical_section::with(|cs| self.0.borrow(cs).replace(Some(waker)));
        drop(old);
    }
}

/// I2C interrupt handler; bind the instance's IRQ with [`crate::bind_interrupts!`].
pub struct InterruptHandler<T: Instance>(PhantomData<T>);

impl<T: Instance> Handler<T::Interrupt> for InterruptHandler<T> {
    unsafe fn on_interrupt() {
        let r = T::regs();
        if r.intr_stat().read().0 != 0 {
            // One shot: leave STOP/abort latched for the task and mask the
            // level-sensitive FIFO sources until the task rearms them.
            r.intr_mask().write_value(Intr(0));
            if let Some(waker) = T::irq_state().take() {
                waker.wake();
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Irq {
    line: interrupt::Interrupt,
    state: &'static IrqState,
}

/// Mode for a driver constructed without an interrupt binding.
pub struct Blocking;

/// Mode for a driver constructed with an interrupt binding.
pub struct Async;

/// I2C master (seven-bit addresses).
pub struct I2c<'d, M = Blocking> {
    regs: pac::i2c::I2c,
    scl: Peri<'d, crate::gpio::AnyPin>,
    sda: Peri<'d, crate::gpio::AnyPin>,
    reset: fn(),
    disable_clock: fn(),
    timing: Timing,
    timeout_us: u32,
    irq: Option<Irq>,
    _mode: PhantomData<M>,
}

struct Timing {
    speed: pac::i2c::vals::Speed,
    hcnt: u32,
    lcnt: u32,
}

impl Timing {
    fn new(config: Config) -> Self {
        // Derive counts using the vendor's 16 MHz timing as a baseline.
        let pclk = unsafe { rom::clk_get_pclk() };
        let (speed, f) = match config.frequency {
            Frequency::Standard => (pac::i2c::vals::Speed::STANDARD, 100_000),
            Frequency::Fast => (pac::i2c::vals::Speed::FAST, 400_000),
        };
        let half = pclk / f / 2;
        Self {
            speed,
            hcnt: half.saturating_sub(10).max(6),
            lcnt: half.saturating_sub(3).max(8),
        }
    }

    fn apply(&self, r: pac::i2c::I2c) {
        r.enable().write_value(0);
        if self.speed == pac::i2c::vals::Speed::STANDARD {
            r.ss_scl_hcnt().write_value(self.hcnt);
            r.ss_scl_lcnt().write_value(self.lcnt);
        } else {
            r.fs_scl_hcnt().write_value(self.hcnt);
            r.fs_scl_lcnt().write_value(self.lcnt);
        }
        r.con().write(|w| {
            w.set_master_mode(true);
            w.set_speed(self.speed);
            w.set_restart_en(true);
            w.set_slave_disable(true);
        });
        r.intr_mask().write_value(Intr(0));
        r.rx_tl().write_value(0); // interrupt as soon as a read byte is available
        r.tx_tl().write_value((FIFO_DEPTH / 2) as u32); // wake with commands still queued
    }
}

impl<'d> I2c<'d, Blocking> {
    /// Configures `p` as a blocking master on `scl`/`sda`.
    pub fn new<T: Instance>(_p: Peri<'d, T>, scl: Peri<'d, impl Pin>, sda: Peri<'d, impl Pin>, config: Config) -> Self {
        Self::init::<T>(scl.into(), sda.into(), config, None)
    }
}

impl<'d> I2c<'d, Async> {
    /// Configures `p` as an interrupt-driven master on `scl`/`sda`.
    pub fn new_async<T: Instance>(
        _p: Peri<'d, T>,
        _irq: impl Binding<T::Interrupt, InterruptHandler<T>> + 'd,
        scl: Peri<'d, impl Pin>,
        sda: Peri<'d, impl Pin>,
        config: Config,
    ) -> Self {
        let line = T::Interrupt::IRQ;
        line.disable();
        let driver = Self::init::<T>(
            scl.into(),
            sda.into(),
            config,
            Some(Irq {
                line,
                state: T::irq_state(),
            }),
        );
        line.set_priority(interrupt::Priority::P2);
        line.unpend();
        unsafe { line.enable() };
        driver
    }

    /// Reads `buf.len()` bytes from `addr`.
    pub async fn read(&mut self, addr: u8, buf: &mut [u8]) -> Result<(), Error> {
        self.transaction(addr, &mut [Operation::Read(buf)]).await
    }

    /// Writes `bytes` to `addr`.
    pub async fn write(&mut self, addr: u8, bytes: &[u8]) -> Result<(), Error> {
        self.transaction(addr, &mut [Operation::Write(bytes)]).await
    }

    /// Writes `bytes`, then reads into `buf` after a repeated START.
    pub async fn write_read(&mut self, addr: u8, bytes: &[u8], buf: &mut [u8]) -> Result<(), Error> {
        self.transaction(addr, &mut [Operation::Write(bytes), Operation::Read(buf)])
            .await
    }

    /// Runs `ops` as one transaction. Empty operations are ignored, but a
    /// transaction consisting only of empty operations is rejected.
    ///
    /// Dropping the pending future disables and resets the controller. Bytes
    /// already sent are not rolled back; this does not recover a stuck slave.
    pub async fn transaction(&mut self, addr: u8, ops: &mut [Operation<'_>]) -> Result<(), Error> {
        let mut transfer = Transfer::new(addr, ops)?;
        let guard = self.start(addr);
        let irq = self.irq.unwrap(); // installed by new_async
        let timeout = Duration::from_micros(u64::from(self.timeout_us));
        let mut deadline = Instant::now() + timeout;
        let mut timer = Timer::at(deadline);
        let r = self.regs;
        let result = poll_fn(|cx| {
            r.intr_mask().write_value(Intr(0));
            match transfer.step(r, ops) {
                Ok(Step::Done) => Poll::Ready(Ok(())),
                Err(e) => Poll::Ready(Err(e)),
                Ok(Step::Wait { mask, progress }) => {
                    let now = Instant::now();
                    if progress {
                        deadline = now + timeout;
                        timer = Timer::at(deadline);
                    } else if now >= deadline {
                        return Poll::Ready(Err(Error::Timeout));
                    }
                    // Register before unmasking: FIFO conditions are level
                    // sensitive, while STOP and errors remain latched.
                    irq.state.register(cx.waker());
                    r.intr_mask().write_value(mask);
                    if FuturePin::new(&mut timer).poll(cx).is_ready() {
                        Poll::Ready(Err(Error::Timeout))
                    } else {
                        Poll::Pending
                    }
                }
            }
        })
        .await;
        guard.finish(result)
    }
}

impl<'d, M> I2c<'d, M> {
    fn init<T: Instance>(
        scl: Peri<'d, crate::gpio::AnyPin>,
        sda: Peri<'d, crate::gpio::AnyPin>,
        config: Config,
        irq: Option<Irq>,
    ) -> Self {
        T::enable_and_reset();
        let r = T::regs();
        let timing = Timing::new(config);
        timing.apply(r);
        let pull = if config.pull_up { Pull::Up } else { Pull::None };
        for (pin, f) in [(&scl, T::SCL), (&sda, T::SDA)] {
            pin.set_pull(pull);
            pin.set_function(f);
        }
        Self {
            regs: r,
            scl,
            sda,
            reset: T::enable_and_reset,
            disable_clock: T::disable_clock,
            timing,
            timeout_us: config.timeout_us,
            irq,
            _mode: PhantomData,
        }
    }

    /// Reads `buf.len()` bytes from `addr`.
    pub fn blocking_read(&mut self, addr: u8, buf: &mut [u8]) -> Result<(), Error> {
        self.blocking_transaction(addr, &mut [Operation::Read(buf)])
    }

    /// Writes `bytes` to `addr`.
    pub fn blocking_write(&mut self, addr: u8, bytes: &[u8]) -> Result<(), Error> {
        self.blocking_transaction(addr, &mut [Operation::Write(bytes)])
    }

    /// Writes `bytes`, then reads into `buf` after a repeated START.
    pub fn blocking_write_read(&mut self, addr: u8, bytes: &[u8], buf: &mut [u8]) -> Result<(), Error> {
        self.blocking_transaction(addr, &mut [Operation::Write(bytes), Operation::Read(buf)])
    }

    /// Runs `ops` as one transaction (START, repeated STARTs on direction
    /// change, STOP). Empty operations are ignored unless all are empty.
    pub fn blocking_transaction(&mut self, addr: u8, ops: &mut [Operation<'_>]) -> Result<(), Error> {
        let mut transfer = Transfer::new(addr, ops)?;
        let guard = self.start(addr);
        critical_section::with(|_| {
            let mut last = sys::fine_time();
            let mut remaining = self.timeout_us;
            let result = loop {
                match transfer.step(self.regs, ops) {
                    Ok(Step::Done) => break Ok(()),
                    Err(e) => break Err(e),
                    Ok(Step::Wait { progress, .. }) => {
                        let now = sys::fine_time();
                        if progress {
                            remaining = self.timeout_us;
                        } else {
                            remaining = remaining.saturating_sub(sys::fine_delta(now, last));
                            if remaining == 0 {
                                break Err(Error::Timeout);
                            }
                        }
                        last = now;
                    }
                }
            };
            guard.finish(result)
        })
    }

    fn start(&self, addr: u8) -> TransferGuard<'_, 'd, M> {
        let r = self.regs;
        // Normally already disabled. Also recovers a forgotten future, for
        // which Rust did not run TransferGuard's destructor.
        self.quiesce(r.enable().read() & 1 != 0);
        r.tar().write_value(u32::from(addr));
        r.enable().write_value(1);
        TransferGuard {
            driver: self,
            done: false,
        }
    }

    fn quiesce(&self, reset: bool) {
        let r = self.regs;
        r.intr_mask().write_value(Intr(0));
        r.enable().write_value(0);
        // Disable can be deferred by an active transfer (e.g. stalled SCL).
        // Use the vendor's peripheral reset, not undocumented ABORT bits or
        // an unbounded wait from a cancellation destructor.
        if reset || r.enable_status().read() & 1 != 0 {
            (self.reset)();
            self.timing.apply(r);
        }
        let _ = r.clr_intr().read();
        if let Some(irq) = self.irq {
            irq.line.unpend();
            drop(irq.state.take());
        }
    }
}

struct TransferGuard<'a, 'd, M> {
    driver: &'a I2c<'d, M>,
    done: bool,
}

impl<M> TransferGuard<'_, '_, M> {
    fn finish(mut self, result: Result<(), Error>) -> Result<(), Error> {
        self.done = result.is_ok();
        result
    }
}

impl<M> Drop for TransferGuard<'_, '_, M> {
    fn drop(&mut self) {
        self.driver.quiesce(!self.done);
    }
}

impl<M> Drop for I2c<'_, M> {
    fn drop(&mut self) {
        if let Some(irq) = self.irq {
            irq.line.disable();
        }
        self.quiesce(false);
        (self.disable_clock)();
        for pin in [&self.scl, &self.sda] {
            pin.set_as_gpio();
            pin.set_pull(Pull::None);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    Write(u8),
    Read,
}

#[derive(Default)]
struct Cursor {
    op: usize,
    byte: usize,
}

impl Cursor {
    fn skip(&mut self, ops: &[Operation<'_>], reads_only: bool) {
        while let Some(op) = ops.get(self.op) {
            let len = match op {
                Operation::Write(_) if reads_only => 0,
                Operation::Write(buf) => buf.len(),
                Operation::Read(buf) => buf.len(),
            };
            if self.byte < len {
                break;
            }
            self.op += 1;
            self.byte = 0;
        }
    }
}

// One cursor streams all operations into the TX FIFO without a gap at
// operation boundaries. The controller's RESTART_EN makes a direction change
// in that stream issue a repeated START. A separate cursor lands RX bytes in
// their buffers, since reads already sent can span multiple operations.
struct Transfer {
    tx: Cursor,
    rx: Cursor,
    reads_pending: usize,
    tx_level: u32,
}

enum Step {
    Done,
    Wait { mask: Intr, progress: bool },
}

impl Transfer {
    fn new(addr: u8, ops: &[Operation<'_>]) -> Result<Self, Error> {
        if addr > 0x7f {
            return Err(Error::InvalidAddress);
        }
        let mut tx = Cursor::default();
        tx.skip(ops, false);
        if tx.op == ops.len() {
            return Err(Error::ZeroLength);
        }
        let mut rx = Cursor::default();
        rx.skip(ops, true);
        Ok(Self {
            tx,
            rx,
            reads_pending: 0,
            tx_level: 0,
        })
    }

    fn next(&self, ops: &[Operation<'_>]) -> Option<Command> {
        match ops.get(self.tx.op)? {
            Operation::Write(buf) => Some(Command::Write(buf[self.tx.byte])),
            Operation::Read(_) if self.reads_pending < FIFO_DEPTH => Some(Command::Read),
            Operation::Read(_) => None,
        }
    }

    fn queued(&mut self, ops: &[Operation<'_>], cmd: Command) {
        self.reads_pending += usize::from(cmd == Command::Read);
        self.tx.byte += 1;
        self.tx.skip(ops, false);
        self.tx_level += 1;
    }

    fn receive(&mut self, ops: &mut [Operation<'_>], data: u8) -> Result<(), Error> {
        if self.reads_pending == 0 {
            return Err(Error::Bus);
        }
        let Some(Operation::Read(buf)) = ops.get_mut(self.rx.op) else {
            return Err(Error::Bus);
        };
        buf[self.rx.byte] = data;
        self.rx.byte += 1;
        self.rx.skip(ops, true);
        self.reads_pending -= 1;
        Ok(())
    }

    fn drain(&mut self, r: pac::i2c::I2c, ops: &mut [Operation<'_>]) -> Result<bool, Error> {
        let mut progress = false;
        for _ in 0..FIFO_DEPTH {
            if !r.status().read().rfne() {
                break;
            }
            self.receive(ops, r.data_cmd().read().dat())?;
            progress = true;
        }
        Ok(progress)
    }

    fn interrupt_mask(&self, ops: &[Operation<'_>]) -> Intr {
        let mut mask = Intr(0);
        mask.set_tx_abrt(true);
        mask.set_stop_det(true);
        mask.set_rx_under(true);
        mask.set_rx_over(true);
        mask.set_tx_over(true);
        // Do not enable TX_EMPTY if no more commands can be sent: a level
        // interrupt would then fire repeatedly without making progress.
        mask.set_tx_empty(self.next(ops).is_some());
        mask.set_rx_full(self.reads_pending != 0);
        mask
    }

    fn step(&mut self, r: pac::i2c::I2c, ops: &mut [Operation<'_>]) -> Result<Step, Error> {
        let tx_level = r.txflr().read();
        let mut progress = tx_level < self.tx_level;
        self.tx_level = tx_level;
        check_status(r)?;
        progress |= self.drain(r, ops)?;

        for _ in 0..FIFO_DEPTH {
            let Some(cmd) = self.next(ops) else { break };
            // Don't let a preempting interrupt empty the FIFO between the
            // STOP check and the write. This section covers only MMIO.
            let queued = critical_section::with(|_| {
                if !r.status().read().tfnf() || check_status(r)?.stop_det() {
                    return Ok(false);
                }
                r.data_cmd().write(|w| match cmd {
                    Command::Write(byte) => w.set_dat(byte),
                    Command::Read => w.set_cmd(true),
                });
                Ok(true)
            })?;
            if !queued {
                break;
            }
            self.queued(ops, cmd);
            progress = true;
        }

        if check_status(r)?.stop_det() {
            // The final read may have arrived since the earlier drain.
            self.drain(r, ops)?;
            check_status(r)?;
            self.finish_at_stop(ops, r.status().read().tfe())?;
            Ok(Step::Done)
        } else {
            Ok(Step::Wait {
                mask: self.interrupt_mask(ops),
                progress,
            })
        }
    }

    fn finish_at_stop(&self, ops: &[Operation<'_>], tx_empty: bool) -> Result<(), Error> {
        if self.tx.op == ops.len() && self.reads_pending == 0 && tx_empty {
            Ok(())
        } else {
            Err(Error::Bus)
        }
    }
}

fn decode_abort(src: TxAbrtSource) -> Error {
    if src.arb_lost() {
        Error::ArbitrationLost
    } else if src.addr7_noack() {
        Error::AddressNack
    } else if src.txdata_noack() {
        Error::DataNack
    } else {
        Error::Abort(src.0)
    }
}

fn check_status(r: pac::i2c::I2c) -> Result<Intr, Error> {
    let raw = r.raw_intr_stat().read();
    if raw.tx_abrt() {
        // Reading CLR_INTR would erase TX_ABRT_SOURCE; capture it first.
        Err(decode_abort(r.tx_abrt_source().read()))
    } else if raw.rx_over() || raw.tx_over() {
        Err(Error::Overrun)
    } else if raw.rx_under() {
        Err(Error::Bus)
    } else {
        Ok(raw)
    }
}

impl<M> embedded_hal::i2c::ErrorType for I2c<'_, M> {
    type Error = Error;
}

/// I2C slave configuration (7-bit addressing).
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct SlaveConfig {
    /// 7-bit I2C slave address (`0x08..=0x77`).
    pub address: SevenBitAddress,
    /// Enable internal weak pull-ups on SCL and SDA (external pull-ups are
    /// still recommended).
    pub pull_up: bool,
}

impl Default for SlaveConfig {
    fn default() -> Self {
        Self {
            address: 0x42,
            pull_up: true,
        }
    }
}

/// Returns `true` for standard non-reserved 7-bit I2C slave addresses (`0x08..=0x77`).
pub const fn is_valid_slave_address(addr: u8) -> bool {
    addr >= 0x08 && addr <= 0x77
}

fn slave_con_reg() -> pac::i2c::regs::Con {
    let mut con = pac::i2c::regs::Con::default();
    con.set_master_mode(false);
    con.set_slave_disable(false);
    con.set_speed(pac::i2c::vals::Speed::FAST);
    con
}

/// Command received by [`I2cSlave`] from a bus master.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum SlaveCommand {
    /// Master wrote `usize` bytes into the caller's buffer (followed by STOP or repeated START).
    Write(usize),
    /// Master issued a read request; call `respond_to_read*` to stream response bytes.
    Read,
    /// Master wrote `usize` bytes into the caller's buffer and then issued a
    /// repeated START read; call `respond_to_read*` to answer it.
    WriteRead(usize),
}

/// 7-bit I2C slave (DesignWare APB I2C), blocking or interrupt-driven.
pub struct I2cSlave<'d, M = Blocking> {
    regs: pac::i2c::I2c,
    scl: Peri<'d, crate::gpio::AnyPin>,
    sda: Peri<'d, crate::gpio::AnyPin>,
    disable_clock: fn(),
    irq: Option<Irq>,
    _mode: PhantomData<M>,
}

impl<'d> I2cSlave<'d, Blocking> {
    /// Initializes a blocking I2C slave at `config.address` (`0x08..=0x77`).
    pub fn new<T: Instance>(
        p: Peri<'d, T>,
        scl: Peri<'d, impl Pin>,
        sda: Peri<'d, impl Pin>,
        config: SlaveConfig,
    ) -> Result<Self, Error> {
        Self::new_inner(p, scl.into(), sda.into(), config, None)
    }
}

impl<'d> I2cSlave<'d, Async> {
    /// Initializes an interrupt-driven async I2C slave at `config.address` (`0x08..=0x77`).
    pub fn new_async<T: Instance>(
        p: Peri<'d, T>,
        _irq: impl Binding<T::Interrupt, InterruptHandler<T>> + 'd,
        scl: Peri<'d, impl Pin>,
        sda: Peri<'d, impl Pin>,
        config: SlaveConfig,
    ) -> Result<Self, Error> {
        Self::new_inner(
            p,
            scl.into(),
            sda.into(),
            config,
            Some(Irq {
                line: T::Interrupt::IRQ,
                state: T::irq_state(),
            }),
        )
    }

    async fn wait_slave_irq(&self, mask: Intr) {
        let r = self.regs;
        let irq = self.irq.unwrap();
        let _cleanup = embassy_hal_internal::drop::OnDrop::new(|| {
            r.intr_mask().write_value(Intr(0));
            irq.line.unpend();
            drop(irq.state.take());
        });
        let mut armed = false;
        poll_fn(|cx| {
            // Register first: the ISR may consume the waker on any repoll.
            irq.state.register(cx.waker());
            if !armed {
                armed = true;
                r.intr_mask().write_value(mask);
            }
            if r.intr_mask().read().0 == 0 {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
        .await;
    }

    /// Asynchronously waits for a bus master to address this slave.
    ///
    /// Incoming write bytes are stored in `rx_buf`; extra bytes beyond
    /// `rx_buf.len()` are drained and discarded so the bus never stalls.
    pub async fn listen_async(&mut self, rx_buf: &mut [u8]) -> Result<SlaveCommand, Error> {
        let mut received = 0;
        let mut mask = Intr(0);
        mask.set_rx_full(true);
        mask.set_rd_req(true);
        mask.set_stop_det(true);
        mask.set_rx_over(true);
        loop {
            if let Some(command) = self.poll_command(rx_buf, &mut received)? {
                return Ok(command);
            }
            self.wait_slave_irq(mask).await;
        }
    }

    /// Streams `data` to the bus master in response to [`SlaveCommand::Read`]
    /// or [`SlaveCommand::WriteRead`]. Returns the number of bytes queued before
    /// the master terminated the read (`RX_DONE` / `STOP_DET`).
    pub async fn respond_to_read_async(&mut self, data: &[u8]) -> Result<usize, Error> {
        let r = self.regs;
        let mut sent = 0usize;
        let mut mask = Intr(0);
        mask.set_rd_req(true);
        mask.set_rx_done(true);
        mask.set_stop_det(true);
        mask.set_tx_abrt(true);

        loop {
            let raw = r.raw_intr_stat().read();
            if raw.tx_abrt() {
                let _ = r.clr_tx_abrt().read();
            }
            if raw.rd_req() {
                let byte = data.get(sent).copied().unwrap_or(0xFF);
                let _ = r.clr_rd_req().read();
                r.data_cmd().write(|w| w.set_dat(byte));
                if sent < data.len() {
                    sent += 1;
                }
            }
            if raw.rx_done() || raw.stop_det() {
                let _ = r.clr_rx_done().read();
                let _ = r.clr_stop_det().read();
                return Ok(sent);
            }
            self.wait_slave_irq(mask).await;
        }
    }
}

impl<'d, M> I2cSlave<'d, M> {
    fn new_inner<T: Instance>(
        _p: Peri<'d, T>,
        scl: Peri<'d, crate::gpio::AnyPin>,
        sda: Peri<'d, crate::gpio::AnyPin>,
        config: SlaveConfig,
        irq: Option<Irq>,
    ) -> Result<Self, Error> {
        if !is_valid_slave_address(config.address) {
            return Err(Error::InvalidAddress);
        }
        if let Some(irq) = irq {
            irq.line.disable();
        }
        T::enable_and_reset();

        let pull = if config.pull_up { Pull::Up } else { Pull::None };
        scl.set_pull(pull);
        sda.set_pull(pull);
        scl.set_function(T::SCL);
        sda.set_function(T::SDA);

        let r = T::regs();
        r.enable().write_value(0);
        r.intr_mask().write_value(Intr(0));
        r.con().write_value(slave_con_reg());
        r.sar().write_value(u32::from(config.address));
        r.rx_tl().write_value(0);
        r.tx_tl().write_value(0);
        let _ = r.clr_intr().read();
        r.enable().write_value(1);

        if let Some(irq) = irq {
            irq.line.set_priority(interrupt::Priority::P2);
            irq.line.unpend();
            unsafe { irq.line.enable() };
        }
        Ok(Self {
            regs: r,
            scl,
            sda,
            disable_clock: T::disable_clock,
            irq,
            _mode: PhantomData,
        })
    }

    fn poll_command(&self, rx_buf: &mut [u8], received: &mut usize) -> Result<Option<SlaveCommand>, Error> {
        let r = self.regs;
        // Snapshot the boundary before draining, so a final byte arriving
        // alongside STOP cannot be left for the next transaction.
        let raw = r.raw_intr_stat().read();
        while r.status().read().rfne() {
            let b = r.data_cmd().read().dat();
            if let Some(slot) = rx_buf.get_mut(*received) {
                *slot = b;
            }
            *received += 1;
        }
        if raw.rx_over() {
            let _ = r.clr_rx_over().read();
            return Err(Error::Overrun);
        }
        if raw.stop_det() {
            let _ = r.clr_stop_det().read();
        }
        Ok(slave_command(*received, rx_buf.len(), raw.stop_det(), raw.rd_req()))
    }

    /// Blocking version of [`I2cSlave::listen_async`].
    pub fn blocking_listen(&mut self, rx_buf: &mut [u8]) -> Result<SlaveCommand, Error> {
        let mut received = 0;

        loop {
            if let Some(command) = self.poll_command(rx_buf, &mut received)? {
                return Ok(command);
            }
        }
    }

    /// Blocking version of [`I2cSlave::respond_to_read_async`].
    pub fn blocking_respond_to_read(&mut self, data: &[u8]) -> Result<usize, Error> {
        let r = self.regs;
        let mut sent = 0usize;
        loop {
            let raw = r.raw_intr_stat().read();
            if raw.tx_abrt() {
                let _ = r.clr_tx_abrt().read();
            }
            if raw.rd_req() {
                let byte = data.get(sent).copied().unwrap_or(0xFF);
                let _ = r.clr_rd_req().read();
                r.data_cmd().write(|w| w.set_dat(byte));
                if sent < data.len() {
                    sent += 1;
                }
            }
            if raw.rx_done() || raw.stop_det() {
                let _ = r.clr_rx_done().read();
                let _ = r.clr_stop_det().read();
                return Ok(sent);
            }
        }
    }
}

fn slave_command(received: usize, capacity: usize, stop: bool, read: bool) -> Option<SlaveCommand> {
    let stored = received.min(capacity);
    match (received > 0, stop, read) {
        (true, true, _) => Some(SlaveCommand::Write(stored)),
        (true, false, true) => Some(SlaveCommand::WriteRead(stored)),
        (false, _, true) => Some(SlaveCommand::Read),
        _ => None,
    }
}

impl<M> Drop for I2cSlave<'_, M> {
    fn drop(&mut self) {
        self.regs.intr_mask().write_value(Intr(0));
        self.regs.enable().write_value(0);
        if let Some(irq) = self.irq {
            irq.line.disable();
            irq.line.unpend();
            let _ = irq.state.take();
        }
        (self.disable_clock)();
        self.scl.set_as_gpio();
        self.sda.set_as_gpio();
    }
}

impl<M> embedded_hal::i2c::I2c<SevenBitAddress> for I2c<'_, M> {
    fn transaction(&mut self, address: u8, operations: &mut [Operation<'_>]) -> Result<(), Error> {
        self.blocking_transaction(address, operations)
    }
}

impl embedded_hal_async::i2c::I2c<SevenBitAddress> for I2c<'_, Async> {
    async fn transaction(&mut self, address: u8, operations: &mut [Operation<'_>]) -> Result<(), Error> {
        I2c::transaction(self, address, operations).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transaction_input_validation() {
        assert!(matches!(Transfer::new(0x20, &[]), Err(Error::ZeroLength)));
        assert!(matches!(
            Transfer::new(0x20, &[Operation::Write(&[])]),
            Err(Error::ZeroLength)
        ));
        assert!(matches!(
            Transfer::new(0x80, &[Operation::Write(&[0])]),
            Err(Error::InvalidAddress)
        ));
    }

    #[test]
    fn cursors_stream_across_operation_boundaries() {
        let (mut first, mut second) = ([0; 1], [0; 2]);
        let mut ops = [
            Operation::Write(&[0x01]),
            Operation::Read(&mut []),
            Operation::Write(&[0x02]),
            Operation::Read(&mut first),
            Operation::Write(&[]),
            Operation::Read(&mut second),
            Operation::Write(&[0x03]),
        ];
        let mut transfer = Transfer::new(0x42, &ops).unwrap();
        use Command::{Read, Write};
        for cmd in [Write(1), Write(2), Read, Read, Read, Write(3)] {
            assert_eq!(transfer.next(&ops), Some(cmd));
            transfer.queued(&ops, cmd);
        }
        assert!(transfer.next(&ops).is_none());
        assert_eq!(transfer.tx.op, ops.len());
        assert!(!transfer.interrupt_mask(&ops).tx_empty());
        for byte in [10, 20, 30] {
            transfer.receive(&mut ops, byte).unwrap();
        }
        assert_eq!(transfer.receive(&mut ops, 0), Err(Error::Bus));
        assert_eq!(first, [10]);
        assert_eq!(second, [20, 30]);
    }

    #[test]
    fn read_backpressure_resumes_on_rx_not_tx() {
        let mut buf = [0; FIFO_DEPTH + 1];
        let mut ops = [Operation::Read(&mut buf)];
        let mut transfer = Transfer::new(0x42, &ops).unwrap();
        for _ in 0..FIFO_DEPTH {
            assert_eq!(transfer.next(&ops), Some(Command::Read));
            transfer.queued(&ops, Command::Read);
        }
        assert!(transfer.next(&ops).is_none());
        let mask = transfer.interrupt_mask(&ops);
        assert!(mask.rx_full() && !mask.tx_empty());
        transfer.receive(&mut ops, 1).unwrap();
        assert_eq!(transfer.next(&ops), Some(Command::Read));
        assert!(transfer.interrupt_mask(&ops).tx_empty());
    }

    #[test]
    fn premature_stop_is_an_error() {
        let mut buf = [0; 1];
        let mut ops = [Operation::Read(&mut buf)];
        let mut transfer = Transfer::new(0x42, &ops).unwrap();
        assert_eq!(transfer.finish_at_stop(&ops, true), Err(Error::Bus));
        transfer.queued(&ops, Command::Read);
        assert_eq!(transfer.finish_at_stop(&ops, true), Err(Error::Bus));
        transfer.receive(&mut ops, 1).unwrap();
        assert_eq!(transfer.finish_at_stop(&ops, false), Err(Error::Bus));
        assert_eq!(transfer.finish_at_stop(&ops, true), Ok(()));
    }

    #[test]
    fn abort_decoding_preserves_unknown_flags() {
        assert_eq!(decode_abort(TxAbrtSource(1)), Error::AddressNack);
        assert_eq!(decode_abort(TxAbrtSource(1 << 3)), Error::DataNack);
        assert_eq!(decode_abort(TxAbrtSource((1 << 12) | 1)), Error::ArbitrationLost);
        assert_eq!(decode_abort(TxAbrtSource(1 << 9)), Error::Abort(1 << 9));
    }

    #[test]
    fn slave_tracks_discarded_bytes_and_stop_boundaries() {
        assert_eq!(slave_command(3, 0, true, false), Some(SlaveCommand::Write(0)));
        assert_eq!(slave_command(1, 0, false, true), Some(SlaveCommand::WriteRead(0)));
        assert_eq!(slave_command(7, 2, true, true), Some(SlaveCommand::Write(2)));
        assert_eq!(slave_command(0, 2, false, true), Some(SlaveCommand::Read));
        assert_eq!(slave_command(0, 2, true, false), None);
    }

    #[test]
    fn slave_address_validation_and_con_encoding() {
        assert!(!is_valid_slave_address(0x00));
        assert!(!is_valid_slave_address(0x07));
        assert!(is_valid_slave_address(0x08));
        assert!(is_valid_slave_address(0x42));
        assert!(is_valid_slave_address(0x77));
        assert!(!is_valid_slave_address(0x78));
        assert!(!is_valid_slave_address(0xFF));

        let con = slave_con_reg();
        assert!(!con.master_mode());
        assert!(!con.slave_disable());
        assert!(con.speed() == pac::i2c::vals::Speed::FAST);
    }
}
