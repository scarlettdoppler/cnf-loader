//! The moment the game begins.
//!
//! cnf maps the game itself, at the address it was linked for. This module sees that in cnf's calls of `RtlAddGrowableFunctionTable` and `VirtualProtect` and
//! puts a jump on the game's entry point. When that is reached cnf is done with the game and none of its code has run: the bytes are put back, the mods are told, and the game goes on.

use std::arch::naked_asm;
use std::ffi::c_void;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::gaps;
use crate::keys;
use crate::lock;
use crate::memory::Region;
use crate::moved;
use crate::pe::Image;
use crate::slot;
use crate::storage;
use crate::view;

const BASE: usize = 0x1_4000_0000;
/// No other image cnf maps is as large.
const SIZE_AT_LEAST: usize = 64 << 20;

const MEM_COMMIT: u32 = 0x1000;
const PAGE_EXECUTE_READWRITE: u32 = 0x40;
const EXECUTABLE: u32 = 0xF0;
const NOT_READABLE: u32 = 0x101;
pub const JUMP: usize = 14;
/// The mods that compare the beginning of the game's lock ([`lock`]). For others cnf's own way is kept, which is a little shorter.
const CHECK_LOCK: [&str; 4] = ["vise_core.dll", "vicehook.dll", "native_input.dll", "native_input.asi"];

#[link(name = "kernel32")]
unsafe extern "system" {
    fn FlushInstructionCache(process: *mut c_void, address: *const c_void, size: usize) -> i32;
    fn GetCurrentProcess() -> *mut c_void;
    fn GetLastError() -> u32;
    fn GetModuleHandleW(name: *const u16) -> usize;
    fn GetProcAddress(module: usize, name: *const u8) -> usize;
    fn SetLastError(error: u32);
    fn VirtualProtect(address: *const c_void, size: usize, protection: u32, old: *mut u32) -> i32;
    fn VirtualQuery(address: *const c_void, out: *mut Region, size: usize) -> usize;
}

type AddTable = unsafe extern "system" fn(*mut *mut c_void, *const c_void, u32, u32, usize, usize) -> u32;
type Protect = unsafe extern "system" fn(*const c_void, usize, u32, *mut u32) -> i32;
type Flush = unsafe extern "system" fn(*mut c_void, *const c_void, usize) -> i32;

/// What was in the place of [`protect`]: Windows' function, or that of a mod.
static PROTECT: AtomicUsize = AtomicUsize::new(0);
/// The same for [`flush`].
static FLUSH: AtomicUsize = AtomicUsize::new(0);
/// The same for [`add_table`]. 0 if cnf does not import it.
static ADD_TABLE: AtomicUsize = AtomicUsize::new(0);
static TABLE_ADDED: AtomicBool = AtomicBool::new(false);
static WAITING: AtomicBool = AtomicBool::new(false);
static ENTRY: Mutex<(usize, [u8; JUMP])> = Mutex::new((0, [0; JUMP]));

const TABLE: &[u8] = b"RtlAddGrowableFunctionTable";

/// Begins to watch the program. Called after the mods are loaded: one that puts a jump on the entry point too has to do so first.
pub fn watch() {
    // SAFETY: the program itself, which stays mapped.
    let Some(program) = (unsafe { Image::at(GetModuleHandleW(std::ptr::null())) }) else {
        return;
    };
    let once = |kept: &AtomicUsize, present, own| kept.compare_exchange(0, present, Ordering::AcqRel, Ordering::Acquire).ok().map(|_| own);
    program.replace_imports(|name, present| match name {
        b"VirtualProtect" => once(&PROTECT, present, protect as *const () as usize),
        b"GetRawInputData" => once(&keys::READ, present, keys::read as *const () as usize),
        b"FlushInstructionCache" => once(&FLUSH, present, flush as *const () as usize),
        TABLE => once(&ADD_TABLE, present, add_table as *const () as usize),
        _ => None,
    });
}

/// Lets mods call the functions cnf does not have ([`gaps`]), and read from memory where cnf takes only files ([`storage`]).
pub fn fill_gaps(home: &Path) {
    // SAFETY: the program itself, which stays mapped.
    if let Some(program) = unsafe { Image::at(GetModuleHandleW(std::ptr::null())) } {
        gaps::fill(program, home);
        storage::watch(program);
    }
}

