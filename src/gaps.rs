//! The functions of the console's interfaces that cnf does not have.
//!
//! cnf gives the game objects with the functions the game calls. In the place of each other function is one that ends the program with a message. A mod
//! that uses such an object like a launcher's would end the game with it. Called by a mod, the function now answers that it is not available, which mods
//! have to expect of any function. For the game and cnf itself nothing changes.
//!
//! cnf makes the objects' tables from one list of such functions, one for each place in a table. The list is found by what its functions look like. In a
//! cnf in which it is not found, all stays as it is.

use std::arch::naked_asm;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::pe::{self, Image};
use crate::view;

/// The places in cnf's list.
const COUNT: usize = 256;
/// What the message of such a function begins with.
const MESSAGE: &[u8] = b"the title called {} slot {}";
/// The parts of its code that are the same in all: where they begin, and their bytes.
const CODE: [(usize, &[u8]); 4] = [
    (0x00, &[0x48, 0x81, 0xEC, 0x88, 0, 0, 0, 0x48, 0x8B, 0x05]),
    (0x0E, &[0x48, 0x33, 0xC4, 0x48, 0x89, 0x44, 0x24, 0x70, 0x48, 0xC7, 0x44, 0x24, 0x20]),
    (0x1F, &[0x48, 0x8B, 0xD1, 0x48, 0x8D, 0x4C, 0x24, 0x50, 0xE8]),
    (0x2C, &[0x90, 0x48, 0x8D, 0x0D]),
];
/// Where the code holds its place in the table, the distance to the function that names an object, and the one to the message.
const PLACE: usize = 0x1B;
const NAMES: usize = 0x28;
const TEXT: usize = 0x30;
const LENGTH: usize = 0x34;

/// `E_NOTIMPL`.
const NOT_AVAILABLE: usize = 0x8000_4001;
/// The size of one of the functions in [`gaps`].
const STEP: usize = 16;

/// `std::string` of cnf: short texts lie in it, for others the first field is the address.
#[repr(C)]
struct Text {
    text: [u8; 16],
    length: usize,
    room: usize,
}

type NameOf = unsafe extern "system" fn(*mut Text, *const c_void) -> *mut Text;

struct Found {
    /// The first place of the list.
    list: usize,
    name_of: NameOf,
}

struct Known {
    list: [usize; COUNT],
    name_of: NameOf,
    home: PathBuf,
}

static KNOWN: OnceLock<Known> = OnceLock::new();
/// The names of the objects asked for so far, by their tables. cnf makes a new text each time it is asked.
static NAMED: Mutex<Vec<(usize, String)>> = Mutex::new(Vec::new());
static LOGGED: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

/// Puts functions of ours into cnf's list. Called before cnf's own code runs: it makes its tables from the list later.
pub fn fill(program: Image, home: &Path) -> bool {
    let Some(Found { list, name_of }) = find(program) else {
        return false;
    };
    // SAFETY: `find` has seen as many addresses there.
    let old = unsafe { (list as *const [usize; COUNT]).read() };
    if KNOWN.set(Known { list: old, name_of, home: home.to_owned() }).is_err() {
        return false;
    }
    let own: [usize; COUNT] = std::array::from_fn(|place| first_gap() + place * STEP);
    // SAFETY: as above.
    unsafe { pe::write(list as *mut [usize; COUNT], own) };
    true
}

