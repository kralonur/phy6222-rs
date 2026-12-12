# phy6222-hal

[Embassy](https://embassy.dev) HAL for the Phyplus PHY6222/PHY6252
(Cortex-M0, 2.4 GHz BLE/802.15.4). Pure Rust on
[`phy6222-pac`](../phy6222-pac) and the chip's mask ROM; no vendor C SDK.
Builds on **stable Rust** (`thumbv6m-none-eabi`).

Structured like `embassy-nrf` and `embassy-rp`: `init` returns the
peripheral singletons, drivers take them as `Peri<'d, T>`, and interrupts
are bound at compile time with `bind_interrupts!`.

| Module   | Driver | Hardware status |
|----------|--------|-----------------|
| `sys`    | clocks (`16/32/48/64 MHz`, RC/XTAL 32 kHz), reset, delays, factory MAC/cal | 16 MHz + RC32k proven on a smart scale; 32/48/64 MHz & XTAL32k untested |
| `power`  | `system_off`, `sleep_rtc_reset`, flash deep sleep, reset cause, retained regs | Compile & unit-tested; needs devboard validation |
| `gpio`   | `Input`, `Output`, `Flex`; pulls; async `wait_for_*`; `embedded-hal(-async)` | Basic I/O proven on a smart scale; async edges untested |
| `uart`   | `BufferedUart` + `split()` (IRQ RX ring, async TX/RX) & lightweight polling `Uart` (`new` / `new_tx_only`, `fmt::Write`), UART0/UART1 | `BufferedUart` proven live on a smart scale; polling `Uart` untested |
| `radio`  | IEEE 802.15.4 with ISR Imm-ACK, CSMA, Frame Pending | Proven live on Thread network (smart scale) |
| `ble`    | Blocking & async BLE 1M/2M/Coded (S=2/S=8) PHY advertising TX/scannable (`SCAN_REQ`/`SCAN_RSP`), BLE 5.x Extended Advertising (`ble::ext_adv`: `ADV_EXT_IND` + `AUX_ADV_IND` up to 255 B across 1M/2M/Coded + `scan_ext_once_async`), passive scan + AD parser, initiator (`CONNECT_IND`), Link Layer core (`ble::ll`: CSA #1/#2, `CONNECT_IND`, LL control + PHY/encryption handshake), AES-CCM (`ble::ccm` backed by hardware `Aes`), dual-sector power-loss-safe flash bond store (`ble::bond`), hardware `RTLP`/`TRLP` Peripheral & Central connection engines (`ble::conn`), and dual-role `bt-hci` `Transport` (`ble::hci`, end-to-end verified with `trouble-host` 0.8 GATT Server + Central GATT Client + LESC pairing/bonding) | Compile & unit-tested; needs devboard validation |
| `flash`  | `Flash`: 512 KB SPI NOR, `embedded-storage` NOR traits, `jedec_id()` & 64-bit `unique_id()` | Read/write/erase and JEDEC ID checked on a smart scale; unique ID untested |
| `aes`    | Hardware AES-128 single-block encryption | Thread CCM* and two known-answer vectors passed on a smart scale |
| `rng`    | `Rng`: RC oscillator jitter entropy, `rand_core` 0.9 | Four samples varied on a smart scale; entropy quality unverified |
| `wdt`    | `Watchdog`: 2–256 s, reset mode | Proven live on a smart scale |
| `rtc`    | Read-only 24-bit RTC counter and wrap-safe elapsed ticks | Within 10% of a 20 ms TIM6 delay on a smart scale; not a precision calibration |
| time     | `embassy-time` driver (feature `time-driver`, default): RTC clock, TIMER5 alarm | Proven live on a smart scale |
| `i2c`    | Blocking and async master (`100/400 kHz`, repeated START, `embedded-hal(-async)`) & 7-bit `I2cSlave` (`listen_async` / `respond_to_read_async`) | Compile & unit-tested; needs devboard validation |
| `spi`    | Blocking and async master (`SpiBus`, modes 0–3, DMA TX/RX & dual-channel full-duplex DMA) & `SpiSlave` | Compile & unit-tested; needs devboard validation |
| `pwm`    | `Pwm`: six channels on any pin, 16-bit, `SetDutyCycle` | Compile-checked; needs devboard validation |
| `adc`    | `Adc`: async/blocking one-shot, 6 single-ended inputs + VDD + 3 differential pairs (`DiffChannel`), calibrated mV | Compile & unit-tested; needs devboard validation |
| `voice`  | `Voice`: DMIC (digital mic) & AMIC (PGA analog mic) audio capture (8–64 kHz, PCM/A-law/µ-law/CVSD, ping-pong IRQ streaming) | Compile & unit-tested; needs devboard validation |
| `dma`    | Blocking & `DMAC` IRQ-driven async SRAM M2M & peripheral M2P/P2M across all 4 channels (`split()`, ch0 up to 2,047 items, ch1–3 up to 31 items, unsafe async: never leak a pending transfer) | 4,000 async SRAM transfers, cancellation and reuse passed on a smart scale; peripheral DMA untested |
| `timer`  | Polled `Timer` & IRQ-driven `AsyncTimer` on TIM6 (4 MHz, one-shot/periodic/µs delay) | 20 ms async delay checked against RTC on a smart scale; other modes untested |
| `qdec`   | Hardware quadrature decoder (X/Y/Z axes, 1×/2×/4×, optional index), polled & async | Compile & unit-tested; needs devboard validation |
| `kscan`  | Hardware key matrix scanner (up to 11×12, compile-time row/col pins, ghost filter), polled & async | Compile & unit-tested; needs devboard validation |

## Features

- `time-driver` *(default)*: `embassy-time` driver using RTC + TIMER5.
- `defmt`: `defmt::Format` derives on HAL errors, configs, and Embassy dependencies.
- `rom-boot`: prepends a Cortex-M `[initial_sp, reset_entry]` vector header at `0x1FFF1838` so the stock PHY6222 mask ROM can boot the image directly from flash without a custom second-stage bootloader.
- `xip`: executes `.text` and `.rodata` directly from the 512 KB SPI NOR flash via the hardware XIP cache (`0x11010100..0x1107E000`, ~439 KB), while keeping startup, flash/power `.ramfunc` routines, `.data`, `.bss`, and the stack in SRAM (implies `rom-boot`).
- `ble-hci`: enables `ble::hci` (`PhyHciState`, `PhyHciTransport`, `PhyHciRunner`) implementing `bt_hci::transport::Transport` for `bt_hci::controller::ExternalController` and `trouble-host`.

## Quickstart (Stable Rust)

```sh
rustup target add thumbv6m-none-eabi

# Build all examples (blinky, peripherals, self_test, ble_beacon, sleep_wakeup):
cd phy6222-hal
cargo build --release --examples

# Build & pack a standalone ROM-bootable image for any bare PHY6222/PHY6252 board:
cargo build --release --example ble_beacon --features rom-boot
python3 tools/phy6222_flash.py pack \
    target/thumbv6m-none-eabi/release/examples/ble_beacon -o ble_beacon.hex

# Build & pack a standalone XIP + trouble-host BLE 5.0 GATT server (~439 KB code space):
cargo build --release --example ble_gatt --features ble-hci,xip
python3 tools/phy6222_flash.py pack \
    target/thumbv6m-none-eabi/release/examples/ble_gatt -o ble_gatt_xip.hex

# Or flash directly over UART (requires pyserial):
python3 tools/phy6222_flash.py flash \
    target/thumbv6m-none-eabi/release/examples/ble_beacon --port /dev/ttyUSB0 --reset
```

## Example

```rust
bind_interrupts!(struct Irqs {
    UART0 => uart::InterruptHandler<peripherals::UART0>;
});

#[embassy_executor::main(entry = "phy6222_hal::entry")]
async fn main(_spawner: Spawner) {
    let mut cfg = phy6222_hal::config::Config::default();
    cfg.sys_clk = phy6222_hal::config::SysClk::Xtal16M;
    let p = phy6222_hal::init(cfg);

    let mut led = Output::new(p.P0, Level::Low);
    loop {
        led.toggle();
        Timer::after_millis(500).await;
    }
}
```

Examples:
- [blinky](examples/blinky.rs): GPIO blink + split async UART0 TX/RX echo
- [ble_beacon](examples/ble_beacon.rs): pure-Rust BLE 1M BTHome v2 advertising beacon on channels 37/38/39
- [sleep_wakeup](examples/sleep_wakeup.rs): battery-powered async BLE 1M sensor with ADC VDD, retained counter, flash deep sleep, and RTC/GPIO wake
- [peripherals](examples/peripherals.rs): interrupt-driven I²C, SPI, ADC, TIM6 async delay, GPIO, PWM, watchdog, and RNG
- [self_test](examples/self_test.rs): all-in-one zero-jumper hardware bring-up harness reporting `[PASS]`/`[FAIL]` over UART0 (clocks, AON retained regs, RTC/TIM6, AES-128 KAT, RNG, 4-channel concurrent async DMA, ADC VDD, PWM, read-only SPI NOR IDs, and async BLE 1M beacon)
- [input_hid](examples/input_hid.rs): async KSCAN key matrix + QDEC rotary encoder + scannable BLE 1M advertising (`SCAN_REQ`/`SCAN_RSP`)
- [ble_peripheral](examples/ble_peripheral.rs): connectable BLE peripheral (`ADV_IND` + `PeripheralConn` hardware `RTLP` loop; with `--features ble-hci,xip`, `bt-hci` `ExternalController` running from XIP flash)
- [ble_gatt](examples/ble_gatt.rs): full `trouble-host` 0.8 BLE 5.0 GATT Server (Battery Service with ADC VDD notifications + custom LED control service + LESC pairing/bonding persisted via `ble::bond::BondStore` + hardware AES-CCM), executing from XIP flash (`--features ble-hci,xip`)
- [ble_central](examples/ble_central.rs): full `trouble-host` 0.8 BLE 5.0 Central + GATT Client + LESC pairing/bonding (`ble::bond::BondStore`), connecting to `ble_gatt`, reading Battery Level, and toggling the remote LED, executing from XIP flash (`--features ble-hci,xip`)

## Driver constraints

- Use `new_async` with a matching interrupt binding for I²C and SPI. Without
  `time-driver`, async buses and UART flush need an external Embassy time driver.
- I²C sends STOP if the command FIFO empties. Service async transfers promptly;
  blocking transfers mask interrupts, so avoid long transactions while receiving radio frames.
- Dropping an async bus transfer resets the controller, not the external device.
  The caller still owns SPI chip select. Blocking SPI and ADC calls return `Result`.
- Async DMA (including SPI DMA) borrows buffers and is `unsafe`. Once polled,
  complete or drop the future before reusing its resources. Never forget it.
  Cancellation drains memory copies or disables the peripheral DMA channel.
  Blocking peripheral DMA timeouts return an error after channel shutdown.
  Hardware faults, memory-copy timeouts and unacknowledged disables reset the SoC.
- Voice reads return `Err(Overrun)` if capture overtakes the reader. Discard
  the destination contents and retry for a fresh frame.
- TIM1–TIM4 are reserved for ROM/radio, TIM5 for Embassy. Do not reconfigure
  the shared RTC. External BLE stacks must not share the AES engine concurrently.

## Memory layout

By default (`ld/link_sram.x`), the image runs entirely from SRAM
(`0x1FFF1838..0x20000000`). With `--features rom-boot`, `_rom_vectors` places
`[_app_stack_top, _app_start]` at `0x1FFF1838` for stock mask ROM flash boot via
`tools/phy6222_flash.py`. With `--features xip` (`ld/link_xip.x`, implies
`rom-boot`), `.text` and `.rodata` execute directly from the hardware XIP cache
at `0x11010100..0x1107E000` (~439 KB) while startup, flash/power `.ramfunc`
routines, `.data`, `.bss`, and the stack stay in SRAM. Without `rom-boot`, a
second-stage bootloader copies the SRAM image to `0x1FFF1838` and jumps directly
to `_app_start` with boot info in `r0` (`sys::boot_info()`).

The XIP linker and ROM image packer reserve flash offsets `0x7E000..0x80000`
for the BLE examples' two bond sectors. With `xip`, the flash driver allows
writes and erases only in these sectors. SRAM builds retain full flash access.
The self-test only reads flash IDs.

Bond compaction commits the new sector before erasing the old one. A single
legacy log is still readable. If both legacy sectors contain updates and
neither has a commit marker, `BondStore::open` returns `AmbiguousLog` rather
than risk restoring a deleted key. In that case erase both bond sectors and
pair again.

The mask ROM owns the vector table and dispatches interrupts through a RAM
jump table at `0x1FFF0000`. `init` fills that table from the PAC's
`__INTERRUPTS`, so `bind_interrupts!` handlers work as on any Cortex-M.
Unbound interrupts are masked when they first fire; a HardFault resets the
chip. The HAL owns `GPIO` (pin wakers) and `TIM5` (time driver).

Factory data: ADC calibration at flash `0x1000`, crystal trim at `0x1E0C`,
one-hot encoded MAC at `0x900` (all optional).

## Not yet covered

- SRAM-retaining OSAL sleep (use `power::sleep_rtc_reset` or `power::system_off` with `power::retained_write` for ultra-low-power duty cycling; SRAM-retaining wakeup via the mask ROM's `0x1FFF0000` jump table awaits live devboard validation).

## License

MIT OR Apache-2.0
