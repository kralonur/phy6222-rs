//! Embassy HAL for the Phyplus PHY6222/PHY6252 (Cortex-M0, 2.4 GHz
//! BLE/802.15.4), on [`phy6222-pac`](pac) and the chip's mask ROM; no vendor
//! C SDK.
//!
//! Structured like `embassy-nrf`/`embassy-rp`: [`init`] returns the
//! [`Peripherals`] singletons, drivers take them as [`Peri`], and interrupts
//! are bound at compile time with [`bind_interrupts!`].
//!
//! The image runs from SRAM after a bootloader copies it there (see
//! `link.x`). The ROM owns the vector table and dispatches interrupts through
//! a RAM jump table; [`init`] fills it from the PAC's interrupt table, so
//! bound handlers work as on any Cortex-M.
//!
//! ```ignore
//! bind_interrupts!(struct Irqs {
//!     UART0 => uart::InterruptHandler<peripherals::UART0>;
//! });
//!
//! #[embassy_executor::main(entry = "phy6222_hal::entry")]
//! async fn main(_spawner: Spawner) {
//!     let p = phy6222_hal::init(Default::default());
//!     static RX_BUF: static_cell::ConstStaticCell<[u8; 64]> =
//!         static_cell::ConstStaticCell::new([0; 64]);
//!     let uart = BufferedUart::new(p.UART0, Irqs, p.P9, p.P10, RX_BUF.take(), Default::default());
//! }
//! ```
#![no_std]
#![warn(missing_docs)]

pub use phy6222_pac as pac;

pub mod adc;
pub mod aes;
pub mod dma;
pub mod flash;
pub mod gpio;
pub mod i2c;
pub mod pwm;
pub mod radio;
pub mod rng;
mod rom;
pub mod rtc;
pub mod spi;
pub mod sys;
#[cfg(feature = "time-driver")]
mod time_driver;
pub mod timer;
pub mod uart;
pub mod wdt;

pub use cortex_m_rt_macros::entry;
pub use embassy_hal_internal::{Peri, PeripheralType};

embassy_hal_internal::interrupt_mod!(
    BB, KSCAN, RTC, WDT, UART0, I2C0, I2C1, SPI0, SPI1, GPIO, UART1, SPIF, DMAC, TIM1, TIM2, TIM3, TIM4, TIM5, TIM6,
    AES, ADCC, QDEC, RNG,
);

embassy_hal_internal::peripherals! {
    RADIO,
    FLASH,
    AES,
    DMAC,
    RTC,
    TIM6,
    UART0,
    UART1,
    I2C0,
    I2C1,
    SPI0,
    SPI1,
    PWM_CH0,
    PWM_CH1,
    PWM_CH2,
    PWM_CH3,
    PWM_CH4,
    PWM_CH5,
    ADCC,
    WDT,
    RNG,
    P0, P1, P2, P3, P7, P9, P10, P11, P14, P15, P16, P17, P18, P20,
    P23, P24, P25, P26, P27, P31, P32, P33, P34,
}

gpio::impl_pins! {
    P0 => 0, P1 => 1, P2 => 2, P3 => 3, P7 => 4, P9 => 5, P10 => 6, P11 => 7, P14 => 8,
    P15 => 9, P16 => 10, P17 => 11, P18 => 12, P20 => 13, P23 => 14, P24 => 15, P25 => 16,
    P26 => 17, P27 => 18, P31 => 19, P32 => 20, P33 => 21, P34 => 22,
}

uart::impl_instance!(UART0, UART0, set_uart0, UART0_TX, UART0_RX);
i2c::impl_instance!(I2C0, set_i2c0, I2C0_SCL, I2C0_SDA);
i2c::impl_instance!(I2C1, set_i2c1, I2C1_SCL, I2C1_SDA);
spi::impl_instance!(SPI0, set_spi0, 0, SPI0_SCK, SPI0_TX, SPI0_RX);
spi::impl_instance!(SPI1, set_spi1, 1, SPI1_SCK, SPI1_TX, SPI1_RX);
pwm::impl_channel!(PWM_CH0, 0);
pwm::impl_channel!(PWM_CH1, 1);
pwm::impl_channel!(PWM_CH2, 2);
pwm::impl_channel!(PWM_CH3, 3);
pwm::impl_channel!(PWM_CH4, 4);
pwm::impl_channel!(PWM_CH5, 5);
uart::impl_instance!(UART1, UART1, set_uart1, UART1_TX, UART1_RX);

