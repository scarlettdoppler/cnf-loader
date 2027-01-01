//! A program that does what `cnf.exe` does as far as the loader is concerned. It imports `avrt.dll` by name, and prints whether the sample mod ran before
//! it and whether a call through the imported `avrt.dll` ends as the same call to the one in the system folder does. Then it maps a game itself and
//! starts it, and prints what the game returns and whether the program itself sees it among its modules.

use std::ffi::c_void;

#[link(name = "avrt", kind = "raw-dylib")]
unsafe extern "system" {
    fn AvSetMmThreadCharacteristicsW(task: *const u16, index: *mut u32) -> *mut c_void;
    fn AvRevertMmThreadCharacteristics(task: *mut c_void) -> i32;
}

#[link(name = "xinput1_4", kind = "raw-dylib")]
unsafe extern "system" {
    // By its number, as cnf does.
    #[link_ordinal(2)]
    fn XInputGetState(pad: u32, state: *mut [u8; 16]) -> u32;
}

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn RtlAddGrowableFunctionTable(table: *mut *mut c_void, functions: *const [u32; 3], count: u32, most: u32, base: usize, end: usize) -> u32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    fn K32EnumProcessModules(process: *mut c_void, out: *mut usize, room: u32, needed: *mut u32) -> i32;
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn VirtualAlloc(address: *const c_void, size: usize, kind: u32, protection: u32) -> *mut c_void;
    fn VirtualProtect(address: *const c_void, size: usize, protection: u32, old: *mut u32) -> i32;
}

type Set = unsafe extern "system" fn(*const u16, *mut u32) -> *mut c_void;
type Revert = unsafe extern "system" fn(*mut c_void) -> i32;

/// Sets and reverts the thread's task: whether each of the two worked.
unsafe fn call(set: Set, revert: Revert) -> (bool, bool) {
    let task: Vec<u16> = "Audio\0".encode_utf16().collect();
    let mut index = 0;
    // SAFETY: a name that ends with a zero, and the handle just given.
    unsafe {
        let handle = set(task.as_ptr(), &mut index);
        (!handle.is_null(), revert(handle) != 0)
    }
}

const LOCK: usize = 0x4B40;
const LOCK_BEGIN: [u8; 18] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x8B, 0x69, 0x1C, 0x48, 0x8B, 0x19];

/// The program's own lock.
unsafe extern "system" fn own_lock(lock: *mut u32) -> usize {
    // SAFETY: the record the caller gives.
    unsafe { lock.write(4711) };
    99
}

/// Calls `function` with known numbers in the registers it has to keep: whether they are the same after it, and what it returns.
unsafe fn registers_around(function: usize, lock: *mut u32) -> (bool, usize) {
    let (mut wrong, answer): (usize, usize);
    // SAFETY: a function that takes one address, called with room for its arguments on a stack aligned for it. All registers used are put back.
    unsafe {
        std::arch::asm!(
            "push rbx", "push rbp", "push rsi", "push rdi", "push r14", "push r15",
            "mov r13, rsp",
            "and rsp, -16",
            "sub rsp, 0x40",
            "mov ebx, 1", "mov ebp, 2", "mov esi, 3", "mov edi, 4", "mov r14d, 5", "mov r15d, 6",
            "mov r12, rsp",
            "call rax",
            "sub r12, rsp",
            "sub rbx, 1", "sub rbp, 2", "sub rsi, 3", "sub rdi, 4", "sub r14, 5", "sub r15, 6",
            "or r12, rbx", "or r12, rbp", "or r12, rsi", "or r12, rdi", "or r12, r14", "or r12, r15",
            "mov rsp, r13",
            "pop r15", "pop r14", "pop rdi", "pop rsi", "pop rbp", "pop rbx",
            inout("rax") function => answer,
            in("rcx") lock,
            out("r12") wrong,
            out("r13") _,
            clobber_abi("system"),
        );
    }
    (wrong == 0, answer)
}

