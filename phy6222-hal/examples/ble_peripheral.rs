//! Connectable BLE 1M peripheral example.
//!
//! - Default build (`cargo build --release --example ble_peripheral`):
//!   advertises `ADV_IND` + `SCAN_RSP`, accepts a central's `CONNECT_IND`, and
//!   runs the pure-Rust hardware `RTLP` connection loop (`ble::conn::PeripheralConn`).
//! - HCI build (`cargo build --release --example ble_peripheral --features ble-hci,xip`):
//!   spawns `ble::hci::PhyHciRunner` and drives it through `bt-hci`'s
//!   `ExternalController<PhyHciTransport, 4>` (the exact controller boundary
//!   used by `trouble-host`).
#![no_std]
#![no_main]

use embassy_executor::Spawner;
use phy6222_hal::{bind_interrupts, ble, gpio, sys};

bind_interrupts!(struct Irqs {
    BB => ble::InterruptHandler;
});

#[cfg(not(feature = "ble-hci"))]
#[embassy_executor::main(entry = "phy6222_hal::entry")]
async fn main(_spawner: Spawner) {
    let p = phy6222_hal::init(Default::default());
    let mut led = gpio::Output::new(p.P0, gpio::Level::Low);
    let mut radio = ble::BleRadio::new_async(p.RADIO, Irqs, ble::Config::default());

    let addr = sys::factory_mac().unwrap_or([0x22, 0x62, 0x00, 0x01, 0x02, 0xC6]);
    let mut adv = ble::AdvPdu::new_connectable(addr, true);
    adv.set_ch_sel_2(true);
    let _ = adv.add_flags(0x06);
    let _ = adv.add_name("PHY6222-BLE");

    let mut scan_rsp = ble::AdvPdu::new_scan_rsp(addr, true);
    let _ = scan_rsp.add_manufacturer_data(0xFFFF, b"RUST");

    loop {
        for ch in ble::AdvChannel::ALL {
            if let Ok(ble::AdvEvent::ConnectInd { ind, rx_time_us, .. }) =
                radio.advertise_scannable_async(ch, &adv, Some(&scan_rsp)).await
                && let Ok(mut conn) = ble::conn::PeripheralConn::new(&ind, rx_time_us)
            {
                led.set_high();
                while let Ok(ev) = conn.run_event(&mut radio).await {
                    // Echo any received ACL L2CAP fragments back when space permits.
                    for pdu in ev.rx_acl() {
                        let _ = conn.queue_acl(pdu.llid, pdu.payload());
                    }
                }
                led.set_low();
                break;
            }
        }
        embassy_time::Timer::after_millis(100).await;
    }
}

#[cfg(feature = "ble-hci")]
mod hci_app {
    use super::*;
    use bt_hci::cmd::controller_baseband::Reset;
    use bt_hci::cmd::info::ReadBdAddr;
    use bt_hci::cmd::le::{LeReadBufferSize, LeSetAdvData, LeSetAdvEnable, LeSetAdvParams};
    use bt_hci::controller::{Controller, ControllerCmdSync, ExternalController};
    use bt_hci::param::{AddrKind, AdvChannelMap, AdvFilterPolicy, AdvKind, BdAddr, Duration as HciDuration};
    use phy6222_hal::ble::hci::{PhyHciRunner, PhyHciState, PhyHciTransport};
    use static_cell::StaticCell;

    pub static HCI_STATE: PhyHciState = PhyHciState::new();
    static CTRL: StaticCell<ExternalController<PhyHciTransport<'static>, 4>> = StaticCell::new();

    #[embassy_executor::task]
    pub async fn radio_task(mut runner: PhyHciRunner<'static>, mut radio: ble::BleRadio<'static, ble::Async>) {
        runner.run(&mut radio).await;
    }

    #[embassy_executor::task]
    pub async fn hci_rx_task(ctrl: &'static ExternalController<PhyHciTransport<'static>, 4>) {
        let mut buf = ctrl.alloc_buf().expect("alloc hci buf");
        loop {
            let _ = ctrl.read(&mut buf).await;
        }
    }

    pub async fn run_host(spawner: Spawner) {
        let p = phy6222_hal::init(Default::default());
        let mut led = gpio::Output::new(p.P0, gpio::Level::Low);
        let radio = ble::BleRadio::new_async(p.RADIO, Irqs, ble::Config::default());
        let addr = sys::factory_mac().unwrap_or([0x22, 0x62, 0x00, 0x01, 0x02, 0xC6]);

        let (transport, runner) = HCI_STATE.split(addr);
        spawner.spawn(radio_task(runner, radio).expect("spawn radio_task"));

        let ctrl = CTRL.init(ExternalController::new(transport));
        spawner.spawn(hci_rx_task(ctrl).expect("spawn hci_rx_task"));

        let _ = ctrl.exec(&Reset::new()).await;
        let _ = ctrl.exec(&ReadBdAddr::new()).await;
        let _ = ctrl.exec(&LeReadBufferSize::new()).await;

        let interval = HciDuration::from_millis(100);
        let _ = ctrl
            .exec(&LeSetAdvParams::new(
                interval,
                interval,
                AdvKind::AdvInd,
                AddrKind::PUBLIC,
                AddrKind::PUBLIC,
                BdAddr::default(),
                AdvChannelMap::ALL,
                AdvFilterPolicy::default(),
            ))
            .await;

        let mut adv_bytes = [0u8; 31];
        let payload = [2, 0x01, 0x06, 8, 0x09, b'P', b'H', b'Y', b'-', b'H', b'C', b'I'];
        adv_bytes[..payload.len()].copy_from_slice(&payload);
        let _ = ctrl.exec(&LeSetAdvData::new(payload.len() as u8, adv_bytes)).await;
        let _ = ctrl.exec(&LeSetAdvEnable::new(true)).await;

        loop {
            led.toggle();
            embassy_time::Timer::after_millis(500).await;
        }
    }
}

#[cfg(feature = "ble-hci")]
#[embassy_executor::main(entry = "phy6222_hal::entry")]
async fn main(spawner: Spawner) {
    hci_app::run_host(spawner).await;
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    sys::reset()
}
