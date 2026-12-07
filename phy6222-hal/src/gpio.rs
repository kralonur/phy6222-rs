//! General-purpose I/O.
//!
//! Pins are numbered densely like the SDK's `gpio_pin_e` (P0..P3, P7, P9,
//! P10, P11, P14..P18, P20, P23..P27, P31..P34 are 0..22); that index is the
//! bit in the GPIO and IOMUX registers.

use crate::pac;
use crate::pac::iomux::vals::Fmux;
use crate::{Peri, PeripheralType};
use core::convert::Infallible;

/// Pad pull resistor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u8)]
pub enum Pull {
    /// Floating.
    None = 0,
    /// Strong pull-up (~10 kΩ).
    UpStrong = 1,
    /// Weak pull-up (~150 kΩ).
    Up = 2,
    /// Pull-down.
    Down = 3,
}

/// Logic level.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Level {
    /// Low.
    Low,
    /// High.
    High,
}

impl From<bool> for Level {
    fn from(b: bool) -> Self {
        if b { Level::High } else { Level::Low }
    }
}

/// (IOCTL index, low bit) of each pin's 2-bit pull field; index 3 is PMCTL0.
const PULL: [(u8, u8); 23] = [
    (0, 1),
    (0, 4),
    (0, 7),
    (0, 10),
    (0, 22),
    (0, 28),
    (1, 1),
    (1, 4),
    (1, 13),
    (1, 16),
    (1, 19),
    (1, 22),
    (1, 25),
    (2, 1),
    (2, 10),
    (2, 13),
    (2, 16),
    (2, 19),
    (2, 22),
    (3, 4),
    (3, 7),
    (3, 10),
    (3, 13),
];

/// Hardware pad number (`P0`..`P34`) for each dense pin index (`0..=22`), matching SDK `c_gpio_index`.
pub(crate) const PAD_INDEX: [u8; 23] = [
    0, 1, 2, 3, 7, 9, 10, 11, 14, 15, 16, 17, 18, 20, 23, 24, 25, 26, 27, 31, 32, 33, 34,
];

/// Dense index of P16 and P17 (shared with the optional external 32.768 kHz crystal).
pub(crate) const PIN_P16: u8 = 10;
pub(crate) const PIN_P17: u8 = 11;

pub(crate) fn set_pull_raw(pin: u8, pull: Pull) {
    let (i, lo) = PULL[usize::from(pin)];
    // P31..P34 pulls live in PMCTL0.
    let reg = if i < 3 {
        pac::AON.ioctl(usize::from(i))
    } else {
        unsafe { pac::common::Reg::from_ptr(pac::AON.pmctl0().as_ptr().cast()) }
    };
    // Several pins share every pad and port register. An IRQ may own another pin.
    critical_section::with(|_| reg.modify(|v| *v = (*v & !(3 << lo)) | ((pull as u32) << lo)));
}

/// Configures a pin as a GPIO input with AON edge-wakeup polarity and mask enabled.
pub(crate) fn configure_wakeup_raw(pin: u8, falling: bool) {
    let bit = 1u32 << pin;
    let (i, lo) = PULL[usize::from(pin)];
    let pol_bit = 1u32 << (lo - 1);
    let pad = PAD_INDEX[usize::from(pin)];

    set_pull_raw(pin, if falling { Pull::UpStrong } else { Pull::Down });
    critical_section::with(|_| {
        pac::IOMUX.full_mux0_en().modify(|v| *v &= !bit);
        pac::GPIO.swporta_ddr().modify(|v| *v &= !bit);
        pac::GPIO.inttype_level().modify(|v| *v |= bit);
        let pol_reg = if i < 3 {
            pac::AON.ioctl(usize::from(i))
        } else {
            unsafe { pac::common::Reg::from_ptr(pac::AON.pmctl0().as_ptr().cast()) }
        };
        pol_reg.modify(|v| {
            if falling {
                *v |= pol_bit;
            } else {
                *v &= !pol_bit;
            }
        });
        if pad < 32 {
            pac::AON.wakeup_mask(0).modify(|v| *v |= 1u32 << pad);
        } else {
            pac::AON.wakeup_mask(1).modify(|v| *v |= 1u32 << (pad - 32));
        }
    });
}

/// P11 is the first of the analog-capable pins (P11..P25).
const ANALOG_FIRST: u8 = 7;
const ANALOG_LAST: u8 = 16;

pub(crate) trait SealedPin {
    fn pin(&self) -> u8;

