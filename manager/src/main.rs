//! The mod manager: shows the mods in cnf's folder, switches them on and off, adds and removes them, and installs the loader.

#![windows_subsystem = "windows"]

mod mods;
mod window;

fn main() {
    window::run(std::env::args_os().nth(1).map(Into::into));
}
