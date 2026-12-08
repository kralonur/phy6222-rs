//! Application timer on TIM6 (32-bit, 4 MHz).
//!
//! The SDK lists only TIM5 and TIM6 as application timers. TIM1 and TIM4
//! serve the radio scheduler, TIM2 drives the ROM/SDK system tick, and TIM3
//! supplies ROM fine time. TIM5 is reserved for Embassy time; this API does
//! not expose it even when `time-driver` is disabled.

use crate::interrupt::typelevel::{Binding, Handler, Interrupt as TypeInterrupt};
use crate::interrupt::{Interrupt, InterruptExt, Priority};
use crate::pac::timer::{Timer as Registers, vals::Mode as HardwareMode};
use crate::{Peri, pac, peripherals};
use core::cell::Cell;
use core::future::poll_fn;
use core::task::{Poll, Waker};
use critical_section::Mutex;
use embassy_hal_internal::drop::OnDrop;

/// Timer input clock frequency in hertz.
pub const TICK_HZ: u32 = 4_000_000;
const TICKS_PER_US: u32 = TICK_HZ / 1_000_000;

struct AsyncState {
    expired: Mutex<Cell<bool>>,
    one_shot: Mutex<Cell<bool>>,
    waker: Mutex<Cell<Option<Waker>>>,
}

impl AsyncState {
    const fn new() -> Self {
        Self {
            expired: Mutex::new(Cell::new(false)),
            one_shot: Mutex::new(Cell::new(false)),
            waker: Mutex::new(Cell::new(None)),
        }
    }

    fn reset(&self) {
        let waker = critical_section::with(|cs| {
            self.expired.borrow(cs).set(false);
            self.one_shot.borrow(cs).set(false);
            self.waker.borrow(cs).take()
        });
        drop(waker);
    }

    fn mark_expired(&self) -> (bool, Option<Waker>) {
        critical_section::with(|cs| {
            self.expired.borrow(cs).set(true);
            (self.one_shot.borrow(cs).get(), self.waker.borrow(cs).take())
        })
    }

    #[cfg(test)]
    fn take_expired(&self) -> bool {
        critical_section::with(|cs| {
            let cell = self.expired.borrow(cs);
            let was = cell.get();
            cell.set(false);
            was
        })
    }
}

static ASYNC_STATE: AsyncState = AsyncState::new();

/// TIM6 interrupt handler for [`AsyncTimer`]; bind it with [`crate::bind_interrupts!`].
pub struct InterruptHandler {
    _p: (),
}

impl Handler<crate::interrupt::typelevel::TIM6> for InterruptHandler {
    unsafe fn on_interrupt() {
        let _ = pac::TIM6.eoi().read();
        let (one_shot, waker) = ASYNC_STATE.mark_expired();
        if one_shot {
            disarm(pac::TIM6, Interrupt::TIM6);
        }
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// Timer reload behavior.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Mode {
    /// Stops the timer when the first expiry is observed by [`Timer::poll_expired`].
    OneShot,
    /// Automatically reloads the period in hardware.
    Periodic,
}

/// Error starting a timer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Error {
    /// The period is zero or exceeds `2^30` microseconds.
    InvalidPeriod,
}

/// Polled application timer. This driver does not enable the TIM6 NVIC interrupt.
pub struct Timer<'d> {
    _p: Peri<'d, peripherals::TIM6>,
    mode: Option<Mode>,
}

impl<'d> Timer<'d> {
    /// Enables the TIM6 clock and leaves the timer stopped.
    pub fn new(p: Peri<'d, peripherals::TIM6>) -> Self {
        Interrupt::TIM6.disable();
        critical_section::with(|_| {
            pac::PCR.sw_clk().modify(|w| w.set_timer6(true));
            // Release the shared reset, but never pulse it while TIM5 may be in use.
            pac::PCR.sw_reset0().modify(|w| w.set_timer5_6(true));
        });
        disarm(pac::TIM6, Interrupt::TIM6);
        Self { _p: p, mode: None }
    }

