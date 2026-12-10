//! Embassy time driver: the always-on 32.768 kHz RTC is the clock (24-bit
//! counter, extended to 64 bits in software) and TIMER5 (4 MHz) the alarm.
//! The alarm fires at least every [`MAX_SLEEP`] ticks, so the RTC never
//! wraps (512 s) unobserved.

#[cfg(test)]
use crate::interrupt::Priority;
#[cfg(not(test))]
use crate::interrupt::{InterruptExt, Priority};
#[cfg(not(test))]
use crate::pac;
use crate::{rtc, timer};
#[cfg(not(test))]
use core::cell::{Cell, RefCell};
#[cfg(not(test))]
use critical_section::{CriticalSection, Mutex};
use embassy_time_driver::Driver;
#[cfg(not(test))]
use embassy_time_queue_utils::Queue;

const MAX_SLEEP: u64 = rtc::TICK_HZ as u64 * 60;

// Translate a nonzero RTC interval (clamped to MAX_SLEEP) to a timer period,
// rounding up to a full hardware count. The timer counts through zero.
#[cfg_attr(test, allow(dead_code))]
fn alarm_load(ticks: u64) -> u32 {
    ((ticks.min(MAX_SLEEP) * u64::from(timer::TICK_HZ)).div_ceil(u64::from(rtc::TICK_HZ)) - 1) as u32
}

#[cfg(not(test))]
mod hw {
    use super::*;

    #[derive(Clone, Copy)]
    struct Rtc {
        last: u32,
        base: u64,
    }

    struct TimeDriver {
        rtc: Mutex<Cell<Rtc>>,
        queue: Mutex<RefCell<Queue>>,
    }

    embassy_time_driver::time_driver_impl!(static DRIVER: TimeDriver = TimeDriver {
        rtc: Mutex::new(Cell::new(Rtc { last: 0, base: 0 })),
        queue: Mutex::new(RefCell::new(Queue::new())),
    });

    impl TimeDriver {
        fn now_cs(&self, cs: CriticalSection) -> u64 {
            let cell = self.rtc.borrow(cs);
            let mut r = cell.get();
            let cnt = rtc::count();
            r.base += u64::from(rtc::elapsed_ticks(r.last, cnt));
            r.last = cnt;
            cell.set(r);
            r.base
        }

        /// Arms TIMER5 for `at`; false if `at` has already passed.
        fn set_alarm(&self, cs: CriticalSection, at: u64) -> bool {
            let now = self.now_cs(cs);
            if at <= now {
                return false;
            }
            timer::arm(pac::TIM5, crate::interrupt::Interrupt::TIM5, alarm_load(at - now));
            true
        }

        fn rearm(&self, cs: CriticalSection) {
            let mut q = self.queue.borrow(cs).borrow_mut();
            loop {
                let next = q.next_expiration(self.now_cs(cs));
                if self.set_alarm(cs, next) {
                    return;
                }
            }
        }
    }

    impl Driver for TimeDriver {
        fn now(&self) -> u64 {
            critical_section::with(|cs| self.now_cs(cs))
        }

        fn schedule_wake(&self, at: u64, waker: &core::task::Waker) {
            critical_section::with(|cs| {
                if self.queue.borrow(cs).borrow_mut().schedule_wake(at, waker) {
                    self.rearm(cs);
                }
            })
        }
    }

    /// TIMER5 belongs to the time driver.
    #[unsafe(no_mangle)]
    extern "C" fn TIM5() {
        critical_section::with(|cs| {
            let _ = pac::TIM5.eoi().read();
            DRIVER.rearm(cs);
        });
    }

    pub(super) fn init(prio: Priority) {
        critical_section::with(|cs| {
            let irq = crate::interrupt::Interrupt::TIM5;
            irq.disable();
            pac::PCR.sw_clk().modify(|w| w.set_timer5(true));
            // TIM6 shares this reset. Release it without resetting either channel.
            pac::PCR.sw_reset0().modify(|w| w.set_timer5_6(true));
            DRIVER.rtc.borrow(cs).set(Rtc {
                last: rtc::count(),
                base: 0,
            });
            DRIVER.rearm(cs);
            irq.set_priority(prio);
            unsafe { irq.enable() };
        });
    }
}

#[cfg(test)]
mod host_mock {
    use super::*;
    use core::sync::atomic::{AtomicU64, Ordering};

    struct HostTimeDriver;

    embassy_time_driver::time_driver_impl!(static HOST_DRIVER: HostTimeDriver = HostTimeDriver);

    impl Driver for HostTimeDriver {
        fn now(&self) -> u64 {
            static TICKS: AtomicU64 = AtomicU64::new(1);
            TICKS.fetch_add(1, Ordering::Relaxed)
        }

        fn schedule_wake(&self, _at: u64, _waker: &core::task::Waker) {}
    }
}

pub(crate) fn init(prio: Priority) {
    #[cfg(not(test))]
    hw::init(prio);
    #[cfg(test)]
    let _ = prio;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alarm_rounds_to_whole_counts_and_clamps() {
        assert_eq!(alarm_load(1), 122);
        assert_eq!(alarm_load(128), 15_624);
        assert_eq!(alarm_load(u64::MAX), 239_999_999);
    }
}
