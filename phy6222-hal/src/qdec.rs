//! Hardware quadrature decoder (QDEC) with three axes (X, Y, Z), optional
//! index channel, and blocking or interrupt-driven async readout.
//!
//! Each axis decodes two phase-shifted inputs (A and B) in 1×, 2×, or 4×
//! resolution on any GPIO pins via the IOMUX full-mux matrix.

use crate::gpio::{AnyPin, Pin, Pull, SealedPin};
use crate::interrupt::typelevel::{Binding, Handler, Interrupt as TypeInterrupt};
use crate::interrupt::{Interrupt, InterruptExt, Priority};
use crate::pac::iomux::vals::Fmux;
use crate::pac::qdec::vals::{IndexMode as PacIndexMode, IntMode, QuadratureMode as PacQuadMode};
use crate::{Peri, pac, peripherals};
use core::cell::Cell;
use core::future::poll_fn;
use core::marker::PhantomData;
use core::task::{Poll, Waker};
use critical_section::Mutex;
use embassy_hal_internal::drop::OnDrop;

/// Hardware QDEC axis.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u8)]
pub enum Axis {
    /// Channel 0 (X axis: `CHAX` / `CHBX` / `CHIX`).
    #[default]
    X = 0,
    /// Channel 1 (Y axis: `CHAY` / `CHBY` / `CHIY`).
    Y = 1,
    /// Channel 2 (Z axis: `CHAZ` / `CHBZ` / `CHIZ`).
    Z = 2,
}

impl Axis {
    const fn index(self) -> usize {
        self as usize
    }

    const fn fmux(self) -> (Fmux, Fmux, Fmux) {
        match self {
            Self::X => (Fmux::CHAX, Fmux::CHBX, Fmux::CHIX),
            Self::Y => (Fmux::CHAY, Fmux::CHBY, Fmux::CHIY),
            Self::Z => (Fmux::CHAZ, Fmux::CHBZ, Fmux::CHIZ),
        }
    }
}

/// Quadrature edge counting resolution.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum QuadratureMode {
    /// Count 1× per quadrature cycle.
    X1,
    /// Count 2× per quadrature cycle.
    X2,
    /// Count 4× per quadrature cycle (all edges on A and B).
    #[default]
    X4,
}

impl QuadratureMode {
    const fn to_pac(self) -> PacQuadMode {
        match self {
            Self::X1 => PacQuadMode::X1,
            Self::X2 => PacQuadMode::X2,
            Self::X4 => PacQuadMode::X4,
        }
    }
}

/// Optional index (Z/home) pin trigger mode.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum IndexMode {
    /// Count while the index input is high.
    HighLevel,
    /// Count rising edges on the index input.
    #[default]
    RisingEdge,
    /// Count falling edges on the index input.
    FallingEdge,
    /// Count both edges on the index input.
    BothEdges,
}

impl IndexMode {
    const fn to_pac(self) -> PacIndexMode {
        match self {
            Self::HighLevel => PacIndexMode::HighLevel,
            Self::RisingEdge => PacIndexMode::RisingEdge,
            Self::FallingEdge => PacIndexMode::FallingEdge,
            Self::BothEdges => PacIndexMode::BothEdges,
        }
    }
}

/// QDEC configuration.
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Config {
    /// Hardware channel (X, Y, or Z).
    pub axis: Axis,
    /// Quadrature counting resolution (1×, 2×, or 4×).
    pub mode: QuadratureMode,
    /// Internal pull resistor applied to the input pins.
    pub pull: Pull,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            axis: Axis::X,
            mode: QuadratureMode::X4,
            pull: Pull::Up,
        }
    }
}

/// Blocking mode marker for [`Qdec`].
pub struct Blocking;
/// Async (interrupt-driven) mode marker for [`Qdec`].
pub struct Async;

struct IrqState {
    changed: Mutex<Cell<bool>>,
    waker: Mutex<Cell<Option<Waker>>>,
}

impl IrqState {
    const fn new() -> Self {
        Self {
            changed: Mutex::new(Cell::new(false)),
            waker: Mutex::new(Cell::new(None)),
        }
    }

    fn reset(&self) {
        let waker = critical_section::with(|cs| {
            self.changed.borrow(cs).set(false);
            self.waker.borrow(cs).take()
        });
        drop(waker);
    }

    fn notify(&self) -> Option<Waker> {
        critical_section::with(|cs| {
            self.changed.borrow(cs).set(true);
            self.waker.borrow(cs).take()
        })
    }
}

