//! Gives the program its manifest, its icon, what it says about itself, and the loader it installs, which has to be built first.

use std::path::{Path, PathBuf};

use resources::resource;

#[path = "../resources.rs"]
mod resources;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let loader = root.join("../target/release/avrt.dll");
    assert!(loader.is_file(), "the loader is not built yet: cargo build --release --lib");
    println!("cargo:rustc-env=LOADER={}", loader.display());
    println!("cargo:rerun-if-changed={}", loader.display());
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=app.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../resources.rs");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", root.join("app.manifest").display());
    let about = resources::About { file: "cnf-mods.exe", description: "Mod manager for cnf", version: env!("CARGO_PKG_VERSION"), is_dll: false };
    let icon = icon(&std::fs::read(root.join("app.ico")).expect("the icon"));
    let file = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets it")).join("app.res");
    std::fs::write(&file, [resources::start(), icon, resources::version(&about)].concat()).expect("written");
    println!("cargo:rustc-link-arg-bins={}", file.display());
}

/// The icon as the linker takes it: each picture of the file on its own, then the list of them, which has the number 1.
fn icon(file: &[u8]) -> Vec<u8> {
    const ICON: u16 = 3;
    const GROUP: u16 = 14;
    let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().expect("four bytes")) as usize;
    let count = u16::from_le_bytes([file[4], file[5]]);
    let (mut all, mut group) = (Vec::new(), file[..6].to_vec());
    for i in 0..count {
        let entry = 6 + 16 * usize::from(i);
        let (size, start) = (number(entry + 8), number(entry + 12));
        all.extend(resource(ICON, i + 1, &file[start..start + size]));
        group.extend(&file[entry..entry + 12]);
        group.extend((i + 1).to_le_bytes());
    }
    all.extend(resource(GROUP, 1, &group));
    all
}
