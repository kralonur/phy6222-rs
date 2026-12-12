# phy6222-pac

Peripheral Access Crate for the Phyplus PHY6222/PHY6252 (Cortex-M0, 2.4 GHz
BLE/802.15.4), generated with [chiptool](https://github.com/embassy-rs/chiptool)
like `nrf-pac` and `rp-pac`. Used by `phy6222-hal`.

Phyplus publishes no SVD. The register descriptions in `data/` are written by
hand from the SDK headers (`mcu_phy_bumbee.h`, `bus_dev.h`, `ll_hw_drv.h`) and
driver sources. The baseband (`BB`, `LL`) is undocumented, so it only covers
registers the HAL uses, named after the SDK.

- `data/phy6222.yaml`: peripherals and interrupts
- `data/registers/*.yaml`: one register block per file
- `./gen.sh`: regenerates `src/lib.rs` and `device.x`; `--check` compares without modifying them

For the generator and rustfmt versions used by CI:

```sh
rustup toolchain install stable --profile minimal --component rustfmt
cargo +stable install --git https://github.com/embassy-rs/chiptool --rev f93815b3481d839471cd671407dbb1884ae29c88 --locked
rustup run stable ./gen.sh --check
cargo test --locked
```

The layout tests check DMAC, QDEC, KSCAN and combined timer offsets without
accessing hardware. DMAC exposes the four channels named by the SDK; unverified
upper words and conflicting component-parameter layouts are omitted. A mapped
register block is not a HAL driver or evidence that both chip variants were tested.

## Raw access

Coordinate with the HAL before touching shared registers. In particular, do not
program DMA independently of the HAL or while another owner uses the buffers.

```rust
use phy6222_pac as pac;
pac::UART0.lcr().modify(|w| w.set_dlab(true));
let busy = pac::UART0.usr().read().busy();
```
