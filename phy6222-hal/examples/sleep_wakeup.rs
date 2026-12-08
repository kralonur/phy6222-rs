//! Battery-powered BLE 1M sensor template with AON sleep and RTC/GPIO wake.
//!
//! On each wake:
//! 1. Decodes `power::reset_reason()` and increments a retained boot counter.
//! 2. Samples VDD with the calibrated SAR ADC.
//! 3. Broadcasts a BTHome v2 packet asynchronously on BLE channels 37/38/39.
//! 4. Performs a brief passive scan window and parses any received AD structures.
//! 5. Puts the SPI flash into deep power-down and sleeps for 10 s (or P2 button).
//!
//! Build for stock PHY6222 ROM boot with:
//!   cargo build --release --example sleep_wakeup --features rom-boot
#![no_std]
#![no_main]

use embassy_executor::Spawner;
use phy6222_hal::adc::{self, Adc, Channel};
use phy6222_hal::ble::{self, AdvChannel, AdvPdu, BleRadio};
use phy6222_hal::power::{self, ResetReason, RetainedSlot, WakeupPin, WakeupPolarity};
use phy6222_hal::{bind_interrupts, rtc, sys};

bind_interrupts!(struct Irqs {
    ADCC => adc::InterruptHandler;
    BB => ble::InterruptHandler;
});

#[embassy_executor::main(entry = "phy6222_hal::entry")]
async fn main(_spawner: Spawner) {
    let p = phy6222_hal::init(Default::default());

    let boot_count = match power::reset_reason() {
        ResetReason::ColdBoot => 0,
        _ => power::retained_read(RetainedSlot::Slot0).wrapping_add(1),
    };
    power::retained_write(RetainedSlot::Slot0, boot_count);

    let mut adc = Adc::new(p.ADCC, Irqs);
    let mut vdd = Channel::new_vdd(p.P11);
    let vdd_mv = adc.read_mv(&mut vdd).await;

    let (addr, random) = match sys::factory_mac() {
        Some(mac) => (mac, false),
        None => ([0x11, 0x22, 0x33, 0x44, 0x55, 0xC6], true),
    };
    let mut pdu = AdvPdu::new_nonconn(addr, random);
    let _ = pdu.add_flags(0x06);
    let _ = pdu.add_name("PHY-LP");
    // BTHome v2 (0xFCD2): unencrypted (0x40), packet id (0x00, u8), voltage (0x0C, u16 LE mV)
    let v = vdd_mv.to_le_bytes();
    let _ = pdu.add_service_data_16(0xFCD2, &[0x40, 0x00, boot_count as u8, 0x0C, v[0], v[1]]);

    let mut ble = BleRadio::new_async(p.RADIO, Irqs, ble::Config::default());
    let _ = ble.advertise_all_async(&pdu).await;

    // Brief 5 ms passive scan window on ch 37, inspecting any BTHome/named beacon.
    if let Some(pkt) = ble.scan_once_async(AdvChannel::Ch37, 5_000).await {
        let _name = pkt.local_name();
        let _bthome = pkt.service_data_16(0xFCD2);
    }
    drop(ble);

    let wake = [WakeupPin::new(p.P2, WakeupPolarity::Falling)];
    power::flash_deep_sleep();
    power::sleep_rtc_reset(10 * rtc::TICK_HZ, &wake);
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    phy6222_hal::sys::reset()
}
