//! A small mod. Its `DllMain` leaves `sample_mod.txt` beside the program it was loaded into, and it asks Windows to report loaded DLLs. When the game is
//! reported it looks for it in each way mods do and writes what it finds to `sample_mod.game.txt`.

use std::ffi::c_void;
use std::fmt::Write as _;

/// `UNICODE_STRING`.
#[repr(C)]
struct Text {
    bytes: u16,
    room: u16,
    text: *const u16,
}

/// `LDR_DLL_NOTIFICATION_DATA`.
#[repr(C)]
struct Report {
    flags: u32,
    path: *const Text,
    name: *const Text,
    base: usize,
    size: u32,
}

/// `MODULEENTRY32W`.
#[repr(C)]
struct ModuleEntry {
    record_size: u32,
    numbers: [u32; 4],
    base: usize,
    size: u32,
    module: usize,
    name: [u16; 256],
    path: [u16; 260],
}

type Watcher = unsafe extern "system" fn(u32, *const Report, *mut c_void);
type Register = unsafe extern "system" fn(u32, Watcher, *mut c_void, *mut usize) -> i32;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn CreateToolhelp32Snapshot(what: u32, process: u32) -> *mut c_void;
    fn GetCurrentProcess() -> *mut c_void;
    fn GetModuleFileNameW(module: usize, out: *mut u16, room: u32) -> u32;
    fn GetModuleHandleExW(flags: u32, what: *const c_void, out: *mut usize) -> i32;
    fn GetModuleHandleW(name: *const u16) -> usize;
    fn GetProcAddress(module: usize, name: *const u8) -> usize;
    fn K32EnumProcessModules(process: *mut c_void, out: *mut usize, room: u32, needed: *mut u32) -> i32;
    fn K32GetModuleBaseNameW(process: *mut c_void, module: usize, out: *mut u16, room: u32) -> u32;
    fn Module32FirstW(snapshot: *mut c_void, out: *mut ModuleEntry) -> i32;
    fn Module32NextW(snapshot: *mut c_void, out: *mut ModuleEntry) -> i32;
    fn VirtualQuery(address: usize, out: *mut [usize; 6], size: usize) -> usize;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Called by Windows when the DLL is loaded, before the program's own code runs.
#[unsafe(no_mangle)]
pub extern "system" fn DllMain(_module: *mut c_void, reason: u32, _reserved: *mut c_void) -> i32 {
    const DLL_PROCESS_ATTACH: u32 = 1;
    if reason == DLL_PROCESS_ATTACH
        && let Ok(program) = std::env::current_exe()
    {
        let _ = std::fs::write(program.with_file_name("sample_mod.txt"), "loaded\n");
        // SAFETY: the function has this type, and this DLL stays loaded.
        unsafe {
            let register = GetProcAddress(GetModuleHandleW(wide("ntdll.dll").as_ptr()), c"LdrRegisterDllNotification".as_ptr().cast());
            let mut cookie = 0;
            std::mem::transmute::<usize, Register>(register)(0, on_load, std::ptr::null_mut(), &mut cookie);
        }
    }
    1
}

unsafe extern "system" fn on_load(_reason: u32, report: *const Report, _context: *mut c_void) {
    // SAFETY: Windows gives a report with a name.
    let (name, base) = unsafe {
        let name = &*(*report).name;
        (String::from_utf16_lossy(std::slice::from_raw_parts(name.text, usize::from(name.bytes) / 2)), (*report).base)
    };
    if name.starts_with("larp-image-")
        && let Ok(program) = std::env::current_exe()
    {
        // SAFETY: the game lies at `base`.
        let found = unsafe { look(&name, base) };
        let _ = std::fs::write(program.with_file_name("sample_mod.game.txt"), found);
    }
}

unsafe fn look(name: &str, base: usize) -> String {
    let mut found = format!("reported: {name}\n");
    let mut text = [0u16; 1024];
    let shown = |text: &[u16], length: u32| String::from_utf16_lossy(&text[..length as usize]);
    // SAFETY: buffers of the sizes given, and records of Windows' layout.
    unsafe {
        let (mut modules, mut needed) = (vec![0usize; 1024], 0);
        K32EnumProcessModules(GetCurrentProcess(), modules.as_mut_ptr(), 8 * 1024, &mut needed);
        modules.truncate(needed as usize / 8);
        let _ = writeln!(found, "in the module list: {}", modules.iter().filter(|&&module| module == base).count());
        let length = K32GetModuleBaseNameW(GetCurrentProcess(), base, text.as_mut_ptr(), 1024);
        let _ = writeln!(found, "base name: {}", shown(&text, length));
        let length = GetModuleFileNameW(base, text.as_mut_ptr(), 1024);
        let _ = writeln!(found, "its file is there: {}", std::path::Path::new(&shown(&text, length)).is_file());
        let _ = writeln!(found, "by name: {}", GetModuleHandleW(wide(name).as_ptr()) == base);
        let mut module = 0;
        let done = GetModuleHandleExW(6, (base + 0x1234) as *const c_void, &mut module);
        let _ = writeln!(found, "by address: {}", done != 0 && module == base);
        let snapshot = CreateToolhelp32Snapshot(8, 0);
        let mut entry: ModuleEntry = std::mem::zeroed();
        entry.record_size = size_of::<ModuleEntry>() as u32;
        let (mut more, mut count) = (Module32FirstW(snapshot, &mut entry) != 0, 0);
        while more {
            count += i32::from(entry.base == base && String::from_utf16_lossy(&entry.name).starts_with(name));
            more = Module32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        let _ = writeln!(found, "in a snapshot: {count}");
        let mut region = [0usize; 6];
        VirtualQuery(base + 0x1234, &mut region, 48);
        let _ = writeln!(found, "memory of a DLL: {}", region[1] == base && region[5] as u32 == 0x100_0000);
    }
    found
}
