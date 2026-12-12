#![no_std]
#![no_main]

//! Pure-Rust BLE 5.0 Central + GATT Client + LESC Bonding on PHY6222/PHY6252
//! using Embassy's `trouble-host`, `phy6222_hal::ble::hci`, hardware AES-CCM,
//! and power-loss-safe flash bond persistence (`phy6222_hal::ble::bond::BondStore`),
//! executing from 512 KB SPI NOR flash via XIP (`--features ble-hci,xip`).
//!
//! Connects to a peripheral advertising the `ble_gatt` Battery + LED services,
//! pairs/bonds using BLE Secure Connections (storing the LTK across reboots in
//! the top two 4 KB flash sectors), reads Battery Level, and toggles the remote
//! LED characteristic every 5 seconds.
//!
//! Build & pack a standalone ROM-bootable XIP `.hex`:
//! ```sh
//! cargo build --release --example ble_central --features ble-hci,xip
//! python3 tools/phy6222_flash.py pack \
//!     ../target/thumbv6m-none-eabi/release/examples/ble_central -o ble_central_xip.hex
//! ```

use core::panic::PanicInfo;
use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_time::{Duration, Timer};
use phy6222_hal::aes::Aes;
use phy6222_hal::ble::bond::{BondRecord, BondStore};
use phy6222_hal::ble::hci::{PhyHciRunner, PhyHciState};
use phy6222_hal::ble::{self, Async, BleRadio};
use phy6222_hal::flash::Flash;
use phy6222_hal::gpio::{Level, Output};
use phy6222_hal::{bind_interrupts, sys};
use trouble_host::prelude::*;

bind_interrupts!(struct Irqs {
    BB => ble::InterruptHandler;
});

static HCI_STATE: PhyHciState = PhyHciState::new();

/// Target peripheral static random address (matches `ble_gatt`'s fallback MAC).
const TARGET_PEER_ADDR: [u8; 6] = [0x11, 0x22, 0x33, 0x44, 0x55, 0xC6];
/// Top two 4 KB sectors of the 512 KB SPI NOR flash reserved for `BondStore`.
const BOND_SECTOR_A: u32 = 0x07_E000;
const BOND_SECTOR_B: u32 = 0x07_F000;

/// Custom LED Service / State UUIDs matching `examples/ble_gatt.rs`.
const LED_SVC_UUID: Uuid = Uuid::new_long([
    0x01, 0x0a, 0xcf, 0x3b, 0x5e, 0x42, 0xa8, 0xb0, 0x59, 0x4c, 0x7a, 0x0f, 0x72, 0x1b, 0xc8, 0xa9,
]);
const LED_CHR_UUID: Uuid = Uuid::new_long([
    0x02, 0x0a, 0xcf, 0x3b, 0x5e, 0x42, 0xa8, 0xb0, 0x59, 0x4c, 0x7a, 0x0f, 0x72, 0x1b, 0xc8, 0xa9,
]);

#[embassy_executor::task]
async fn ble_controller_task(
    mut runner: PhyHciRunner<'static>,
    mut radio: BleRadio<'static, Async>,
    mut aes: Aes<'static>,
) -> ! {
    runner.run_with_aes(&mut radio, Some(&mut aes)).await
}

fn bond_from_record(rec: &BondRecord) -> BondInformation {
    let kind = if rec.addr_kind & 1 != 0 {
        AddrKind::RANDOM
    } else {
        AddrKind::PUBLIC
    };
    let identity = Identity {
        addr: Address::new(kind, BdAddr::new(rec.addr)),
        irk: rec.irk.and_then(IdentityResolvingKey::from_le_bytes),
    };
    let sec = match rec.security_level {
        2 => SecurityLevel::EncryptedAuthenticated,
        1 => SecurityLevel::Encrypted,
        _ => SecurityLevel::NoEncryption,
    };
    BondInformation::new(identity, LongTermKey::from_le_bytes(rec.ltk), sec, rec.is_bonded)
}

fn record_from_bond(bond: &BondInformation) -> BondRecord {
    let sec = match bond.security_level {
        SecurityLevel::EncryptedAuthenticated => 2,
        SecurityLevel::Encrypted => 1,
        SecurityLevel::NoEncryption => 0,
    };
    let mut rec = BondRecord::new_lesc(
        bond.identity.addr.kind.into_inner(),
        bond.identity.addr.addr.into_inner(),
        bond.ltk.to_le_bytes(),
        bond.identity.irk.map(|k| k.0.get().to_le_bytes()),
        sec,
    );
    rec.is_bonded = bond.is_bonded;
    rec
}

