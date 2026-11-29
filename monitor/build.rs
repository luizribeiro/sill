use std::{env, path::PathBuf};

fn main() {
    let script = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("linker.ld");
    println!("cargo:rerun-if-changed={}", script.display());
    if env::var_os("CARGO_FEATURE_OVMF_BOOT").is_some() {
        println!("cargo:rustc-link-arg=--defsym=SILL_MONITOR_BASE=32M");
    }
    println!("cargo:rustc-link-arg=-T{}", script.display());
    println!("cargo:rustc-link-arg=--build-id=none");
    println!("cargo:rustc-link-arg=-static");
    println!("cargo:rustc-link-arg=-no-pie");
}
