//! Puts `link.x` (SRAM or XIP when `--features xip` is enabled) and `rom.x` on
//! the linker search path; applications link with `-Tlink.x` (the examples here
//! do automatically).
use std::{env, fs, path::PathBuf};

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let link_src = if env::var_os("CARGO_FEATURE_XIP").is_some() {
        "ld/link_xip.x"
    } else {
        "ld/link_sram.x"
    };
    fs::copy(link_src, out.join("link.x")).unwrap();
    fs::copy("rom.x", out.join("rom.x")).unwrap();
    for f in ["ld/link_sram.x", "ld/link_xip.x", "rom.x"] {
        println!("cargo:rerun-if-changed={f}");
    }
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg-examples=-Tlink.x");
}
