#![no_std]
#![no_main]

//! Full pure-Rust BLE 5.0 GATT Server on PHY6222/PHY6252 using Embassy's
//! `trouble-host` + `phy6222_hal::ble::hci` + hardware AES-CCM, executing
//! from 512 KB SPI NOR flash via XIP (`--features ble-hci,xip`).
//!
//! Build & pack a standalone ROM-bootable XIP `.hex`:
//! ```sh
//! cargo build --release --example ble_gatt --features ble-hci,xip
//! python3 tools/phy6222_flash.py pack \
//!     ../target/thumbv6m-none-eabi/release/examples/ble_gatt -o ble_gatt_xip.hex
//! ```

use core::panic::PanicInfo;
use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_futures::select::{Either, select};
use embassy_time::Timer;
use phy6222_hal::adc::{self, Adc};
use phy6222_hal::aes::Aes;
use phy6222_hal::ble::bond::{BondRecord, BondStore};
use phy6222_hal::ble::hci::{PhyHciRunner, PhyHciState};
use phy6222_hal::ble::{self, Async, BleRadio};
use phy6222_hal::flash::Flash;
use phy6222_hal::gpio::{Level, Output};
use phy6222_hal::{bind_interrupts, sys};
use trouble_host::prelude::*;

/// Top two 4 KB sectors of the 512 KB SPI NOR flash reserved for `BondStore`.
const BOND_SECTOR_A: u32 = 0x07_E000;
const BOND_SECTOR_B: u32 = 0x07_F000;

bind_interrupts!(struct Irqs {
    BB => ble::InterruptHandler;
    ADCC => adc::InterruptHandler;
});

static HCI_STATE: PhyHciState = PhyHciState::new();

#[gatt_server]
struct Phy6222Server {
    battery: BatteryService,
    led: LedService,
}

#[gatt_service(uuid = service::BATTERY)]
struct BatteryService {
    /// Live chip supply percentage derived from internal ADC VDD reading.
    #[characteristic(uuid = characteristic::BATTERY_LEVEL, read, notify)]
    level: u8,
}

#[gatt_service(uuid = "a9c81b72-0f7a-4c59-b0a8-425e3bcf0a01")]
struct LedService {
    /// Write `0` (off) or non-zero (on) to toggle the board LED on P0.
    #[characteristic(uuid = "a9c81b72-0f7a-4c59-b0a8-425e3bcf0a02", read, write)]
    state: u8,
}

#[embassy_executor::task]
async fn ble_controller_task(
    mut runner: PhyHciRunner<'static>,
    mut radio: BleRadio<'static, Async>,
    mut aes: Aes<'static>,
) -> ! {
    runner.run_with_aes(&mut radio, Some(&mut aes)).await
}

fn vdd_to_percent(mv: u16) -> u8 {
    // Map 2.0 V..=3.0 V coin-cell range to 0..=100%.
    let clamped = mv.clamp(2_000, 3_000);
    ((u32::from(clamped - 2_000) * 100) / 1_000) as u8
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
    let mut led = Output::new(p.P0, Level::Low);
    let mut adc = Adc::new(p.ADCC, Irqs);
    let mut vdd = adc::Channel::new_vdd(p.P11);

    let mut mac = sys::factory_mac().unwrap_or([0x11, 0x22, 0x33, 0x44, 0x55, 0xC6]);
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
    if let Some(store) = bond_store.as_ref() {
        for rec in store.iter() {
            let _ = stack.add_bond_information(bond_from_record(rec));
        }
    }
    let mut runner = stack.runner();
    let mut peripheral = stack.peripheral();

    let server = Phy6222Server::new_with_config(GapConfig::Peripheral(PeripheralConfig {
        name: "PHY6222-GATT",
        appearance: &appearance::power_device::GENERIC_POWER_DEVICE,
    }))
    .unwrap();
    let _ = server.set(&server.battery.level, &100u8);
    let _ = server.set(&server.led.state, &0u8);

    let mut adv_data = [0u8; 31];
    let adv_len = AdStructure::encode_slice(
        &[
            AdStructure::Flags(LE_GENERAL_DISCOVERABLE | BR_EDR_NOT_SUPPORTED),
            AdStructure::CompleteServiceUuids16(&[service::BATTERY.to_le_bytes()]),
            AdStructure::CompleteLocalName(b"PHY6222-GATT"),
        ],
        &mut adv_data,
    )
    .unwrap();

    let gatt_loop = async {
        loop {
            let Ok(advertiser) = peripheral
                .advertise(
                    &Default::default(),
                    Advertisement::ConnectableScannableUndirected {
                        adv_data: &adv_data[..adv_len],
                        scan_data: &[],
                    },
                )
                .await
            else {
                Timer::after_millis(500).await;
                continue;
            };

            let Ok(conn) = advertiser.accept().await else {
                continue;
            };
            let _ = conn.set_bondable(true);
            let Ok(gatt_conn) = conn.with_attribute_server(&server) else {
                continue;
            };

            loop {
                match select(gatt_conn.next(), Timer::after_secs(5)).await {
                    Either::First(GattConnectionEvent::Disconnected { .. }) => break,
                    Either::First(GattConnectionEvent::PairingComplete { bond: Some(bond), .. }) => {
                        if let Some(store) = bond_store.as_mut() {
                            let _ = store.upsert(record_from_bond(&bond));
                        }
                    }
                    Either::First(GattConnectionEvent::Gatt { event }) => {
                        if let GattEvent::Write(ref w) = event
                            && w.handle() == server.led.state.handle
                            && let Some(val) = w.with_data(|_, bytes| bytes.first().copied())
                        {
                            led.set_level(if val != 0 { Level::High } else { Level::Low });
                        }
                        if let Ok(reply) = event.accept() {
                            reply.send().await;
                        }
                    }
                    Either::First(_) => {}
                    Either::Second(()) => {
                        let vdd_mv = adc.read_mv(&mut vdd).await;
                        let pct = vdd_to_percent(vdd_mv);
                        let _ = server.battery.level.notify(&gatt_conn, &pct, true).await;
                    }
                }
            }
        }
    };

    let _ = join(runner.run(), gatt_loop).await;
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    sys::reset()
}
