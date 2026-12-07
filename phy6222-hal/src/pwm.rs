//! PWM: six independent channels, 16-bit counters on the 16 MHz clock.
//!
//! Each channel is its own peripheral (`PWM_CH0`..`PWM_CH5`) and can be
//! routed to any pin. Period and duty change glitch-free at the end of the
//! current period.

use crate::gpio::{AnyPin, Pin, SealedPin};
use crate::pac;
use crate::pac::iomux::vals::Fmux;
use crate::{Peri, PeripheralType};
use core::convert::Infallible;
use core::sync::atomic::{AtomicU8, Ordering};

/// Counter clock before the prescaler.
const CLOCK_HZ: u32 = 16_000_000;

/// Bitmask of running channels; the block's clock and global enable stay on
/// while any is set.
static ACTIVE: AtomicU8 = AtomicU8::new(0);

/// Channel configuration.
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Config {
    /// Prescaler: counter clock = 16 MHz / 2^`divider` (0..=7).
    pub divider: u8,
    /// Counter period in counter ticks (top value; 1..=65535).
    pub top: u16,
    /// Initial compare value; the output is active for `compare` ticks.
    pub compare: u16,
    /// Output starts low and goes high at the compare match (inverted).
    pub invert: bool,
    /// Count up and down (centre-aligned, period doubles).
    pub center_aligned: bool,
}

impl Default for Config {
    fn default() -> Self {
        // 1 kHz, 0 %.
        Self {
            divider: 0,
            top: 16_000,
            compare: 0,
            invert: false,
            center_aligned: false,
        }
    }
}

impl Config {
    /// Edge-aligned config closest to `hz` with the finest resolution.
    pub fn with_frequency(hz: u32) -> Self {
        let mut c = Self::default();
        let hz = hz.max(1);
        for div in 0..=7u8 {
            let top = (CLOCK_HZ >> div) / hz;
            if top <= 0xFFFF || div == 7 {
                c.divider = div;
                c.top = top.clamp(1, 0xFFFF) as u16;
                break;
            }
        }
        c
    }
}

pub(crate) trait SealedChannel {
    const N: u8;
}

/// PWM channel.
#[allow(private_bounds)]
pub trait Channel: SealedChannel + PeripheralType + 'static + Send {}

macro_rules! impl_channel {
    ($type:ident, $n:expr) => {
        impl $crate::pwm::SealedChannel for $crate::peripherals::$type {
            const N: u8 = $n;
        }
        impl $crate::pwm::Channel for $crate::peripherals::$type {}
    };
}
pub(crate) use impl_channel;

/// A running PWM output.
pub struct Pwm<'d> {
    n: u8,
    pin: Peri<'d, AnyPin>,
    top: u16,
}

impl<'d> Pwm<'d> {
    /// Starts channel `ch` on `pin`.
    pub fn new<C: Channel>(_ch: Peri<'d, C>, pin: Peri<'d, impl Pin>, config: Config) -> Self {
        let n = C::N;
        let pin = pin.into();
        critical_section::with(|_| {
            let active = ACTIVE.load(Ordering::Relaxed);
            if active == 0 {
                pac::PCR.sw_clk().modify(|w| w.set_pwm(true));
            }
            ACTIVE.store(active | (1 << n), Ordering::Relaxed);
        });
        let c = pac::PWM.ch(usize::from(n));
        c.ctrl0().write(|w| {
            w.set_div(config.divider.min(7));
            w.set_updown(config.center_aligned);
            w.set_pol(config.invert);
            w.set_instant_load(true);
        });
        let mut p = Self {
            n,
            pin,
            top: config.top.max(1),
        };
        p.write_ctrl1(config.compare);
        pac::PWM.ch(usize::from(n)).ctrl0().modify(|w| w.set_en(true));
        let fmux = Fmux::from_bits(Fmux::PWM0.to_bits() + n);
        p.pin.set_function(fmux);
        critical_section::with(|_| pac::PWM.pwmen().modify(|v| *v |= 0x11));
        p
    }

    fn write_ctrl1(&mut self, compare: u16) {
        let c = pac::PWM.ch(usize::from(self.n));
        c.ctrl0().modify(|w| w.set_load(false));
        c.ctrl1().write(|w| {
            w.set_top(self.top);
            w.set_cmp(compare.min(self.top));
        });
        c.ctrl0().modify(|w| w.set_load(true));
    }

    /// Counter period in ticks.
    pub fn top(&self) -> u16 {
        self.top
    }

    /// Sets the compare value (active ticks per period, clamped to `top`).
    pub fn set_compare(&mut self, compare: u16) {
        self.write_ctrl1(compare)
    }

    /// Sets the period and compare value together.
    pub fn set_period(&mut self, top: u16, compare: u16) {
        self.top = top.max(1);
        self.write_ctrl1(compare)
    }

    /// Sets the duty cycle in percent (0..=100).
    pub fn set_duty_percent(&mut self, percent: u8) {
        let c = u32::from(self.top) * u32::from(percent.min(100)) / 100;
        self.set_compare(c as u16)
    }
}

impl Drop for Pwm<'_> {
    fn drop(&mut self) {
        pac::PWM.ch(usize::from(self.n)).ctrl0().write_value(Default::default());
        self.pin.set_as_gpio();
        critical_section::with(|_| {
            let left = ACTIVE.load(Ordering::Relaxed) & !(1 << self.n);
            ACTIVE.store(left, Ordering::Relaxed);
            if left == 0 {
                pac::PWM.pwmen().modify(|v| *v &= !0x11);
                pac::PCR.sw_clk().modify(|w| w.set_pwm(false));
            }
        });
    }
}

impl embedded_hal::pwm::ErrorType for Pwm<'_> {
    type Error = Infallible;
}

impl embedded_hal::pwm::SetDutyCycle for Pwm<'_> {
    fn max_duty_cycle(&self) -> u16 {
        self.top
    }
    fn set_duty_cycle(&mut self, duty: u16) -> Result<(), Infallible> {
        self.set_compare(duty);
        Ok(())
    }
}