    fn bit(&self) -> u32 {
        1 << self.pin()
    }

    fn set_pull(&self, pull: Pull) {
        set_pull_raw(self.pin(), pull);
    }

    /// Plain GPIO: no peripheral function, no analog function.
    fn set_as_gpio(&self) {
        critical_section::with(|_| pac::IOMUX.full_mux0_en().modify(|v| *v &= !self.bit()));
        self.set_analog(false);
    }

    /// Connects the pad to the analog bus (P11..P25 only; no-op otherwise).
    fn set_analog(&self, on: bool) {
        let n = self.pin();
        if (ANALOG_FIRST..=ANALOG_LAST).contains(&n) {
            let bit = 1 << (n - ANALOG_FIRST);
            critical_section::with(|_| {
                pac::IOMUX
                    .analog_io_en()
                    .modify(|v| if on { *v |= bit } else { *v &= !bit });
            });
        }
    }

    /// Hands the pin to a peripheral function.
    fn set_function(&self, f: Fmux) {
        self.set_as_gpio();
        critical_section::with(|_| {
            pac::GPIO.swporta_ddr().modify(|v| *v &= !self.bit());
            let n = usize::from(self.pin());
            pac::IOMUX.gpio_sel(n / 4).modify(|w| w.set_sel(n % 4, f));
            pac::IOMUX.full_mux0_en().modify(|v| *v |= self.bit());
        });
    }
}

/// A GPIO pin.
#[allow(private_bounds)]
pub trait Pin: PeripheralType + Into<AnyPin> + SealedPin + Sized + 'static {
    /// Dense pin index (0..=22).
    fn number(&self) -> u8 {
        self.pin()
    }
}

/// Any pin, type-erased.
pub struct AnyPin {
    pub(crate) pin: u8,
}

impl AnyPin {
    /// # Safety
    /// The pin must not be in use by another driver.
    pub unsafe fn steal(pin: u8) -> Peri<'static, Self> {
        unsafe { Peri::new_unchecked(Self { pin }) }
    }
}

embassy_hal_internal::impl_peripheral!(AnyPin);

impl SealedPin for AnyPin {
    fn pin(&self) -> u8 {
        self.pin
    }
}

impl Pin for AnyPin {}

macro_rules! impl_pins {
    ($($name:ident => $n:expr),* $(,)?) => {
        $(
            impl $crate::gpio::SealedPin for $crate::peripherals::$name {
                fn pin(&self) -> u8 {
                    $n
                }
            }
            impl $crate::gpio::Pin for $crate::peripherals::$name {}
            impl From<$crate::peripherals::$name> for $crate::gpio::AnyPin {
                fn from(_: $crate::peripherals::$name) -> Self {
                    $crate::gpio::AnyPin { pin: $n }
                }
            }
        )*
    };
}
pub(crate) use impl_pins;

/// A pin configurable as input or output.
pub struct Flex<'d> {
    pin: Peri<'d, AnyPin>,
}

impl<'d> Flex<'d> {
    /// Takes the pin as a GPIO, initially an input with no pull.
    pub fn new(pin: Peri<'d, impl Pin>) -> Self {
        let pin = pin.into();
        pin.set_as_gpio();
        let mut f = Self { pin };
        f.set_as_input(Pull::None);
        f
    }

    /// Makes the pin an input with `pull`.
    pub fn set_as_input(&mut self, pull: Pull) {
        critical_section::with(|_| pac::GPIO.swporta_ddr().modify(|v| *v &= !self.pin.bit()));
        self.pin.set_pull(pull);
    }

    /// Makes the pin a push-pull output, driving the last set level.
    pub fn set_as_output(&mut self) {
        critical_section::with(|_| pac::GPIO.swporta_ddr().modify(|v| *v |= self.pin.bit()));
    }

    /// Sets the output level.
    pub fn set_level(&mut self, level: Level) {
        let bit = self.pin.bit();
        critical_section::with(|_| {
            pac::GPIO
                .swporta_dr()
                .modify(|v| if level == Level::High { *v |= bit } else { *v &= !bit });
        });
    }

    /// Sets the output high.
    pub fn set_high(&mut self) {
        self.set_level(Level::High)
    }

    /// Sets the output low.
    pub fn set_low(&mut self) {
        self.set_level(Level::Low)
    }

    /// Inverts the output level.
    pub fn toggle(&mut self) {
        let bit = self.pin.bit();
        critical_section::with(|_| pac::GPIO.swporta_dr().modify(|v| *v ^= bit));
    }

