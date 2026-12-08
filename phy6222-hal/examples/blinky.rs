//! Toggles P0 every 500 ms and echoes bytes on UART0 (P9 TX, P10 RX, 115200 8N1).
#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_time::Timer;
use embedded_io_async::{Read, Write};
use phy6222_hal::gpio::{Level, Output};
use phy6222_hal::uart::{self, BufferedUart, BufferedUartRx, BufferedUartTx};
use phy6222_hal::{bind_interrupts, peripherals};
use static_cell::ConstStaticCell;

bind_interrupts!(struct Irqs {
    UART0 => uart::InterruptHandler<peripherals::UART0>;
});

#[embassy_executor::task]
async fn echo(mut tx: BufferedUartTx<'static>, mut rx: BufferedUartRx<'static>) {
    let mut buf = [0u8; 16];
    loop {
        if let Ok(n) = rx.read(&mut buf).await {
            tx.write_all(&buf[..n]).await.unwrap();
            tx.flush().await.unwrap();
        }
    }
}

#[embassy_executor::main(entry = "phy6222_hal::entry")]
async fn main(spawner: Spawner) {
    let p = phy6222_hal::init(Default::default());

    static RX_BUF: ConstStaticCell<[u8; 64]> = ConstStaticCell::new([0; 64]);
    let uart = BufferedUart::new(p.UART0, Irqs, p.P9, p.P10, RX_BUF.take(), uart::Config::default());
    let (tx, rx) = uart.split();
    spawner.spawn(echo(tx, rx).unwrap());

    let mut led = Output::new(p.P0, Level::Low);
    loop {
        led.toggle();
        Timer::after_millis(500).await;
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    phy6222_hal::sys::reset()
}
