# phy6222-rs

Rust support for the Phyplus PHY6222 and PHY6252 Cortex-M0 chips.
This workspace contains two independently versioned `no_std` crates:

- [phy6222-hal](phy6222-hal/): Embassy drivers, startup, radio support,
  [board examples](phy6222-hal/examples/) and a ROM image packer.
- [phy6222-pac](phy6222-pac/): register definitions generated with chiptool
  from the included YAML descriptions.

See the [HAL hardware status](phy6222-hal/README.md) for what has been
tested on a smart scale and what still needs board validation.

## Build and test

Use stable Rust. Run host tests from the workspace root; the HAL directory
has a local Cargo configuration that selects the Cortex-M0 target.

```sh
rustup target add thumbv6m-none-eabi
cargo test --locked --workspace --lib --tests --features phy6222-hal/ble-hci,phy6222-hal/xip
(cd phy6222-hal && cargo build --locked --release --example blinky --features rom-boot)
```

For all checks, install Clippy, rustfmt and Python 3, then run
`bash tools/check-rust.sh`. The [PAC README](phy6222-pac/README.md)
documents the separate register regeneration check.

## License

Licensed under either [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