static IRQ_STATE: IrqState = IrqState::new();

/// QDEC interrupt handler for [`Qdec::new_async`]; bind it with [`crate::bind_interrupts!`].
pub struct InterruptHandler {
    _p: (),
}

impl Handler<crate::interrupt::typelevel::QDEC> for InterruptHandler {
    unsafe fn on_interrupt() {
        let q = pac::QDEC;
        let status = q.int_status().read();
        q.int_clear().write_value(status);
        if let Some(waker) = IRQ_STATE.notify() {
            waker.wake();
        }
    }
}

/// Hardware quadrature encoder decoder.
pub struct Qdec<'d, M = Blocking> {
    _p: Peri<'d, peripherals::QDEC>,
    axis: Axis,
    pin_a: Peri<'d, AnyPin>,
    pin_b: Peri<'d, AnyPin>,
    pin_i: Option<Peri<'d, AnyPin>>,
    last_count: u32,
    _mode: PhantomData<M>,
}

impl<'d> Qdec<'d, Blocking> {
    /// Initializes QDEC in polled mode on pins `a` and `b`.
    pub fn new(p: Peri<'d, peripherals::QDEC>, a: Peri<'d, impl Pin>, b: Peri<'d, impl Pin>, config: Config) -> Self {
        Self::init_inner(p, a.into(), b.into(), None, IndexMode::RisingEdge, config, false)
    }

    /// Initializes QDEC in polled mode with an optional index pin `index`.
    pub fn new_with_index(
        p: Peri<'d, peripherals::QDEC>,
        a: Peri<'d, impl Pin>,
        b: Peri<'d, impl Pin>,
        index: Peri<'d, impl Pin>,
        index_mode: IndexMode,
        config: Config,
    ) -> Self {
        Self::init_inner(p, a.into(), b.into(), Some(index.into()), index_mode, config, false)
    }
}

impl<'d> Qdec<'d, Async> {
    /// Initializes QDEC with the `QDEC` NVIC interrupt bound for async updates.
    pub fn new_async(
        p: Peri<'d, peripherals::QDEC>,
        _irq: impl Binding<crate::interrupt::typelevel::QDEC, InterruptHandler> + 'd,
        a: Peri<'d, impl Pin>,
        b: Peri<'d, impl Pin>,
        config: Config,
    ) -> Self {
        Self::init_inner(p, a.into(), b.into(), None, IndexMode::RisingEdge, config, true)
    }

    /// Initializes async QDEC with an index pin.
    pub fn new_async_with_index(
        p: Peri<'d, peripherals::QDEC>,
        _irq: impl Binding<crate::interrupt::typelevel::QDEC, InterruptHandler> + 'd,
        a: Peri<'d, impl Pin>,
        b: Peri<'d, impl Pin>,
        index: Peri<'d, impl Pin>,
        index_mode: IndexMode,
        config: Config,
    ) -> Self {
        Self::init_inner(p, a.into(), b.into(), Some(index.into()), index_mode, config, true)
    }

    /// Waits asynchronously until the quadrature counter changes and returns
    /// the signed delta since the previous call to [`Self::delta`] or
    /// [`Self::wait_delta`].
    pub async fn wait_delta(&mut self) -> i32 {
        loop {
            let d = self.delta();
            if d != 0 {
                return d;
            }
            let _cleanup = OnDrop::new(|| drop(critical_section::with(|cs| IRQ_STATE.waker.borrow(cs).take())));
            poll_fn(|cx| {
                critical_section::with(|cs| {
                    let changed = IRQ_STATE.changed.borrow(cs);
                    if changed.get() {
                        changed.set(false);
                        Poll::Ready(())
                    } else {
                        let slot = IRQ_STATE.waker.borrow(cs);
                        slot.set(Some(match slot.take() {
                            Some(old) if old.will_wake(cx.waker()) => old,
                            _ => cx.waker().clone(),
                        }));
                        Poll::Pending
                    }
                })
            })
            .await;
        }
    }
}

