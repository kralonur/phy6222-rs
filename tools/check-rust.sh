#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

# Stay outside the HAL directory for its host tests: .cargo/config targets the M0.
cargo test --locked --lib --manifest-path phy6222-hal/Cargo.toml --features ble-hci,xip
cargo test --locked --doc --manifest-path phy6222-hal/Cargo.toml
cargo clippy --locked --tests --manifest-path phy6222-hal/Cargo.toml --features ble-hci,xip -- -D warnings
(
    cd phy6222-pac
    cargo test --locked
    cargo clippy --locked --lib -- -D warnings
    cargo check --locked --features rt --target thumbv6m-none-eabi
)
(
    cd phy6222-hal
    cargo fmt --check
    cargo clippy --locked --release --lib --examples -- -D warnings
    cargo clippy --locked --release --lib --examples --all-features -- -D warnings
    cargo clippy --locked --release --lib --no-default-features -- -D warnings
    cargo build --locked --release --examples
    cargo build --locked --release --example blinky --example ble_beacon --example sleep_wakeup --example self_test --features rom-boot
    cargo build --locked --release --example blinky --example self_test --example ble_peripheral --example ble_gatt --example ble_central --features ble-hci,xip
    RUSTDOCFLAGS='-D warnings' cargo doc --locked --no-deps --all-features
)
python3 -m unittest discover -s phy6222-hal/tools
cargo package --workspace --locked --target thumbv6m-none-eabi --allow-dirty
