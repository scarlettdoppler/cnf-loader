//! The smallest mod: a DLL whose `DllMain` leaves a file beside the program it was loaded into.

use std::ffi::c_void;

/// Called by Windows when the DLL is loaded, before the program's own code runs.
#[unsafe(no_mangle)]
pub extern "system" fn DllMain(_module: *mut c_void, reason: u32, _reserved: *mut c_void) -> i32 {
    const DLL_PROCESS_ATTACH: u32 = 1;
    if reason == DLL_PROCESS_ATTACH
        && let Ok(program) = std::env::current_exe()
    {
        let _ = std::fs::write(program.with_file_name("sample_mod.txt"), "loaded\n");
    }
    1
}
