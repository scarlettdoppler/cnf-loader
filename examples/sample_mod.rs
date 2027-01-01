//! A small mod. Its `DllMain` leaves `sample_mod.txt` beside the program it was loaded into, and it asks Windows to report loaded DLLs. When the game is
//! reported it looks for it in each way mods do and writes what it finds to `sample_mod.game.txt`.
//!
//! Under the name `knows_cnf.dll` it finds the game by itself, as mods made for cnf do, and leaves `knows_cnf.txt`.
//!
//! Under the name `export_mod.dll` it puts its own function in the place of the one Windows' `xinput1_4.dll` exports for the state of pads, as mods do with
//! DirectStorage's. Under the name `xinput1_4.dll` it is what VISE has in that place: it gives the program the state of pads, and a thread of it loads `vise_core.dll`.

use std::ffi::{CStr, c_void};
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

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
    fn CreateThread(security: usize, stack: usize, start: extern "system" fn(usize) -> u32, argument: usize, flags: u32, id: usize) -> *mut c_void;
    fn CreateToolhelp32Snapshot(what: u32, process: u32) -> *mut c_void;
    fn GetCurrentProcess() -> *mut c_void;
    fn GetModuleFileNameW(module: usize, out: *mut u16, room: u32) -> u32;
    fn GetModuleHandleExW(flags: u32, what: *const c_void, out: *mut usize) -> i32;
    fn GetModuleHandleW(name: *const u16) -> usize;
    fn GetProcAddress(module: usize, name: *const u8) -> usize;
    fn K32EnumProcessModules(process: *mut c_void, out: *mut usize, room: u32, needed: *mut u32) -> i32;
    fn K32GetModuleBaseNameW(process: *mut c_void, module: usize, out: *mut u16, room: u32) -> u32;
    fn LoadLibraryW(name: *const u16) -> usize;
    fn Module32FirstW(snapshot: *mut c_void, out: *mut ModuleEntry) -> i32;
    fn Module32NextW(snapshot: *mut c_void, out: *mut ModuleEntry) -> i32;
    fn VirtualAlloc(address: usize, size: usize, kind: u32, protection: u32) -> usize;
    fn VirtualProtect(address: usize, size: usize, protection: u32, old: *mut u32) -> i32;
    fn VirtualQuery(address: usize, out: *mut [usize; 6], size: usize) -> usize;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// `XInputGetState`, exported with the number it has in Windows' DLL.
#[unsafe(no_mangle)]
pub extern "system" fn state_of_pad(_pad: u32, _state: *mut c_void) -> u32 {
    0x5649_5345
}

#[used]
#[unsafe(link_section = ".drectve")]
static EXPORT: [u8; 40] = *b" /EXPORT:XInputGetState=state_of_pad,@2 ";

/// The path of a loaded DLL.
fn path_of(module: usize) -> std::path::PathBuf {
    let mut text = [0u16; 1024];
    // SAFETY: a loaded DLL, and a buffer of the size given.
    let length = unsafe { GetModuleFileNameW(module, text.as_mut_ptr(), 1024) };
    String::from_utf16_lossy(&text[..length as usize]).into()
}

/// Makes the export number 2 of a DLL lead to `state_of_pad`, by a jump close after it: an export is a distance of 32 bits.
unsafe fn replace_export(dll: usize) {
    // SAFETY: a loaded DLL with exports, and new memory for the jump.
    unsafe {
        let field = |at: usize| ((dll + at) as *const u32).read_unaligned() as usize;
        let header = field(0x3C);
        let exports = field(header + 136);
        let slot = dll + field(exports + 28) + 4 * (2 - field(exports + 16));
        let after = (dll + field(header + 80) + 0xFFFF) & !0xFFFF;
        let jump = (0..0x7000).map(|n| VirtualAlloc(after + (n << 16), 16, 0x3000, 0x40)).find(|&at| at != 0).expect("room near the DLL");
        (jump as *mut [u8; 6]).write([0xFF, 0x25, 0, 0, 0, 0]);
        ((jump + 6) as *mut usize).write_unaligned(state_of_pad as *const () as usize);
        let mut old = 0;
        assert!(VirtualProtect(slot, 4, 0x04, &mut old) != 0);
        (slot as *mut u32).write((jump - dll) as u32);
        VirtualProtect(slot, 4, old, &mut old);
    }
}

type AddTable = unsafe extern "system" fn(*mut *mut c_void, *const c_void, u32, u32, usize, usize) -> u32;
type Entry = extern "system" fn(usize, usize, usize, usize) -> usize;

/// The program's function for unwind tables, which [`add_table`] stands for, and the game's entry point with the code there.
static ADD_TABLE: AtomicUsize = AtomicUsize::new(0);
static ENTRY: Mutex<(usize, [u8; 14])> = Mutex::new((0, [0; 14]));

unsafe fn write<T>(at: usize, value: T) -> T {
    let mut old = 0;
    // SAFETY: memory of the program or the game, made writable first.
    unsafe {
        assert!(VirtualProtect(at, size_of::<T>(), 0x40, &mut old) != 0);
        let before = (at as *const T).read_unaligned();
        (at as *mut T).write_unaligned(value);
        VirtualProtect(at, size_of::<T>(), old, &mut old);
        before
    }
}