    /// Whether the pin reads high.
    pub fn is_high(&self) -> bool {
        pac::GPIO.ext_porta().read() & self.pin.bit() != 0
    }

    /// Whether the pin reads low.
    pub fn is_low(&self) -> bool {
        !self.is_high()
    }

    /// Whether the output level is set high.
    pub fn is_set_high(&self) -> bool {
        pac::GPIO.swporta_dr().read() & self.pin.bit() != 0
    }
}

impl Drop for Flex<'_> {
    fn drop(&mut self) {
        self.set_as_input(Pull::None);
    }
}

/// GPIO input.
pub struct Input<'d>(Flex<'d>);

impl<'d> Input<'d> {
    /// Takes the pin as an input with `pull`.
    pub fn new(pin: Peri<'d, impl Pin>, pull: Pull) -> Self {
        let mut f = Flex::new(pin);
        f.set_as_input(pull);
        Self(f)
    }

    /// Whether the pin reads high.
    pub fn is_high(&self) -> bool {
        self.0.is_high()
    }

    /// Whether the pin reads low.
    pub fn is_low(&self) -> bool {
        self.0.is_low()
    }

    /// The input level.
    pub fn get_level(&self) -> Level {
        self.is_high().into()
    }
}

/// GPIO push-pull output.
pub struct Output<'d>(Flex<'d>);

impl<'d> Output<'d> {
    /// Takes the pin as a push-pull output, starting at `initial`.
    pub fn new(pin: Peri<'d, impl Pin>, initial: Level) -> Self {
        let mut f = Flex::new(pin);
        f.set_level(initial);
        f.set_as_output();
        Self(f)
    }

    /// Sets the output level.
    pub fn set_level(&mut self, level: Level) {
        self.0.set_level(level)
    }

    /// Sets the output high.
    pub fn set_high(&mut self) {
        self.0.set_high()
    }

    /// Sets the output low.
    pub fn set_low(&mut self) {
        self.0.set_low()
    }

    /// Inverts the output level.
    pub fn toggle(&mut self) {
        self.0.toggle()
    }

    /// Whether the output level is set high.
    pub fn is_set_high(&self) -> bool {
        self.0.is_set_high()
    }
}

// ---- embedded-hal ----

impl embedded_hal::digital::ErrorType for Input<'_> {
    type Error = Infallible;
}

impl embedded_hal::digital::InputPin for Input<'_> {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        Ok(Input::is_high(self))
    }
    fn is_low(&mut self) -> Result<bool, Infallible> {
        Ok(Input::is_low(self))
    }
}

impl embedded_hal::digital::ErrorType for Output<'_> {
    type Error = Infallible;
}

impl embedded_hal::digital::OutputPin for Output<'_> {
    fn set_high(&mut self) -> Result<(), Infallible> {
        Output::set_high(self);
        Ok(())
    }
    fn set_low(&mut self) -> Result<(), Infallible> {
        Output::set_low(self);
        Ok(())
    }
}

impl embedded_hal::digital::StatefulOutputPin for Output<'_> {
    fn is_set_high(&mut self) -> Result<bool, Infallible> {
        Ok(Output::is_set_high(self))
    }
    fn is_set_low(&mut self) -> Result<bool, Infallible> {
        Ok(!Output::is_set_high(self))
    }
}

// ---- interrupts ----

const PIN_COUNT: usize = 23;

static WAKERS: [embassy_sync::waitqueue::AtomicWaker; PIN_COUNT] =
    [const { embassy_sync::waitqueue::AtomicWaker::new() }; PIN_COUNT];

/// GPIO interrupt: disables each fired pin's interrupt (that marks the wait
/// done) and wakes its task. Owned by the HAL like the time driver's TIMER5.
#[unsafe(no_mangle)]
extern "C" fn GPIO() {
    let st = critical_section::with(|_| {
        let st = pac::GPIO.int_status().read();
        pac::GPIO.inten().modify(|v| *v &= !st);
        pac::GPIO.porta_eoi().write_value(st);
        st
    });
    for (i, w) in WAKERS.iter().enumerate() {
        if st & (1 << i) != 0 {
            w.wake();
        }
    }
}

pub(crate) fn init() {
    use crate::interrupt::InterruptExt;
    pac::GPIO.inten().write_value(0);
    pac::GPIO.intmask().write_value(0);
    pac::GPIO.porta_eoi().write_value(!0);
    let irq = crate::interrupt::Interrupt::GPIO;
    irq.set_priority(crate::interrupt::Priority::P3);
    irq.unpend();
    unsafe { irq.enable() };
}