/// The function cnf gives the game's unwind table to. A mod that knows cnf puts its own in this place to find the game.
pub fn table_function() -> usize {
    let mut found = 0;
    // SAFETY: as in `watch`.
    if let Some(program) = unsafe { Image::at(GetModuleHandleW(std::ptr::null())) } {
        program.replace_imports(|name, present| {
            if name == TABLE {
                found = present;
            }
            None
        });
    }
    found
}

/// Where a loaded DLL says a function of it is. 0 if it does not have it.
fn exported(dll: &[u8], function: usize) -> usize {
    let name: Vec<u16> = dll.iter().map(|&byte| u16::from(byte)).chain([0]).collect();
    // SAFETY: a name that ends with a zero, and a function's name or number from an import table.
    unsafe {
        let module = GetModuleHandleW(name.as_ptr());
        if module == 0 { 0 } else { GetProcAddress(module, function as *const u8) }
    }
}

/// Every function cnf imports, as its DLL exports it now.
pub fn exports() -> Vec<usize> {
    let mut all = Vec::new();
    // SAFETY: the program itself, which stays mapped.
    if let Some(program) = unsafe { Image::at(GetModuleHandleW(std::ptr::null())) } {
        program.each_import(|dll, function, _| {
            all.push(exported(dll, function));
            None
        });
    }
    all
}

/// Gives cnf the functions mods have put in the place of a DLL's own since `before`. Other launchers load some DLLs after the mods, DirectStorage for
/// one, and get them by themselves. cnf has all of its imports before the first mod runs.
pub fn follow_exports(before: &[usize]) {
    let mut before = before.iter();
    // SAFETY: as in `exports`.
    if let Some(program) = unsafe { Image::at(GetModuleHandleW(std::ptr::null())) } {
        program.each_import(|dll, function, present| {
            let was = *before.next()?;
            let now = exported(dll, function);
            // What a mod has put into cnf's own table stays.
            (now != 0 && now != was && present == was).then_some(now)
        });
    }
}

/// Gives cnf the functions of a mod that has the name of a DLL cnf imports, for those the mod has. Mods get the mod too when they ask for that DLL.
pub fn take_imports(dll: &'static str, path: &Path) {
    // SAFETY: a path that ends with a zero, and the program itself.
    let (module, program) = unsafe { (GetModuleHandleW(crate::wide(path).as_ptr()), Image::at(GetModuleHandleW(std::ptr::null()))) };
    let Some(program) = program.filter(|_| module != 0) else {
        return;
    };
    // SAFETY: a loaded DLL, and the name or number of a function from an import table.
    program.replace_imports_of(dll, |function| Some(unsafe { GetProcAddress(module, function as *const u8) }).filter(|&address| address != 0));
    view::replaced(dll, module);
}

/// In the place of `RtlAddGrowableFunctionTable` in cnf's import table. A mod there before has put its jump on the entry point when this one's follows.
unsafe extern "system" fn add_table(table: *mut *mut c_void, functions: *const c_void, count: u32, most: u32, base: usize, end: usize) -> u32 {
    // SAFETY: the function that was there, with the caller's arguments.
    let status = unsafe { std::mem::transmute::<usize, AddTable>(ADD_TABLE.load(Ordering::Acquire))(table, functions, count, most, base, end) };
    if base == BASE {
        TABLE_ADDED.store(true, Ordering::Release);
        wait_at_entry();
    }
    status
}

/// In the place of `VirtualProtect` in cnf's import table.
unsafe extern "system" fn protect(address: *const c_void, size: usize, protection: u32, old: *mut u32) -> i32 {
    // SAFETY: the function that was there, with the caller's arguments.
    let done = unsafe { std::mem::transmute::<usize, Protect>(PROTECT.load(Ordering::Acquire))(address, size, protection, old) };
    if done != 0 && protection & EXECUTABLE != 0 && address as usize >= BASE && !WAITING.load(Ordering::Acquire) && has_table() {
        // SAFETY: plain calls. cnf may look at the error of its own call.
        unsafe {
            let error = GetLastError();
            wait_at_entry();
            SetLastError(error);
        }
    }
    done
}

/// In the place of `FlushInstructionCache`, which cnf calls each time it has written code. VISE looks at the game's lock as soon as the game is there,
/// before its entry point is reached.
unsafe extern "system" fn flush(process: *mut c_void, address: *const c_void, size: usize) -> i32 {
    if (address as usize..(address as usize).saturating_add(size)).contains(&(BASE + lock::AT)) {
        move_lock();
    }
    // SAFETY: the function that was there, with the caller's arguments.
    unsafe { std::mem::transmute::<usize, Flush>(FLUSH.load(Ordering::Acquire))(process, address, size) }
}

