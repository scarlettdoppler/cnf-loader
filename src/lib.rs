//! A `mods` folder for cnf.
//!
//! `cnf.exe` imports `avrt.dll`, a DLL of Windows, by name only, and Windows looks for it beside the program first. This DLL takes that place: it passes
//! every call on to Windows' own `avrt.dll` ([`system`]) and, before the program's first instruction runs, loads each `.dll` and `.asi` file of the
//! `mods` folder beside it.

use std::ffi::{OsString, c_void};
use std::fmt::Write as _;
use std::io::Error;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

mod system;

/// The only program mods are loaded into. Any other program in the same folder that imports `avrt.dll` just gets Windows' functions.
const PROGRAM: &str = "cnf.exe";
const MODS: &str = "mods";
const LOG: &str = "mods.log";

const DLL_PROCESS_ATTACH: u32 = 1;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, size: u32) -> u32;
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
}

/// Called by Windows when the DLL is loaded.
#[unsafe(no_mangle)]
pub extern "system" fn DllMain(module: *mut c_void, reason: u32, _reserved: *mut c_void) -> i32 {
    if reason == DLL_PROCESS_ATTACH {
        // A panic must not leave this function; without mods the program still starts.
        let _ = std::panic::catch_unwind(|| {
            if is_program()
                && let Some(dir) = folder_of(module)
            {
                load_mods(&dir);
            }
        });
    }
    1
}

fn is_program() -> bool {
    std::env::current_exe().is_ok_and(|path| path.file_name().is_some_and(|name| name.eq_ignore_ascii_case(PROGRAM)))
}

/// The folder a loaded module lies in.
fn folder_of(module: *mut c_void) -> Option<PathBuf> {
    let mut name = vec![0u16; 32_768];
    // SAFETY: a loaded module, and a buffer of the size given.
    let len = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) } as usize;
    if len == 0 || len >= name.len() {
        return None;
    }
    PathBuf::from(OsString::from_wide(&name[..len])).parent().map(Path::to_path_buf)
}

/// Loads the mods of `dir\mods` and writes what happened to `dir\mods.log`. Without that folder nothing is done.
fn load_mods(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir.join(MODS)) else {
        return;
    };
    let files = entries.flatten().map(|entry| entry.path()).filter(|path| path.is_file());
    let mut log = format!("cnf-loader {}\n", env!("CARGO_PKG_VERSION"));
    for path in mods_in_order(files) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let _ = match load(&path) {
            Ok(()) => writeln!(log, "{name}: loaded"),
            Err(error) => writeln!(log, "{name}: not loaded: {error}"),
        };
    }
    let _ = std::fs::write(dir.join(LOG), log);
}

/// The `.dll` and `.asi` files among `files`, sorted by name without regard to case.
fn mods_in_order(files: impl Iterator<Item = PathBuf>) -> Vec<PathBuf> {
    let is_mod = |path: &PathBuf| path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("dll") || ext.eq_ignore_ascii_case("asi"));
    let mut mods: Vec<PathBuf> = files.filter(is_mod).collect();
    mods.sort_by_key(|path| path.file_name().map(|name| name.to_string_lossy().to_lowercase()));
    mods
}

/// Loads one DLL for as long as the process runs.
fn load(path: &Path) -> Result<(), Error> {
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: a path that ends with a zero.
    if unsafe { LoadLibraryW(name.as_ptr()) }.is_null() { Err(Error::last_os_error()) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_dll_and_asi_files_sorted_by_name() {
        let files = ["b.asi", "c.dll", "A.DLL", "off.dll.disabled", "c.ini", "dll"];
        let mods = mods_in_order(files.into_iter().map(PathBuf::from));
        assert_eq!(mods, ["A.DLL", "b.asi", "c.dll"].map(PathBuf::from));
    }
}
