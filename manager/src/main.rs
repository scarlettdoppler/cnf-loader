//! The mod manager: shows the mods of cnf, switches them on and off, adds and removes them, installs the loader and VISE, and updates itself.

#![windows_subsystem = "windows"]

mod github;
mod look;
mod mods;
mod report;
mod update;
mod vise;
mod window;

fn main() -> windows::core::Result<()> {
    window::run(std::env::args_os().nth(1).map(Into::into))
}