/// Whether cnf has called [`add_table`] for the game, or never does.
fn has_table() -> bool {
    TABLE_ADDED.load(Ordering::Acquire) || ADD_TABLE.load(Ordering::Acquire) == 0
}

fn protection_of(address: usize) -> Option<u32> {
    let mut region = Region::default();
    // SAFETY: a region record of the size given.
    let found = unsafe { VirtualQuery(address as *const c_void, &mut region, size_of::<Region>()) } != 0;
    (found && region.state == MEM_COMMIT && region.protection & NOT_READABLE == 0).then_some(region.protection)
}

/// Puts the jump on the entry point, if the game is there and its code can run.
fn wait_at_entry() {
    if protection_of(BASE).is_none() {
        return;
    }
    // SAFETY: readable, and the game stays mapped.
    let Some(game) = (unsafe { Image::at(BASE) }) else {
        return;
    };
    let entry = game.entry();
    if game.size() < SIZE_AT_LEAST || protection_of(entry).is_none_or(|protection| protection & EXECUTABLE == 0) {
        return;
    }
    if WAITING.swap(true, Ordering::AcqRel) {
        return;
    }
    // SAFETY: the code at the entry point, which nothing runs yet.
    unsafe {
        *ENTRY.lock().unwrap_or_else(|e| e.into_inner()) = (entry, (entry as *const [u8; JUMP]).read_unaligned());
        write_code(entry, jump_to(at_entry as *const () as usize));
    }
}

/// Moves cnf's jump on the game's lock, if it is there and a mod looks at it.
fn move_lock() {
    // SAFETY: plain calls, and the code of the game, which does not run before its entry point is reached. cnf may look at the error of its own call.
    unsafe {
        let error = GetLastError();
        if protection_of(BASE + lock::AT).is_some() && CHECK_LOCK.iter().any(|name| is_loaded(name)) {
            lock::move_jump(BASE);
        }
        SetLastError(error);
    }
}

fn is_loaded(name: &str) -> bool {
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: a name that ends with a zero.
    unsafe { GetModuleHandleW(name.as_ptr()) != 0 }
}

/// A jump to any address.
pub fn jump_to(function: usize) -> [u8; JUMP] {
    let mut jump = [0xFF, 0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    jump[6..].copy_from_slice(&function.to_le_bytes());
    jump
}

/// # Safety
/// Code that nothing runs while it is written.
pub unsafe fn write_code<const SIZE: usize>(at: usize, code: [u8; SIZE]) {
    let (address, mut old) = (at as *mut c_void, 0);
    // SAFETY: as promised by the caller, and made writable first.
    unsafe {
        if VirtualProtect(address, SIZE, PAGE_EXECUTE_READWRITE, &mut old) != 0 {
            address.cast::<[u8; SIZE]>().write_unaligned(code);
            VirtualProtect(address, SIZE, old, &mut old);
            FlushInstructionCache(GetCurrentProcess(), address, SIZE);
        }
    }
}

/// Where the jump goes: keeps the entry point's arguments, and goes on at the entry point.
#[unsafe(naked)]
unsafe extern "system" fn at_entry() {
    naked_asm!(
        "push rcx",
        "push rdx",
        "push r8",
        "push r9",
        "sub rsp, 0x28",
        "call {reached}",
        "add rsp, 0x28",
        "pop r9",
        "pop r8",
        "pop rdx",
        "pop rcx",
        "jmp rax",
        reached = sym reached,
    )
}

extern "system" fn reached() -> usize {
    let (entry, code) = *ENTRY.lock().unwrap_or_else(|e| e.into_inner());
    // A panic must not reach the game.
    let _ = std::panic::catch_unwind(|| {
        // SAFETY: the game lies there, and its entry point has not run yet.
        unsafe {
            write_code(entry, code);
            move_lock();
            if let Some(game) = Image::at(BASE) {
                if is_loaded(crate::VISE) {
                    moved::move_all(BASE, game.size());
                }
                if is_loaded(slot::WAITS) {
                    crate::note(&match slot::show(BASE, game) {
                        Ok(at) => format!("{}: the game's place for threads is shown to it at game+{:#x}", slot::WAITS, at - BASE),
                        Err(why) => format!("{}: the game's place for threads cannot be shown to it: {why}", slot::WAITS),
                    });
                }
                view::show(BASE, game);
            }
        }
    });
    entry
}
