# phy6222-hal

[Embassy](https://embassy.dev) HAL for the Phyplus PHY6222/PHY6252
(Cortex-M0, 2.4 GHz BLE/802.15.4). Pure Rust on
[`phy6222-pac`](../phy6222-pac) and the chip's mask ROM; no vendor C SDK.

Structured like `embassy-nrf` and `embassy-rp`: `init` returns the peripheral
singletons, drivers take them as `Peri<'d, T>`, and interrupts are bound at
compile time with `bind_interrupts!`.

| Module   | Driver |
|----------|--------|
| `gpio`   | `Input`, `Output`, `Flex`; pulls; async `wait_for_*` edges/levels; `embedded-hal(-async)` |
| `uart`   | `BufferedUart`: static RX ring, line/overflow errors, interrupt-driven RX and TX, `embedded-io(-async)` |
| `i2c`    | Blocking and async master, 100/400 kHz, repeated START, `embedded-hal(-async)` |
| `spi`    | Blocking and async master, modes 0–3, `embedded-hal(-async)` `SpiBus` |
| `aes`    | Hardware AES-128 single-block encryption, not an authenticated message mode |
| `dma`    | Blocking channel 0 SRAM-to-SRAM byte copy, up to 2047 bytes |
| `timer`  | Polled TIM6 one-shot and periodic timer, 4 MHz |
| `rtc`    | Read-only 24-bit RTC counter and wrap-safe elapsed ticks |
| `pwm`    | `Pwm`: six channels on any pin, 16-bit, `SetDutyCycle` |
| `adc`    | `Adc`: async one-shot, six inputs, factory-calibrated millivolts, VDD measurement |
| `rng`    | `Rng`: RC oscillator jitter entropy, `rand_core` 0.9 |
| `wdt`    | `Watchdog`: 2-256 s, reset mode |
| `flash`  | `Flash`: 512 KB SPI NOR, `embedded-storage` NOR traits |
| `radio`  | `Radio`: IEEE 802.15.4 with Imm-ACK from the interrupt, CSMA, Frame Pending |
| `sys`    | reset, delays, boot info, factory MAC, crystal trim and ADC calibration |
| time     | `embassy-time` driver (feature `time-driver`, default): RTC clock, TIMER5 alarm |

## Example

```rust
bind_interrupts!(struct Irqs {
    UART0 => uart::InterruptHandler<peripherals::UART0>;
});

#[embassy_executor::main(entry = "phy6222_hal::entry")]
async fn main(_spawner: Spawner) {
    let p = phy6222_hal::init(Default::default());
    let mut led = Output::new(p.P0, Level::Low);
    loop {
        led.toggle();
        Timer::after_millis(500).await;
    }
}
```

Examples: [blinky](examples/blinky.rs) (GPIO and async UART echo),
[peripherals](examples/peripherals.rs) (interrupt-driven I²C, SPI and ADC,
GPIO, PWM, watchdog and RNG), [self_test](examples/self_test.rs) (AES known-answer
vector, SRAM DMA copy and TIM6 alongside Embassy time). Check the pin assignments
first: the VDD example drives P11 high and requires an unloaded pin.

```sh
# From phy6222-hal, with nightly and rust-src installed:
cargo +nightly build --locked --release --examples
# From the repository root, with clippy, rustfmt and llvm-tools-preview too:
bash tools/check-rust.sh
```

## Driver constraints

- Use `new_async` with a matching interrupt binding for I²C and SPI. Without
  `time-driver`, async buses and UART flush need an external Embassy time driver.
- I²C sends STOP if the command FIFO empties. Service async transfers promptly;
  blocking transfers mask interrupts, so avoid long transactions while receiving radio frames.
- Dropping an async bus transfer resets the controller, not the external device.
  The caller still owns SPI chip select. Blocking SPI and ADC calls return `Result`.
- DMA rejects invalid inputs before starting. A post-start timeout or hardware
  fault resets the SoC rather than returning buffers that DMA might still access.
- TIM1–TIM4 are reserved for ROM/radio, TIM5 for Embassy. Do not reconfigure
  the shared RTC. External BLE stacks must not share the AES engine concurrently.

## Memory layout

The image runs entirely from SRAM (`link.x`). A second-stage bootloader
copies it to `0x1FFF1838` and jumps to `_app_start` with boot info in `r0`
(`sys::boot_info()`). Applications link with `-Tlink.x`.

The mask ROM owns the vector table and dispatches interrupts through a RAM
jump table at `0x1FFF0000`. `init` fills that table from the PAC's
`__INTERRUPTS`, so `bind_interrupts!` handlers work as on any Cortex-M.
Unbound interrupts are masked when they first fire; a HardFault resets the
chip. The HAL owns `GPIO` (pin wakers) and `TIM5` (time driver).

Factory data: ADC calibration at flash `0x1000`, crystal trim at `0x1E0C`,
one-hot encoded MAC at `0x900` (all optional).

## Status

- Clocks: 16 MHz crystal (DCDC on), 32 kHz RC for the RTC. Sleep is not
  supported yet: the executor idles with `WFI`.
- The radio supports 802.15.4 only (no BLE).
- Startup, interrupts, timekeeping, flash and radio ran on the smart scale **before**
  the HAL refactor. The current drivers and examples still need on-device validation.
- Not covered: peripheral/async DMA, RTC alarm API, QDEC and key scanner HALs,
  voice input, I²C/SPI slave, deep sleep and configurable system clocks.

## License

MIT OR Apache-2.0
