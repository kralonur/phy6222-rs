//! On-device smoke test without external buses. P0 toggles after each pass;
//! a failed check resets the chip. Adjust the LED pin for your board.
#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_time::Timer;
use phy6222_hal::aes::Aes;
use phy6222_hal::dma::Dma;
use phy6222_hal::gpio::{Level, Output};
use phy6222_hal::rtc::{Rtc, elapsed_ticks};
use phy6222_hal::timer::{Mode, Timer as HardwareTimer};

#[embassy_executor::main(entry = "phy6222_hal::entry")]
async fn main(_spawner: Spawner) {
    let p = phy6222_hal::init(Default::default());
    let mut led = Output::new(p.P0, Level::Low);
    let mut aes = Aes::new(p.AES);
    let mut dma = Dma::new(p.DMAC);
    let mut timer = HardwareTimer::new(p.TIM6);
    let rtc = Rtc::new(p.RTC);
    loop {
        let start = rtc.count();
        timer.start(100_000, Mode::OneShot).unwrap();
        // FIPS 197 AES-128 example. Copy a runtime result so both DMA buffers are in SRAM.
        let key = core::array::from_fn(|i| i as u8);
        let input = core::array::from_fn(|i| i as u8 * 0x11);
        let ciphertext = aes.encrypt_block(&key, &input);
        let mut copy = [0; 16];
        dma.fill(0xA5, &mut copy).unwrap();
        assert_eq!(copy, [0xA5; 16]);
        dma.copy(&ciphertext, &mut copy).unwrap();
        let mut words = [0u32; 4];
        dma.fill_u32(0xDEAD_BEEF, &mut words).unwrap();
        assert_eq!(words, [0xDEAD_BEEF; 4]);
        let mut words_copy = [0u32; 4];
        dma.copy_u32(&words, &mut words_copy).unwrap();
        assert_eq!(words_copy, words);
        assert_eq!(
            copy,
            [
                0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b, 0x04, 0x30, 0xd8, 0xcd, 0xb7, 0x80, 0x70, 0xb4, 0xc5, 0x5a,
            ]
        );
        Timer::after_millis(500).await;
        assert!(elapsed_ticks(start, rtc.count()) > 0);
        assert!(timer.poll_expired());
        assert!(!timer.poll_expired());
        led.toggle();
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    phy6222_hal::sys::reset()
}