fn find(program: Image) -> Option<Found> {
    let code = program.section(b".text")?;
    let data = program.section(b".rdata")?;
    let at = |from: usize| {
        let distance = i32::from_le_bytes(code.get(from..from + 4)?.try_into().ok()?);
        Some((code.as_ptr() as usize + from + 4).wrapping_add_signed(distance as isize))
    };
    let begins = |from: usize| {
        let same = CODE.iter().all(|(offset, bytes)| code[from + offset..].starts_with(bytes));
        let text = at(from + TEXT)?.wrapping_sub(data.as_ptr() as usize);
        (same && data.get(text..)?.starts_with(MESSAGE)).then_some(())
    };
    let first =
        (0..code.len().checked_sub(LENGTH)?).find(|&from| code[from] == CODE[0].1[0] && code[from + PLACE..].starts_with(&[0; 4]) && begins(from).is_some())?;
    let first_function = code.as_ptr() as usize + first;
    // SAFETY: any eight bytes are a number.
    let (_, numbers, _) = unsafe { data.align_to::<usize>() };
    let list = numbers.windows(COUNT).find(|list| list[0] == first_function)?;
    // Each of the others is the same function for its own place.
    let all = list.iter().enumerate().all(|(place, function)| {
        let from = function.wrapping_sub(code.as_ptr() as usize);
        from <= code.len() - LENGTH && code[from + PLACE..].starts_with(&(place as u32).to_le_bytes()) && begins(from).is_some()
    });
    // SAFETY: the function each of them calls with room for a text and its object.
    let name_of = unsafe { std::mem::transmute::<usize, NameOf>(at(first + NAMES)?) };
    all.then_some(Found { list: list.as_ptr() as usize, name_of })
}

/// The functions that stand in cnf's list now, [`STEP`] bytes each. They say where they lie, which gives their place.
#[unsafe(naked)]
unsafe extern "system" fn gaps() {
    naked_asm!(
        ".rept {count}",
        ".p2align 4",
        "lea rax, [rip]",
        "jmp {called}",
        ".endr",
        count = const COUNT,
        called = sym called,
    )
}

/// The first of [`gaps`]: each begins at a multiple of its size.
fn first_gap() -> usize {
    (gaps as *const () as usize).next_multiple_of(STEP)
}

/// Returns what [`answer`] gives, or goes on with cnf's own function if it gives an address.
#[unsafe(naked)]
unsafe extern "system" fn called() {
    naked_asm!(
        "push rcx",
        "push rdx",
        "push r8",
        "push r9",
        "sub rsp, 0x28",
        "mov rdx, rcx",
        "mov rcx, rax",
        "mov r8, [rsp + 0x48]",
        "call {answer}",
        "add rsp, 0x28",
        "pop r9",
        "pop r8",
        "pop rdx",
        "pop rcx",
        "mov r10, rax",
        "shr r10, 32",
        "jnz 2f",
        "ret",
        "2:",
        "jmp rax",
        answer = sym answer,
    )
}

/// `function` lies in the one of [`gaps`] that was called, `caller` is where it returns to.
extern "system" fn answer(function: usize, object: *const c_void, caller: usize) -> usize {
    let place = (function - first_gap()) / STEP;
    let Some(known) = KNOWN.get() else {
        return NOT_AVAILABLE;
    };
    // The game is no module.
    let module = view::module_of(caller);
    if module == 0 || module == view::module_of(known.list[place]) {
        return known.list[place];
    }
    // A panic must not reach the mod.
    std::panic::catch_unwind(|| {
        // SAFETY: an object of cnf's begins with the address of its table.
        let table = unsafe { object.cast::<usize>().read() };
        let name = name(known, table, object);
        let mut logged = LOGGED.lock().unwrap_or_else(|e| e.into_inner());
        if !logged.contains(&(table, place)) {
            logged.push((table, place));
            let module = view::file_of(module).map(|path| crate::name_of(&path)).unwrap_or_default();
            crate::log(&known.home, &format!("{module}: called function {place} of {name}, which cnf does not have"));
        }
        // The functions of these two return numbers, yes or no, or nothing; those of all others a result.
        if name.ends_with("Reading") || name.ends_with("Device") { 0 } else { NOT_AVAILABLE }
    })
    .unwrap_or(NOT_AVAILABLE)
}

fn name(known: &Known, table: usize, object: *const c_void) -> String {
    let mut named = NAMED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, name)) = named.iter().find(|(own, _)| *own == table) {
        return name.clone();
    }
    let mut text = Text { text: [0; 16], length: 0, room: 0 };
    // SAFETY: room for the text, and an object of cnf's.
    let bytes = unsafe {
        (known.name_of)(&mut text, object);
        let start = if text.room > 15 { usize::from_le_bytes(text.text[..8].try_into().unwrap_or_default()) as *const u8 } else { text.text.as_ptr() };
        std::slice::from_raw_parts(start, text.length)
    };
    let name = String::from_utf8_lossy(bytes).into_owned();
    named.push((table, name.clone()));
    name
}
