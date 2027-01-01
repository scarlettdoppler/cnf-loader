//! Gives the program its manifest and the loader it installs, which has to be built first.

use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let loader = root.join("../target/release/avrt.dll");
    assert!(loader.is_file(), "the loader is not built yet: cargo build --release --lib");
    println!("cargo:rustc-env=LOADER={}", loader.display());
    println!("cargo:rerun-if-changed={}", loader.display());
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", root.join("app.manifest").display());
}