/// Binds interrupts to handlers: defines the handler symbols and a unit
/// struct proving the bindings to drivers.
///
/// ```ignore
/// bind_interrupts!(struct Irqs {
///     BB => radio::InterruptHandler;
///     UART0 => uart::InterruptHandler<peripherals::UART0>;
/// });
/// ```
#[macro_export]
macro_rules! bind_interrupts {
    ($(#[$attr:meta])* $vis:vis struct $name:ident {
        $(
            $(#[cfg($cond_irq:meta)])?
            $irq:ident => $(
                $(#[cfg($cond_handler:meta)])?
                $handler:ty
            ),*;
        )*
    }) => {
        #[derive(Copy, Clone)]
        $(#[$attr])*
        $vis struct $name;

        $(
            #[allow(non_snake_case)]
            #[unsafe(no_mangle)]
            $(#[cfg($cond_irq)])?
            unsafe extern "C" fn $irq() {
                unsafe {
                    $(
                        $(#[cfg($cond_handler)])?
                        <$handler as $crate::interrupt::typelevel::Handler<$crate::interrupt::typelevel::$irq>>::on_interrupt();
                    )*
                }
            }

            $(#[cfg($cond_irq)])?
            $crate::bind_interrupts!(@inner
                $(
                    $(#[cfg($cond_handler)])?
                    unsafe impl $crate::interrupt::typelevel::Binding<$crate::interrupt::typelevel::$irq, $handler> for $name {}
                )*
            );
        )*
    };
    (@inner $($t:tt)*) => {
        $($t)*
    }
}

/// HAL configuration.
pub mod config {
    /// Passed to [`crate::init`].
    #[non_exhaustive]
    #[derive(Clone, Copy)]
    #[cfg_attr(not(feature = "time-driver"), derive(Default))]
    pub struct Config {
        /// Priority of the time driver interrupt (TIMER5).
        #[cfg(feature = "time-driver")]
        pub time_interrupt_priority: crate::interrupt::Priority,
    }

    #[cfg(feature = "time-driver")]
    impl Default for Config {
        fn default() -> Self {
            Self {
                time_interrupt_priority: crate::interrupt::Priority::P2,
            }
        }
    }
}

/// Brings up clocks and interrupts (and the Embassy clock with
/// `time-driver`) and returns the peripherals. Call once, first.
pub fn init(config: config::Config) -> Peripherals {
    let p = Peripherals::take();
    sys::init();
    rtc::init();
    gpio::init();
    #[cfg(feature = "time-driver")]
    time_driver::init(config.time_interrupt_priority);
    #[cfg(not(feature = "time-driver"))]
    let _ = config;
    p
}

#[cfg(target_arch = "arm")]
core::arch::global_asm!(
    ".section .app_entry, \"ax\", %progbits",
    ".align 2",
    ".globl _app_start",
    ".thumb_func",
    "_app_start:",
    "cpsid i",
    "mov r4, r0",
    "ldr r1, =_app_stack_top",
    "msr msp, r1",
    "ldr r1, =_sbss",
    "ldr r2, =_ebss",
    "movs r3, #0",
    "1:",
    "cmp r1, r2",
    "bhs 2f",
    "strb r3, [r1]",
    "adds r1, #1",
    "b 1b",
    "2:",
    "ldr r1, ={boot_info}",
    "str r4, [r1]",
    "bl main",
    "3:",
    "b 3b",
    ".pool",
    boot_info = sym sys::BOOT_INFO,
);
