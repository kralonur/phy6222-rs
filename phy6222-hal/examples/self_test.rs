//! All-in-one on-device hardware bring-up self-test (no external jumpers or
//! sensors required).
//!
//! Prints a structured `[PASS]` / `[FAIL]` / `[INFO]` report on UART0
//! (`P9` TX, `P10` RX, 115200 8N1) covering:
//! 1. Clocks (`HCLK`/`PCLK`), reset reason, factory MAC/XTAL trim, AON retained regs
//! 2. RTC + Embassy time + `TIM6` `AsyncTimer`
//! 3. Hardware AES-128 (FIPS-197 known-answer vector)
//! 4. Hardware RNG jitter entropy
//! 5. 4-channel concurrent async DMA (`ch0`..`ch3` via `join4`)
//! 6. ADC internal VDD measurement
//! 7. PWM channel setup & duty cycle
//! 8. SPI NOR Flash + `ble::bond::BondStore` (with XIP cache flush under `--features xip`)
//! 9. Async BLE 1M advertising burst across channels 37/38/39 (`PHY6222-TEST`)
//!
//! After printing the summary, `P0` blinks fast (200 ms) if every check passed
//! or slow (1000 ms) if any check failed, while continuing to beacon over BLE.
//!
//! Build & flash (SRAM or XIP):
//! ```sh
//! cargo build --release --example self_test --features rom-boot
//! # or with XIP flash execution:
//! cargo build --release --example self_test --features xip
//! python3 tools/phy6222_flash.py flash \
//!     target/thumbv6m-none-eabi/release/examples/self_test --port /dev/ttyUSB0 --reset
//! ```
#![no_std]
#![no_main]

use core::fmt::Write as _;
use embassy_executor::Spawner;
use embassy_futures::join::join4;
use embassy_time::Timer;
use embedded_hal::pwm::SetDutyCycle;
use embedded_io_async::Write as _;
use phy6222_hal::adc::{self, Adc};
use phy6222_hal::aes::Aes;
use phy6222_hal::ble::bond::{BondRecord, BondStore};
use phy6222_hal::ble::{self, AdvPdu, BleRadio};
use phy6222_hal::dma::{self, Dma};
use phy6222_hal::flash::Flash;
use phy6222_hal::gpio::{Level, Output};
use phy6222_hal::power::{self, RetainedSlot};
use phy6222_hal::pwm::{self, Pwm};
use phy6222_hal::rng::Rng;
use phy6222_hal::rtc::{Rtc, elapsed_ticks};
use phy6222_hal::timer::{self, AsyncTimer};
use phy6222_hal::uart::{self, BufferedUart};
use phy6222_hal::{bind_interrupts, peripherals, sys};
use static_cell::ConstStaticCell;

bind_interrupts!(struct Irqs {
    UART0 => uart::InterruptHandler<peripherals::UART0>;
    DMAC => dma::InterruptHandler;
    TIM6 => timer::InterruptHandler;
    ADCC => adc::InterruptHandler;
    BB => ble::InterruptHandler;
});

static UART_RX: ConstStaticCell<[u8; 64]> = ConstStaticCell::new([0; 64]);

/// Top two 4 KB sectors of the 512 KB SPI NOR flash used for the BondStore test.
const TEST_BOND_SECTOR_A: u32 = 0x07_E000;
const TEST_BOND_SECTOR_B: u32 = 0x07_F000;

struct LineBuf {
    buf: [u8; 160],
    len: usize,
}

impl LineBuf {
    const fn new() -> Self {
        Self { buf: [0; 160], len: 0 }
    }

    fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

impl core::fmt::Write for LineBuf {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let rem = self.buf.len().saturating_sub(self.len);
        let n = s.len().min(rem);
        self.buf[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

macro_rules! uprintln {
    ($uart:expr, $($arg:tt)*) => {{
        let mut line = LineBuf::new();
        let _ = core::writeln!(line, $($arg)*);
        let _ = $uart.write_all(line.as_bytes()).await;
    }};
}

#[embassy_executor::main(entry = "phy6222_hal::entry")]
async fn main(_spawner: Spawner) {
    let mut cfg = phy6222_hal::config::Config::default();
    cfg.sys_clk = phy6222_hal::config::SysClk::Dll48M;
    let p = phy6222_hal::init(cfg);

    let mut led = Output::new(p.P0, Level::Low);
    let mut ucfg = uart::Config::default();
    ucfg.baudrate = 115_200;
    let mut uart = BufferedUart::new(p.UART0, Irqs, p.P9, p.P10, UART_RX.take(), ucfg);

    uprintln!(uart, "\r\n=== PHY6222-HAL Hardware Self-Test ===");
    uprintln!(
        uart,
        "[INFO] HCLK={} Hz, PCLK={} Hz, reset={:?}",
        sys::hclk_hz(),
        sys::pclk_hz(),
        power::reset_reason()
    );
    if let Some(mac) = sys::factory_mac() {
        uprintln!(
            uart,
            "[INFO] Factory MAC: {:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
            mac[5],
            mac[4],
            mac[3],
            mac[2],
            mac[1],
            mac[0]
        );
    } else {
        uprintln!(uart, "[INFO] Factory MAC: not programmed");
    }
    uprintln!(uart, "[INFO] Factory XTAL cap: {:?}", sys::factory_xtal_cap());

    let mut passed = 0u32;
    let mut failed = 0u32;

    macro_rules! check {
        ($name:expr, $ok:expr) => {{
            if $ok {
                passed += 1;
                uprintln!(uart, "[PASS] {}", $name);
            } else {
                failed += 1;
                uprintln!(uart, "[FAIL] {}", $name);
            }
        }};
    }

    // 1. AON retained scratchpad roundtrip
    let saved_slot = power::retained_read(RetainedSlot::Slot0);
    power::retained_write(RetainedSlot::Slot0, 0xA55A_1234);
    let ret_ok = power::retained_read(RetainedSlot::Slot0) == 0xA55A_1234;
    power::retained_write(RetainedSlot::Slot0, saved_slot);
    check!("AON retained scratchpad R/W", ret_ok);

    // 2. RTC + Embassy time + TIM6 AsyncTimer
    let rtc = Rtc::new(p.RTC);
    let mut tim6 = AsyncTimer::new(p.TIM6, Irqs);
    let rtc_t0 = rtc.count();
    let tim6_ok = tim6.delay_us(20_000).await.is_ok();
    Timer::after_millis(30).await;
    let rtc_dt = elapsed_ticks(rtc_t0, rtc.count());
    check!("RTC + Embassy time + TIM6 AsyncTimer", tim6_ok && rtc_dt > 500);

    // 3. Hardware AES-128 FIPS-197 known-answer test
    let mut aes = Aes::new(p.AES);
    let key: [u8; 16] = core::array::from_fn(|i| i as u8);
    let input: [u8; 16] = core::array::from_fn(|i| i as u8 * 0x11);
    let ct = aes.encrypt_block(&key, &input);
    let expected = [
        0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b, 0x04, 0x30, 0xd8, 0xcd, 0xb7, 0x80, 0x70, 0xb4, 0xc5, 0x5a,
    ];
    check!("AES-128 hardware FIPS-197 vector", ct == expected);

    // 4. Hardware RNG jitter entropy
    let mut rng = Rng::new(p.RNG);
    let mut ent = [0u8; 16];
    rng.fill_bytes(&mut ent);
    let rng_ok = ent.iter().any(|&b| b != ent[0]);
    check!("RNG RC-jitter entropy", rng_ok);

    // 5. 4-channel concurrent async DMA (copy, copy_u32, fill, fill_u32)
    // Note: ch0 supports up to 2047 items; ch1..=ch3 support up to 31 items.
    let dma = Dma::new_async(p.DMAC, Irqs);
    let mut chs = dma.split();
    let mut dst_b = [0u8; 16];
    let src_w = [0x1122_3344u32, 0x5566_7788, 0x99AA_BBCC, 0xDDEE_FF00];
    let mut dst_w = [0u32; 4];
    let mut fill_b = [0u8; 24];
    let mut fill_w = [0u32; 8];
    let (r0, r1, r2, r3) = join4(
        chs.ch0.copy_async(&ct, &mut dst_b),
        chs.ch1.copy_u32_async(&src_w, &mut dst_w),
        chs.ch2.fill_async(0x5A, &mut fill_b),
        chs.ch3.fill_u32_async(0xCAFE_BABE, &mut fill_w),
    )
    .await;
    let dma_ok = r0.is_ok()
        && r1.is_ok()
        && r2.is_ok()
        && r3.is_ok()
        && dst_b == expected
        && dst_w == src_w
        && fill_b == [0x5A; 24]
        && fill_w == [0xCAFE_BABE; 8];
    check!("DMAC 4-channel concurrent async copy/fill", dma_ok);

    // 6. ADC internal VDD reading
    let mut adc = Adc::new(p.ADCC, Irqs);
    let mut vdd_ch = adc::Channel::new_vdd(p.P11);
    let vdd_mv = adc.read_mv(&mut vdd_ch).await;
    uprintln!(uart, "[INFO] ADC VDD = {} mV", vdd_mv);
    check!(
        "ADC VDD measurement (1800..=3800 mV)",
        (1_800..=3_800).contains(&vdd_mv)
    );

    // 7. PWM channel setup & duty cycle
    let mut pwm0 = Pwm::new(p.PWM_CH0, p.P14, pwm::Config::with_frequency(1_000));
    let pwm_ok = pwm0.set_duty_cycle_percent(25).is_ok() && pwm0.set_duty_cycle_percent(75).is_ok();
    drop(pwm0);
    check!("PWM_CH0 frequency & duty cycle", pwm_ok);

    // 8. SPI NOR Flash ID + BondStore roundtrip (also validates XIP cache flush!)
    let mut flash = Flash::new(p.FLASH);
    let jedec = flash.jedec_id();
    let uid = flash.unique_id();
    if let Ok(id) = jedec {
        uprintln!(
            uart,
            "[INFO] Flash JEDEC ID = {:02X} {:02X} {:02X}",
            id[0],
            id[1],
            id[2]
        );
    }
    if let Ok(u) = uid {
        uprintln!(
            uart,
            "[INFO] Flash RUID = {:02X}{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
            u[0],
            u[1],
            u[2],
            u[3],
            u[4],
            u[5],
            u[6],
            u[7]
        );
    }
    let id_ok = jedec.is_ok_and(|id| id != [0, 0, 0] && id != [0xFF, 0xFF, 0xFF]) && uid.is_ok();
    check!("SPI NOR Flash JEDEC ID & 64-bit RUID", id_ok);
    let bond_ok = match BondStore::open(flash, TEST_BOND_SECTOR_A, TEST_BOND_SECTOR_B) {
        Ok(mut store) => {
            let rec = BondRecord::new_lesc(1, [1, 2, 3, 4, 5, 0xC6], [0x42; 16], None, 1);
            let ok = store.clear().is_ok() && store.upsert(rec).is_ok() && store.find(1, &rec.addr) == Some(&rec);
            let flash = store.into_inner();
            if let Ok(mut store2) = BondStore::open(flash, TEST_BOND_SECTOR_A, TEST_BOND_SECTOR_B) {
                ok && store2.find(1, &rec.addr) == Some(&rec) && store2.clear().is_ok()
            } else {
                false
            }
        }
        Err(_) => false,
    };
    check!("SPI NOR Flash + BondStore persistence", bond_ok);

    // 9. Async BLE 1M advertising burst (Ch 37/38/39)
    let mut ble_radio = BleRadio::new_async(p.RADIO, Irqs, ble::Config::default());
    let mut mac = sys::factory_mac().unwrap_or([0x11, 0x22, 0x33, 0x44, 0x55, 0xC6]);
    mac[5] |= 0xC0;
    let mut pdu = AdvPdu::new_nonconn(mac, true);
    let _ = pdu.add_flags(0x06);
    let _ = pdu.add_name("PHY6222-TEST");
    let ble_ok = ble_radio.advertise_all_async(&pdu).await.is_ok();
    check!("BLE 1M async advertising TX (Ch 37/38/39)", ble_ok);

    uprintln!(uart, "=== Summary: {} passed, {} failed ===", passed, failed);

    let blink_ms = if failed == 0 { 200 } else { 1_000 };
    loop {
        led.toggle();
        let _ = ble_radio.advertise_all_async(&pdu).await;
        Timer::after_millis(blink_ms).await;
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    sys::reset()
}