    /// Starts or restarts a timer with a nonzero period in microseconds.
    /// An invalid period leaves the previous timer configuration unchanged.
    pub fn start(&mut self, period_us: u32, mode: Mode) -> Result<(), Error> {
        arm(pac::TIM6, Interrupt::TIM6, period_load(period_us)?);
        self.mode = Some(mode);
        Ok(())
    }

    /// Returns and acknowledges one pending expiry.
    /// Multiple periods elapsed between polls can coalesce into one expiry.
    pub fn poll_expired(&mut self) -> bool {
        if self.mode.is_none() || pac::TIM6.int_status().read() & 1 == 0 {
            return false;
        }
        if self.mode == Some(Mode::OneShot) {
            self.stop();
        } else {
            let _ = pac::TIM6.eoi().read();
            Interrupt::TIM6.unpend();
        }
        true
    }

    /// Returns the raw down-counter value. Hardware reloads it even in
    /// [`Mode::OneShot`] until the expiry is polled or the timer is stopped.
    pub fn current_count(&self) -> u32 {
        pac::TIM6.current_count().read()
    }

    /// Stops the timer and discards any pending expiry.
    pub fn stop(&mut self) {
        disarm(pac::TIM6, Interrupt::TIM6);
        self.mode = None;
    }
}

impl Drop for Timer<'_> {
    fn drop(&mut self) {
        self.stop();
        critical_section::with(|_| pac::PCR.sw_clk().modify(|w| w.set_timer6(false)));
    }
}

/// Interrupt-driven async application timer on TIM6 (32-bit, 4 MHz).
///
/// Works independently of the `time-driver` feature and gives microsecond
/// precision (`1..=2^30` µs) using the `TIM6` NVIC interrupt.
pub struct AsyncTimer<'d> {
    _p: Peri<'d, peripherals::TIM6>,
    mode: Option<Mode>,
}

impl<'d> AsyncTimer<'d> {
    /// Enables the TIM6 clock, binds its NVIC interrupt, and leaves the timer stopped.
    pub fn new(
        p: Peri<'d, peripherals::TIM6>,
        _irq: impl Binding<crate::interrupt::typelevel::TIM6, InterruptHandler> + 'd,
    ) -> Self {
        crate::interrupt::typelevel::TIM6::disable();
        critical_section::with(|_| {
            pac::PCR.sw_clk().modify(|w| w.set_timer6(true));
            pac::PCR.sw_reset0().modify(|w| w.set_timer5_6(true));
        });
        ASYNC_STATE.reset();
        disarm(pac::TIM6, Interrupt::TIM6);
        crate::interrupt::typelevel::TIM6::set_priority(Priority::P2);
        crate::interrupt::typelevel::TIM6::unpend();
        unsafe { crate::interrupt::typelevel::TIM6::enable() };
        Self { _p: p, mode: None }
    }

    /// Starts or restarts the timer with a nonzero period in microseconds.
    /// An invalid period leaves the previous timer configuration unchanged.
    pub fn start(&mut self, period_us: u32, mode: Mode) -> Result<(), Error> {
        let load = period_load(period_us)?;
        critical_section::with(|cs| {
            ASYNC_STATE.expired.borrow(cs).set(false);
            ASYNC_STATE.one_shot.borrow(cs).set(mode == Mode::OneShot);
            arm(pac::TIM6, Interrupt::TIM6, load);
        });
        self.mode = Some(mode);
        Ok(())
    }

    /// Waits asynchronously until the timer expires.
    ///
    /// Returns immediately if the timer is stopped. In [`Mode::Periodic`],
    /// multiple expiries between awaits coalesce into a single wakeup.
    pub async fn wait(&mut self) {
        if self.mode.is_none() {
            return;
        }
        wait_for_expiry().await;
        if self.mode == Some(Mode::OneShot) {
            self.mode = None;
        }
    }