#[embassy_executor::main(entry = "phy6222_hal::entry")]
async fn main(spawner: Spawner) {
    let p = phy6222_hal::init(Default::default());
    let mut status_led = Output::new(p.P0, Level::Low);

    let mut mac = sys::factory_mac().unwrap_or([0x21, 0x22, 0x33, 0x44, 0x55, 0xD6]);
    mac[5] |= 0xC0; // Static random address

    let radio = BleRadio::new_async(p.RADIO, Irqs, ble::Config::default());
    let aes = Aes::new(p.AES);
    let (transport, phy_runner) = HCI_STATE.split(mac);
    spawner.spawn(ble_controller_task(phy_runner, radio, aes).unwrap());

    let mut bond_store = BondStore::open(Flash::new(p.FLASH), BOND_SECTOR_A, BOND_SECTOR_B).ok();

    let controller: ExternalController<_, 4> = ExternalController::new(transport);
    let mut resources: HostResources<DefaultPacketPool, 1, 2, 1, 8> = HostResources::new();
    let stack = trouble_host::new(controller, &mut resources)
        .set_random_address(Address::random(mac))
        .set_io_capabilities(IoCapabilities::NoInputNoOutput)
        .build();

    // Reload any previously persisted peer bonds from SPI NOR flash.
    if let Some(store) = bond_store.as_ref() {
        for rec in store.iter() {
            let _ = stack.add_bond_information(bond_from_record(rec));
        }
    }

    let mut runner = stack.runner();
    let mut central = stack.central();
    let target = [Address::random(TARGET_PEER_ADDR)];

    let client_loop = async {
        let mut remote_led_on = false;
        loop {
            let cfg = ConnectConfig {
                connect_params: Default::default(),
                scan_config: ScanConfig {
                    filter_accept_list: &target,
                    ..Default::default()
                },
            };

            let Ok(conn) = central.connect(&cfg).await else {
                Timer::after(Duration::from_secs(1)).await;
                continue;
            };

            // Pair/bond on first connect, or re-encrypt immediately using stored LTK.
            let _ = conn.set_bondable(true);
            let _ = conn.request_security();
            loop {
                match conn.next().await {
                    ConnectionEvent::PairingComplete { bond, .. } => {
                        if let (Some(bond), Some(store)) = (bond, bond_store.as_mut()) {
                            let _ = store.upsert(record_from_bond(&bond));
                        }
                        break;
                    }
                    ConnectionEvent::Encrypted { .. } => break,
                    ConnectionEvent::Disconnected { .. } | ConnectionEvent::PairingFailed(_) => break,
                    _ => {}
                }
            }

            if !conn.is_connected() {
                status_led.set_low();
                Timer::after(Duration::from_secs(1)).await;
                continue;
            }
            status_led.set_high();

            let Ok(client) = GattClient::<_, _, 4>::new(&stack, &conn).await else {
                Timer::after(Duration::from_secs(1)).await;
                continue;
            };

            let _ = join(client.task(), async {
                let Ok(bat_svcs) = client.services_by_uuid(&Uuid::new_short(0x180F)).await else {
                    return;
                };
                if let Some(svc) = bat_svcs.first()
                    && let Ok(chr) = client.characteristic_by_uuid::<u8>(svc, &Uuid::new_short(0x2A19)).await
                {
                    let mut buf = [0u8; 4];
                    let _ = client.read_characteristic(&chr, &mut buf).await;
                }

                let Ok(led_svcs) = client.services_by_uuid(&LED_SVC_UUID).await else {
                    return;
                };
                if let Some(svc) = led_svcs.first()
                    && let Ok(chr) = client.characteristic_by_uuid::<u8>(svc, &LED_CHR_UUID).await
                {
                    loop {
                        remote_led_on = !remote_led_on;
                        if client
                            .write_characteristic(&chr, &[u8::from(remote_led_on)])
                            .await
                            .is_err()
                        {
                            break;
                        }
                        Timer::after(Duration::from_secs(5)).await;
                    }
                }
            })
            .await;

            status_led.set_low();
            Timer::after(Duration::from_secs(1)).await;
        }
    };

    let _ = join(runner.run(), client_loop).await;
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    sys::reset()
}
