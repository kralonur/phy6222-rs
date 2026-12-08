//! Pure-Rust BLE 1M BTHome v2 advertising beacon on PHY6222 (no vendor BLE stack).
//!
//! Broadcasts a counter over BLE channels 37/38/39 every 2 seconds. Build for
//! stock PHY6222 ROM boot with:
//!   cargo build --release --example ble_beacon --features rom-boot
#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_time::Timer;
use phy6222_hal::ble::{AdvPdu, BleRadio, Config};
use phy6222_hal::sys;

#[embassy_executor::main(entry = "phy6222_hal::entry")]
async fn main(_spawner: Spawner) {
    let p = phy6222_hal::init(Default::default());
    let mut ble = BleRadio::new(p.RADIO, Config::default());

    // Prefer factory MAC if present, otherwise use a static random address.
    let (addr, random) = match sys::factory_mac() {
        Some(mac) => (mac, false),
        None => ([0x11, 0x22, 0x33, 0x44, 0x55, 0xC6], true),
    };

    let mut packet_id: u8 = 0;
    loop {
        let mut pdu = AdvPdu::new_nonconn(addr, random);
        let _ = pdu.add_flags(0x06);
        let _ = pdu.add_name("PHY6222");
        // BTHome v2 (0xFCD2): unencrypted (0x40), packet id (0x00, id)
        let _ = pdu.add_service_data_16(0xFCD2, &[0x40, 0x00, packet_id]);
        let _ = ble.advertise_all(&pdu);

        packet_id = packet_id.wrapping_add(1);
        Timer::after_secs(2).await;
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    phy6222_hal::sys::reset()
}
