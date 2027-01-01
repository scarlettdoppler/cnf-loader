//! The mod manager: shows the mods of cnf, switches them on and off, adds and removes them, and installs the loader and VISE.

#![windows_subsystem = "windows"]

mod look;
mod mods;
mod report;
mod vise;
mod window;

fn main() -> windows::core::Result<()> {
    window::run(std::env::args_os().nth(1).map(Into::into))
}
