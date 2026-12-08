//! Hardware key-matrix scanner (KSCAN) + quadrature rotary encoder (QDEC)
//! + scannable BLE 1M advertising (ADV_SCAN_IND + SCAN_RSP).
//!
//! Pins are illustrative for a bare PHY6222 board; adjust for your schematic.
#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use phy6222_hal::ble::{self, AdvChannel, AdvPdu, BleRadio};
use phy6222_hal::kscan::{self, AnyColPin, AnyRowPin, KeyEvent, KeyEventKind, Kscan};
use phy6222_hal::qdec::{self, Qdec};
use phy6222_hal::{bind_interrupts, sys};

bind_interrupts!(struct Irqs {
    BB => ble::InterruptHandler;
    KSCAN => kscan::InterruptHandler;
    QDEC => qdec::InterruptHandler;
});

enum InputEvent {
    Turn(i32),
    Key(u8),
}

static INPUT: Signal<CriticalSectionRawMutex, InputEvent> = Signal::new();

#[embassy_executor::task]
async fn knob_task(mut knob: Qdec<'static, qdec::Async>) {
    loop {
        let delta = knob.wait_delta().await;
        INPUT.signal(InputEvent::Turn(delta));
    }
}

#[embassy_executor::task]
async fn keys_task(mut keys: Kscan<'static, 2, 2, kscan::Async>) {
    let mut events = [KeyEvent {
        row: 0,
        col: 0,
        kind: KeyEventKind::Released,
    }; 4];
    loop {
        let n = keys.wait_events(&mut events).await;
        if let Some(ev) = events.get(..n).and_then(|s| s.first()) {
            INPUT.signal(InputEvent::Key((ev.row << 4) | ev.col));
        }
    }
}

#[embassy_executor::main(entry = "phy6222_hal::entry")]
async fn main(spawner: Spawner) {
    let p = phy6222_hal::init(Default::default());

    let rows = [AnyRowPin::new(p.P0), AnyRowPin::new(p.P2)];
    let cols = [AnyColPin::new(p.P1), AnyColPin::new(p.P3)];
    let keys = Kscan::new_async(p.KSCAN, Irqs, rows, cols, kscan::Config::default());
    let knob = Qdec::new_async(p.QDEC, Irqs, p.P18, p.P20, qdec::Config::default());

    spawner.spawn(knob_task(knob).unwrap());
    spawner.spawn(keys_task(keys).unwrap());

    let mut ble = BleRadio::new_async(p.RADIO, Irqs, ble::Config::default());
    let (addr, random) = match sys::factory_mac() {
        Some(mac) => (mac, false),
        None => ([0x22, 0x33, 0x44, 0x55, 0x66, 0xC6], true),
    };

    let mut scan_rsp = AdvPdu::new_scan_rsp(addr, random);
    let _ = scan_rsp.add_name("PHY-HID");

    let mut position: i32 = 0;
    let mut last_key: u8 = 0;

    loop {
        match INPUT.wait().await {
            InputEvent::Turn(delta) => position = position.saturating_add(delta),
            InputEvent::Key(code) => last_key = code,
        }

        let mut adv = AdvPdu::new_scannable(addr, random);
        let _ = adv.add_flags(0x06);
        let pos = (position as i16).to_le_bytes();
        let _ = adv.add_manufacturer_data(0xFFFF, &[last_key, pos[0], pos[1]]);
        for ch in AdvChannel::ALL {
            let _ = ble.advertise_scannable_async(ch, &adv, Some(&scan_rsp)).await;
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    phy6222_hal::sys::reset()
}