/// Maps an image with nothing in it but an entry point that returns the sum of its four arguments, and starts it.
fn game() {
    const BASE: usize = 0x1_4000_0000;
    const SIZE: usize = 0x500_0000;
    const ENTRY: usize = 0x1000;
    const CODE: [u8; 12] = [0x48, 0x8D, 0x04, 0x11, 0x4C, 0x01, 0xC0, 0x4C, 0x01, 0xC8, 0xC3, 0xCC];
    // SAFETY: new memory at a free address, written inside its bounds, and code that only adds.
    unsafe {
        let base = VirtualAlloc(BASE as *const c_void, SIZE, 0x3000, 0x04);
        assert_eq!(base as usize, BASE, "{}", std::io::Error::last_os_error());
        let put = |at: usize, bytes: &[u8]| ((BASE + at) as *mut u8).copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        put(0, b"MZ");
        put(0x3C, &0x80u32.to_le_bytes());
        put(0x80, b"PE\0\0");
        put(0x80 + 8, &0x1234_5678u32.to_le_bytes());
        put(0x80 + 24, &0x20Bu16.to_le_bytes());
        put(0x80 + 40, &(ENTRY as u32).to_le_bytes());
        put(0x80 + 80, &(SIZE as u32).to_le_bytes());
        put(ENTRY, &CODE);
        // The beginning of the game's lock, and the jump cnf puts on it: to one beside the image, here inside, and from there into the program.
        put(LOCK, &[0xE9, 0xBB, 0, 0, 0]);
        put(LOCK + 5, &LOCK_BEGIN[5..]);
        put(LOCK + 0xC0, &[0xFF, 0x25, 0, 0, 0, 0]);
        put(LOCK + 0xC6, &(own_lock as *const () as usize).to_le_bytes());
        let mut old = 0;
        assert!(VirtualProtect((BASE + ENTRY) as *const c_void, 0x10000, 0x20, &mut old) != 0);
        let (functions, mut table) = (Box::leak(Box::new([ENTRY as u32, ENTRY as u32 + 12, 0])), std::ptr::null_mut());
        assert_eq!(RtlAddGrowableFunctionTable(&mut table, functions, 1, 1, BASE, BASE + SIZE), 0);
        let entry = std::mem::transmute::<usize, extern "system" fn(usize, usize, usize, usize) -> usize>(BASE + ENTRY);
        println!("the game returns: {}", entry(1, 20, 300, 4000));
        println!("its code is back: {}", *((BASE + ENTRY) as *const [u8; 12]) == CODE);
        let (mut modules, mut needed) = (vec![0usize; 1024], 0);
        assert!(K32EnumProcessModules(GetCurrentProcess(), modules.as_mut_ptr(), 8 * 1024, &mut needed) != 0);
        println!("the program sees it: {}", modules.contains(&BASE));
        if std::env::current_exe().is_ok_and(|path| path.with_file_name("mods").join("native_input.dll").exists()) {
            println!("the lock begins as the game's: {}", *((BASE + LOCK) as *const [u8; 18]) == LOCK_BEGIN);
            let mut lock = [7u32; 16];
            let (kept, ended) = registers_around(BASE + LOCK, lock.as_mut_ptr());
            println!("the lock is the program's: {}, registers kept: {kept}, answer: {ended}", lock[0] == 4711);
        }
    }
}

/// As many functions as cnf has for the places of a table it leaves empty, with the same code up to the message. In place of ending the program they
/// return 77.
const EMPTY: usize = 256;

#[repr(C)]
struct Text {
    text: [u8; 16],
    length: usize,
    room: usize,
}

/// An object as cnf makes them: the address of its table, and the name this program has for it.
#[repr(C)]
struct Object {
    table: *const usize,
    name: &'static str,
}

extern "system" fn name_of(out: &mut Text, object: &Object) {
    let name = object.name.as_bytes();
    *out = Text { text: [0; 16], length: name.len(), room: if name.len() > 15 { 31 } else { 15 } };
    if name.len() > 15 {
        out.text[..8].copy_from_slice(&(name.as_ptr() as usize).to_le_bytes());
    } else {
        out.text[..name.len()].copy_from_slice(name);
    }
}

