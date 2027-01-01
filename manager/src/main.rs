//! The mod manager: shows the mods of cnf, switches them on and off, adds and removes them, and installs the loader.

#![windows_subsystem = "windows"]

mod look;
mod mods;
mod window;

fn main() -> windows::core::Result<()> {
    window::run(std::env::args_os().nth(1).map(Into::into))
}