    /// Runs a one-shot microsecond delay using TIM6. Cancelling the future
    /// stops the timer cleanly.
    pub async fn delay_us(&mut self, period_us: u32) -> Result<(), Error> {
        let load = period_load(period_us)?;
        self.stop();
        critical_section::with(|cs| {
            ASYNC_STATE.expired.borrow(cs).set(false);
            ASYNC_STATE.one_shot.borrow(cs).set(true);
            arm(pac::TIM6, Interrupt::TIM6, load);
        });
        let _cleanup = OnDrop::new(|| {
            critical_section::with(|_| disarm(pac::TIM6, Interrupt::TIM6));
            ASYNC_STATE.reset();
        });
        wait_for_expiry().await;
        core::mem::forget(_cleanup);
        Ok(())
    }

    /// Returns the raw down-counter value.
    pub fn current_count(&self) -> u32 {
        pac::TIM6.current_count().read()
    }

    /// Stops the timer and discards any pending expiry.
    pub fn stop(&mut self) {
        critical_section::with(|_| disarm(pac::TIM6, Interrupt::TIM6));
        ASYNC_STATE.reset();
        self.mode = None;
    }
}

impl Drop for AsyncTimer<'_> {
    fn drop(&mut self) {
        Interrupt::TIM6.disable();
        self.stop();
        critical_section::with(|_| pac::PCR.sw_clk().modify(|w| w.set_timer6(false)));
    }
}

async fn wait_for_expiry() {
    let _cleanup = OnDrop::new(|| drop(critical_section::with(|cs| ASYNC_STATE.waker.borrow(cs).take())));
    poll_fn(|cx| {
        critical_section::with(|cs| {
            let expired = ASYNC_STATE.expired.borrow(cs);
            if expired.get() {
                expired.set(false);
                Poll::Ready(())
            } else {
                let slot = ASYNC_STATE.waker.borrow(cs);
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

fn period_load(period_us: u32) -> Result<u32, Error> {
    // Includes zero (SDK programs TIM2 with load = 2499 for 625 µs at 4 MHz).
    let ticks = u64::from(period_us) * u64::from(TICKS_PER_US);
    ticks
        .checked_sub(1)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or(Error::InvalidPeriod)
}

fn disarm(t: Registers, irq: Interrupt) {
    t.control().write(|w| w.set_int_mask(true));
    let _ = t.eoi().read();
    irq.unpend();
}

pub(crate) fn arm(t: Registers, irq: Interrupt, load: u32) {
    disarm(t, irq);
    t.control().write(|w| {
        w.set_mode(HardwareMode::UserDefined);
        w.set_int_mask(true);
    });
    t.load_count().write_value(load);
    // Enable the peripheral interrupt source, even for polling: INT_STATUS
    // reports the masked status. The polled driver leaves its NVIC IRQ off.
    t.control().write(|w| {
        w.set_mode(HardwareMode::UserDefined);
        w.set_enable(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn microsecond_periods_include_zero_and_fit_in_the_counter() {
        assert_eq!(period_load(0), Err(Error::InvalidPeriod));
        assert_eq!(period_load(1), Ok(3));
        assert_eq!(period_load(625), Ok(2499));
        assert_eq!(period_load(1 << 30), Ok(u32::MAX));
        assert_eq!(period_load((1 << 30) + 1), Err(Error::InvalidPeriod));
    }

    #[test]
    fn async_state_tracks_expiry_and_one_shot() {
        let state = AsyncState::new();
        assert!(!state.take_expired());
        critical_section::with(|cs| state.one_shot.borrow(cs).set(true));
        let (one_shot, waker) = state.mark_expired();
        assert!(one_shot);
        assert!(waker.is_none());
        assert!(state.take_expired());
        assert!(!state.take_expired());
        state.reset();
        assert!(!critical_section::with(|cs| state.one_shot.borrow(cs).get()));
    }
}