#[derive(Clone, Copy)]
enum Trigger {
    High,
    Low,
    Rising,
    Falling,
}

/// Arms `trigger` on the pin and completes when it fires.
struct InputFuture<'a> {
    pin: &'a AnyPin,
}

impl<'a> InputFuture<'a> {
    fn new(pin: &'a AnyPin, trigger: Trigger) -> Self {
        let bit = pin.bit();
        critical_section::with(|_| {
            let g = pac::GPIO;
            g.inten().modify(|v| *v &= !bit);
            let edge = matches!(trigger, Trigger::Rising | Trigger::Falling);
            let active_high = matches!(trigger, Trigger::High | Trigger::Rising);
            g.inttype_level().modify(|v| if edge { *v |= bit } else { *v &= !bit });
            g.int_polarity()
                .modify(|v| if active_high { *v |= bit } else { *v &= !bit });
            g.porta_eoi().write_value(bit);
            g.inten().modify(|v| *v |= bit);
        });
        Self { pin }
    }
}

impl Drop for InputFuture<'_> {
    fn drop(&mut self) {
        let bit = self.pin.bit();
        critical_section::with(|_| pac::GPIO.inten().modify(|v| *v &= !bit));
    }
}

impl core::future::Future for InputFuture<'_> {
    type Output = ();

    fn poll(self: core::pin::Pin<&mut Self>, cx: &mut core::task::Context<'_>) -> core::task::Poll<()> {
        WAKERS[usize::from(self.pin.pin())].register(cx.waker());
        if pac::GPIO.inten().read() & self.pin.bit() == 0 {
            core::task::Poll::Ready(())
        } else {
            core::task::Poll::Pending
        }
    }
}

impl Flex<'_> {
    /// Waits until the pin is high.
    pub async fn wait_for_high(&mut self) {
        InputFuture::new(&self.pin, Trigger::High).await
    }

    /// Waits until the pin is low.
    pub async fn wait_for_low(&mut self) {
        InputFuture::new(&self.pin, Trigger::Low).await
    }

    /// Waits for a low-to-high transition.
    pub async fn wait_for_rising_edge(&mut self) {
        InputFuture::new(&self.pin, Trigger::Rising).await
    }

    /// Waits for a high-to-low transition.
    pub async fn wait_for_falling_edge(&mut self) {
        InputFuture::new(&self.pin, Trigger::Falling).await
    }

    /// Waits for either transition. The controller has no both-edges mode,
    /// so this arms the edge opposite to the current level.
    pub async fn wait_for_any_edge(&mut self) {
        if self.is_high() {
            self.wait_for_falling_edge().await
        } else {
            self.wait_for_rising_edge().await
        }
    }
}

impl Input<'_> {
    /// Waits until the pin is high.
    pub async fn wait_for_high(&mut self) {
        self.0.wait_for_high().await
    }

    /// Waits until the pin is low.
    pub async fn wait_for_low(&mut self) {
        self.0.wait_for_low().await
    }

    /// Waits for a low-to-high transition.
    pub async fn wait_for_rising_edge(&mut self) {
        self.0.wait_for_rising_edge().await
    }

    /// Waits for a high-to-low transition.
    pub async fn wait_for_falling_edge(&mut self) {
        self.0.wait_for_falling_edge().await
    }

    /// Waits for either transition (see [`Flex::wait_for_any_edge`]).
    pub async fn wait_for_any_edge(&mut self) {
        self.0.wait_for_any_edge().await
    }
}

impl embedded_hal_async::digital::Wait for Input<'_> {
    async fn wait_for_high(&mut self) -> Result<(), Infallible> {
        Input::wait_for_high(self).await;
        Ok(())
    }
    async fn wait_for_low(&mut self) -> Result<(), Infallible> {
        Input::wait_for_low(self).await;
        Ok(())
    }
    async fn wait_for_rising_edge(&mut self) -> Result<(), Infallible> {
        Input::wait_for_rising_edge(self).await;
        Ok(())
    }
    async fn wait_for_falling_edge(&mut self) -> Result<(), Infallible> {
        Input::wait_for_falling_edge(self).await;
        Ok(())
    }
    async fn wait_for_any_edge(&mut self) -> Result<(), Infallible> {
        Input::wait_for_any_edge(self).await;
        Ok(())
    }
}
