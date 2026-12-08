//! Tour of the drivers: async button, PWM fade, ADC supply voltage, I2C and
//! SPI transfers, hardware entropy and the watchdog. Pins are arbitrary;
//! adjust them to your board.
#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_time::Timer;
use embedded_hal_async::spi::SpiBus;
use phy6222_hal::adc::{self, Adc, Channel};
use phy6222_hal::gpio::{Input, Level, Output, Pull};
use phy6222_hal::i2c::{self, I2c};
use phy6222_hal::pwm::{self, Pwm};
use phy6222_hal::rng::Rng;
use phy6222_hal::spi::{self, Spi};
use phy6222_hal::timer::{self, AsyncTimer};
use phy6222_hal::wdt::{Timeout, Watchdog};
use phy6222_hal::{bind_interrupts, peripherals};

bind_interrupts!(struct Irqs {
    ADCC => adc::InterruptHandler;
    I2C0 => i2c::InterruptHandler<peripherals::I2C0>;
    SPI0 => spi::InterruptHandler<peripherals::SPI0>;
    TIM6 => timer::InterruptHandler;
});

#[embassy_executor::task]
async fn button(mut btn: Input<'static>, mut led: Output<'static>) {
    loop {
        btn.wait_for_falling_edge().await;
        led.toggle();
    }
}

#[embassy_executor::main(entry = "phy6222_hal::entry")]
async fn main(spawner: Spawner) {
    let p = phy6222_hal::init(Default::default());
    let wdt = Watchdog::start(p.WDT, Timeout::S8);

    let btn = Input::new(p.P2, Pull::Up);
    let led = Output::new(p.P3, Level::Low);
    spawner.spawn(button(btn, led).unwrap());

    let mut seed = [0u8; 16];
    Rng::new(p.RNG).fill_bytes(&mut seed);

    let mut i2c = I2c::new_async(p.I2C0, Irqs, p.P26, p.P27, i2c::Config::default());
    let mut id = [0u8; 2];
    let _ = i2c.write_read(0x40, &[0xFE], &mut id).await;

    let mut spi = Spi::new_async(p.SPI0, Irqs, p.P31, p.P32, p.P33, spi::Config::default());
    let mut cs = Output::new(p.P34, Level::High);
    let mut jedec = [0x9F, 0, 0, 0];
    cs.set_low();
    if spi.transfer_in_place(&mut jedec).await.is_ok() {
        let _ = spi.flush().await;
    }
    cs.set_high();

    let mut adc = Adc::new(p.ADCC, Irqs);
    let mut vdd = Channel::new_vdd(p.P11);
    let mut tim6 = AsyncTimer::new(p.TIM6, Irqs);
    let _ = tim6.delay_us(250).await;

    let mut fade = Pwm::new(p.PWM_CH0, p.P0, pwm::Config::with_frequency(1000));
    let mut duty = 0u8;
    loop {
        fade.set_duty_percent(duty);
        duty = (duty + 5) % 105;
        if duty == 0 {
            let _mv = adc.read_mv(&mut vdd).await;
        }
        wdt.feed();
        Timer::after_millis(50).await;
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    phy6222_hal::sys::reset()
}
