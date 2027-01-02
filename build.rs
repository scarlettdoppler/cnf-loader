//! Lets the loader say in its properties what it is. It has the name of a DLL of Windows, but is none.

use std::path::PathBuf;

mod resources;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=resources.rs");
    let about = resources::About { file: "avrt.dll", description: "cnf-loader: loads mods into cnf", version: env!("CARGO_PKG_VERSION"), is_dll: true };
    let file = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets it")).join("about.res");
    std::fs::write(&file, [resources::start(), resources::version(&about)].concat()).expect("written");
    println!("cargo:rustc-link-arg-cdylib={}", file.display());
}