impl<'d, M> Qdec<'d, M> {
    fn init_inner(
        p: Peri<'d, peripherals::QDEC>,
        pin_a: Peri<'d, AnyPin>,
        pin_b: Peri<'d, AnyPin>,
        pin_i: Option<Peri<'d, AnyPin>>,
        index_mode: IndexMode,
        config: Config,
        enable_irq: bool,
    ) -> Self {
        Interrupt::QDEC.disable();
        critical_section::with(|_| {
            pac::PCR.sw_clk().modify(|w| w.set_qdec(true));
            pac::PCR.sw_reset0().modify(|w| w.set_qdec(false));
            pac::PCR.sw_reset0().modify(|w| w.set_qdec(true));
        });

        let (fa, fb, fi) = config.axis.fmux();
        pin_a.set_pull(config.pull);
        pin_a.set_function(fa);
        pin_b.set_pull(config.pull);
        pin_b.set_function(fb);
        if let Some(ref pi) = pin_i {
            pi.set_pull(config.pull);
            pi.set_function(fi);
        }

        let idx = config.axis.index();
        let q = pac::QDEC;
        q.enable().write_value(Default::default());
        q.int_enable().write_value(Default::default());
        q.int_clear().write(|w| {
            w.set_quadrature(idx, true);
            w.set_index(idx, true);
            w.set_f20(idx, true);
            w.set_zero_to_f(idx, true);
        });
        q.ch(idx).mode().write(|w| {
            w.set_quadrature(config.mode.to_pac());
            w.set_index(index_mode.to_pac());
        });

        IRQ_STATE.reset();
        if enable_irq {
            q.int_enable().write(|w| {
                w.set_quadrature_mode(idx, IntMode::Change);
                w.set_quadrature(idx, true);
            });
            crate::interrupt::typelevel::QDEC::set_priority(Priority::P2);
            crate::interrupt::typelevel::QDEC::unpend();
            unsafe { crate::interrupt::typelevel::QDEC::enable() };
        }

        q.enable().write(|w| w.set_channel(idx, true));
        let initial = q.ch(idx).quadrature_count().read();

        Self {
            _p: p,
            axis: config.axis,
            pin_a,
            pin_b,
            pin_i,
            last_count: initial,
            _mode: PhantomData,
        }
    }

    /// Reads the raw hardware 32-bit quadrature counter as a signed position.
    pub fn count(&self) -> i32 {
        pac::QDEC.ch(self.axis.index()).quadrature_count().read() as i32
    }

    /// Reads the signed quadrature count delta since the previous call to
    /// [`Self::delta`] (or construction).
    pub fn delta(&mut self) -> i32 {
        let now = pac::QDEC.ch(self.axis.index()).quadrature_count().read();
        let diff = signed_delta(self.last_count, now);
        self.last_count = now;
        diff
    }

    /// Reads the raw hardware index channel counter.
    pub fn index_count(&self) -> u32 {
        pac::QDEC.ch(self.axis.index()).index_count().read()
    }
}

impl<M> Drop for Qdec<'_, M> {
    fn drop(&mut self) {
        Interrupt::QDEC.disable();
        let idx = self.axis.index();
        let q = pac::QDEC;
        q.enable().modify(|w| w.set_channel(idx, false));
        q.int_enable().write_value(Default::default());
        q.int_clear().write(|w| {
            w.set_quadrature(idx, true);
            w.set_index(idx, true);
        });
        Interrupt::QDEC.unpend();
        IRQ_STATE.reset();

        self.pin_a.set_as_gpio();
        self.pin_b.set_as_gpio();
        if let Some(ref pi) = self.pin_i {
            pi.set_as_gpio();
        }
        critical_section::with(|_| pac::PCR.sw_clk().modify(|w| w.set_qdec(false)));
    }
}

/// Computes the signed 32-bit wrapping delta from `prev` to `now`.
pub const fn signed_delta(prev: u32, now: u32) -> i32 {
    now.wrapping_sub(prev) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_delta_handles_wraparound_in_both_directions() {
        assert_eq!(signed_delta(0, 5), 5);
        assert_eq!(signed_delta(5, 0), -5);
        assert_eq!(signed_delta(u32::MAX - 2, 3), 6);
        assert_eq!(signed_delta(2, u32::MAX - 1), -4);
    }

    #[test]
    fn axis_fmux_mapping_matches_iomux_table() {
        assert!(Axis::X.fmux() == (Fmux::CHAX, Fmux::CHBX, Fmux::CHIX));
        assert!(Axis::Y.fmux() == (Fmux::CHAY, Fmux::CHBY, Fmux::CHIY));
        assert!(Axis::Z.fmux() == (Fmux::CHAZ, Fmux::CHBZ, Fmux::CHIZ));
    }

    #[test]
    fn irq_state_notifies_and_resets() {
        let state = IrqState::new();
        assert!(state.notify().is_none());
        assert!(critical_section::with(|cs| state.changed.borrow(cs).get()));
        state.reset();
        assert!(!critical_section::with(|cs| state.changed.borrow(cs).get()));
    }
}