std::arch::global_asm!(
    ".section .rdata,\"dr\"",
    ".p2align 3",
    "host_message: .asciz \"the title called {{}} slot {{}}, which the runtime does not implement\"",
    ".p2align 3",
    "host_table:",
    ".set host_place, 0",
    ".rept 256",
    ".quad host_empty + host_place * 128",
    ".set host_place, host_place + 1",
    ".endr",
    ".text",
    ".p2align 7",
    "host_empty:",
    ".set host_place, 0",
    ".rept 256",
    ".p2align 7",
    "subq $0x88, %rsp",
    "movq host_message(%rip), %rax",
    ".byte 0x48, 0x33, 0xC4",
    "movq %rax, 0x70(%rsp)",
    "movq $host_place, 0x20(%rsp)",
    ".byte 0x48, 0x8B, 0xD1",
    "leaq 0x50(%rsp), %rcx",
    "callq {name_of}",
    "nop",
    "leaq host_message(%rip), %rcx",
    "movl $77, %eax",
    "addq $0x88, %rsp",
    "retq",
    ".set host_place, host_place + 1",
    ".endr",
    name_of = sym name_of,
    options(att_syntax)
);

unsafe extern "C" {
    static host_table: [usize; EMPTY];
}

/// What the mod gets from the places cnf leaves empty, and what the program itself gets.
fn empty_places() {
    // SAFETY: a name that ends with a zero; the mod's function has the type given here, and the objects are laid out as it takes them.
    unsafe {
        let mod_ = LoadLibraryW("asks.dll\0".encode_utf16().collect::<Vec<_>>().as_ptr());
        let ask = std::mem::transmute::<*mut c_void, extern "system" fn(&Object, usize) -> usize>(GetProcAddress(mod_, c"ask".as_ptr().cast()));
        let table = std::ptr::read_volatile(&raw const host_table);
        let object = |name| Object { table: table.as_ptr(), name };
        let own = object("IGameInput");
        let first = std::mem::transmute::<usize, extern "system" fn(&Object) -> usize>(table[6]);
        println!("the program: {}", first(&own));
        // Each has a table of its own, as in cnf.
        for (name, place) in [("XGameSave interface", 26), ("IGameInputReading", 6), ("IAcpHal", 255)] {
            let table = Box::leak(Box::new(table));
            println!("{name}: {:#x}", ask(&Object { table: table.as_ptr(), name }, place));
        }
    }
}

/// Lets the mod that decides about the others do so, if it is there: `examples/first_mod.rs`.
fn decide() {
    let name: Vec<u16> = "first_mod.dll\0".encode_utf16().collect();
    // SAFETY: a name that ends with a zero, and the mod's function without arguments.
    unsafe {
        let decide = GetProcAddress(GetModuleHandleW(name.as_ptr()), c"decide".as_ptr().cast());
        if !decide.is_null() {
            std::mem::transmute::<*mut c_void, unsafe extern "system" fn()>(decide)();
        }
    }
}

fn main() {
    let program = std::env::current_exe().expect("the program's path");
    println!("mod first: {}", program.with_file_name("sample_mod.txt").exists());
    decide();
    let path = format!("{}\\System32\\avrt.dll\0", std::env::var("SystemRoot").expect("SystemRoot"));
    let path: Vec<u16> = path.encode_utf16().collect();
    // SAFETY: both functions of Windows' DLL have the types given here.
    let (imported, system) = unsafe {
        let module = LoadLibraryW(path.as_ptr());
        let set = GetProcAddress(module, c"AvSetMmThreadCharacteristicsW".as_ptr().cast());
        let revert = GetProcAddress(module, c"AvRevertMmThreadCharacteristics".as_ptr().cast());
        assert!(!set.is_null() && !revert.is_null());
        (
            call(AvSetMmThreadCharacteristicsW, AvRevertMmThreadCharacteristics),
            call(std::mem::transmute::<*mut c_void, Set>(set), std::mem::transmute::<*mut c_void, Revert>(revert)),
        )
    };
    println!("same answers: {}", imported == system);
    // SAFETY: a record of the size Windows' function fills.
    let pad = unsafe { XInputGetState(3, &mut [0; 16]) };
    println!("pads from a mod: {}", pad == 0x5649_5345);
    // VISE starts on a thread of its own. cnf takes seconds before it maps the game.
    let vise = program.with_file_name("vise_core.dll");
    for _ in 0..500 {
        if !vise.exists() || program.with_file_name("sample_mod.txt").exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    game();
    if program.with_file_name("mods").join("asks.dll").exists() {
        empty_places();
    }
}