/// Takes the program's import of `RtlAddGrowableFunctionTable`.
unsafe fn take_table() {
    // SAFETY: the program's import table: libraries up to one without a name, each with names and functions that end with a zero.
    unsafe {
        let program = GetModuleHandleW(std::ptr::null());
        let field = |at: usize| ((program + at) as *const u32).read_unaligned() as usize;
        let mut library = field(field(0x3C) + 144);
        while field(library + 12) != 0 {
            let (names, slots) = (field(library), field(library + 16));
            let mut at = 0;
            while field(names + at) != 0 {
                let by_name = field(names + at + 4) == 0;
                if by_name && CStr::from_ptr((program + field(names + at) + 2) as *const _) == c"RtlAddGrowableFunctionTable" {
                    ADD_TABLE.store(write(program + slots + at, add_table as *const () as usize), Ordering::Release);
                }
                at += 8;
            }
            library += 20;
        }
    }
}

/// Puts a jump on the entry point, if the game's own code is there.
unsafe extern "system" fn add_table(table: *mut *mut c_void, functions: *const c_void, count: u32, most: u32, base: usize, end: usize) -> u32 {
    // SAFETY: the function that was there with its arguments, and the game at `base`.
    unsafe {
        let entry = base + ((base + 0x80 + 40) as *const u32).read_unaligned() as usize;
        if (entry as *const [u8; 2]).read() == [0x48, 0x8D] {
            let mut jump = [0xFF, 0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            jump[6..].copy_from_slice(&(entered as *const () as usize).to_le_bytes());
            *ENTRY.lock().expect("one thread") = (entry, write(entry, jump));
        }
        std::mem::transmute::<usize, AddTable>(ADD_TABLE.load(Ordering::Acquire))(table, functions, count, most, base, end)
    }
}

extern "system" fn entered(a: usize, b: usize, c: usize, d: usize) -> usize {
    let (entry, code) = *ENTRY.lock().expect("one thread");
    note("knows_cnf.txt", "found by itself\n");
    // SAFETY: the code that was there, a function of this type.
    unsafe {
        write(entry, code);
        std::mem::transmute::<usize, Entry>(entry)(a, b, c, d)
    }
}

/// Adds a line to a file beside the program.
fn note(name: &str, line: &str) {
    let program = std::env::current_exe().expect("the program's path");
    let file = std::fs::OpenOptions::new().create(true).append(true).open(program.with_file_name(name));
    let _ = file.and_then(|mut file| file.write_all(line.as_bytes()));
}

unsafe extern "system" fn told(_reason: u32, report: *const Report, _context: *mut c_void) {
    // SAFETY: as in `on_load`.
    if unsafe { (*report).base } == 0x1_4000_0000 {
        note("knows_cnf.txt", "told\n");
    }
}

unsafe fn report_to(watcher: Watcher) {
    // SAFETY: the function has this type, and this DLL stays loaded.
    unsafe {
        let register = GetProcAddress(GetModuleHandleW(wide("ntdll.dll").as_ptr()), c"LdrRegisterDllNotification".as_ptr().cast());
        let mut cookie = 0;
        std::mem::transmute::<usize, Register>(register)(0, watcher, std::ptr::null_mut(), &mut cookie);
    }
}

extern "system" fn start_core(own: usize) -> u32 {
    let core = path_of(own).with_file_name("vise_core.dll");
    // SAFETY: a path that ends with a zero.
    unsafe { LoadLibraryW(wide(&core.to_string_lossy()).as_ptr()) };
    0
}

/// Calls the function at `place` in the table of an object of the program's.
///
/// # Safety
/// `object` begins with the address of a table that has the place.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn ask(object: *const *const extern "system" fn(*const c_void) -> usize, place: usize) -> usize {
    // SAFETY: an object that begins with the address of its table.
    let answer = unsafe { (*(*object).add(place))(object.cast()) };
    // Without this the call is the last thing here and becomes a jump, and the function returns to the program.
    std::hint::black_box(answer)
}

/// Called by Windows when the DLL is loaded, before the program's own code runs.
#[unsafe(no_mangle)]
pub extern "system" fn DllMain(module: *mut c_void, reason: u32, _reserved: *mut c_void) -> i32 {
    const DLL_PROCESS_ATTACH: u32 = 1;
    if reason == DLL_PROCESS_ATTACH && path_of(module as usize).ends_with("xinput1_4.dll") {
        // SAFETY: plain call; this DLL stays loaded.
        unsafe { CreateThread(0, 0, start_core, module as usize, 0, 0) };
    } else if reason == DLL_PROCESS_ATTACH && path_of(module as usize).ends_with("export_mod.dll") {
        // SAFETY: the program imports it, so it is loaded.
        unsafe { replace_export(GetModuleHandleW(wide("xinput1_4.dll").as_ptr())) };
    } else if reason == DLL_PROCESS_ATTACH && path_of(module as usize).ends_with("knows_cnf.dll") {
        // SAFETY: this DLL stays loaded.
        unsafe {
            report_to(told);
            take_table();
        }
    } else if reason == DLL_PROCESS_ATTACH
        && let Ok(program) = std::env::current_exe()
    {
        let _ = std::fs::write(program.with_file_name("sample_mod.txt"), "loaded\n");
        // SAFETY: this DLL stays loaded.
        unsafe { report_to(on_load) };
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
        let pads = GetProcAddress(GetModuleHandleW(wide("XInput1_4.dll").as_ptr()), c"state_of_pad".as_ptr().cast());
        let _ = writeln!(found, "pads from a mod: {}", pads != 0);
    }
    found
}
