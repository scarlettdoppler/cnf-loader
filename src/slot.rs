//! Where the game keeps what belongs to one thread, as FasterMP looks for it.
//!
//! Each thread has a list of such places, and the game takes the first. Under larp and its descendants the game is a DLL and its place is another one, so
//! they turn each `mov r, gs:[0x58]` of the game, which reads the list, into a call of a few instructions that read it and add the place's offset. FasterMP
//! (`sixm_host.dll`) waits for the first such call and takes the number of the place from it. cnf gives the game the first place, so it has nothing to
//! change, and FasterMP gives up after five minutes. Here one of the reads is turned into such a call, with an offset of 0: it does what it did before.

use std::ffi::c_void;

use crate::game;
use crate::memory::region_of;
use crate::moved;
use crate::pe::Image;

/// The DLL that waits for the call.
pub const WAITS: &str = "sixm_host.dll";

/// The length of `mov r, gs:[0x58]`, and of the call with the four bytes that do nothing behind it.
const LENGTH: usize = 9;
const PAGE_EXECUTE_READ: u32 = 0x20;
const STACK: u8 = 4;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn VirtualProtect(address: *const c_void, size: usize, protection: u32, old: *mut u32) -> i32;
}

/// Turns the first read in the game's code into a call. Returns where, or why not.
///
/// # Safety
/// The game is mapped there and none of its code runs yet.
pub unsafe fn show(base: usize, game: Image) -> Result<usize, &'static str> {
    // SAFETY: as promised by the caller: the game stays mapped, and nothing but this writes to it now.
    unsafe {
        if slot_of(base, game).ok_or("the game names no place")? != 0 {
            return Err("the game does not have the first place");
        }
        let code = game.section(b".text").ok_or("the game has no code")?;
        let start = code.as_ptr() as usize;
        // FasterMP looks no further than the memory is alike.
        let region = region_of(start).ok_or("the game's code is not there")?;
        let alike = (region.base + region.size - start).min(code.len());
        let (at, register) = code[..alike].windows(LENGTH).enumerate().find_map(|(at, read)| Some((start + at, register_of(read)?))).ok_or("no read found")?;
        let to = moved::near(base + game.size()).ok_or("no memory near the game")?;
        let read = read_and_add(register);
        (to as *mut u8).copy_from_nonoverlapping(read.as_ptr(), read.len());
        if VirtualProtect(to as *const c_void, moved::STEP, PAGE_EXECUTE_READ, &mut 0) == 0 {
            return Err("the new code cannot run");
        }
        game::write_code(at, call(at, to));
        Ok(at)
    }
}

/// The number of the game's place, as the game itself has it.
unsafe fn slot_of(base: usize, game: Image) -> Option<u32> {
    let inside = |address: usize, size: usize| (base..(base + game.size()).saturating_sub(size)).contains(&address);
    let table = base + game.thread_table()?;
    // SAFETY: inside the game's image, which is mapped.
    unsafe {
        let at = inside(table, 40).then(|| ((table + 16) as *const usize).read_unaligned())?;
        inside(at, 4).then(|| (at as *const u32).read_unaligned())
    }
}

/// The register `mov r, gs:[0x58]` reads into. None for other code, and for the stack's.
fn register_of(code: &[u8]) -> Option<u8> {
    let &[0x65, rex @ (0x48 | 0x4C), 0x8B, kind, 0x25, 0x58, 0, 0, 0] = code else {
        return None;
    };
    let register = (kind >> 3) & 7 | (rex & 4) << 1;
    (kind & 0xC7 == 0x04 && register != STACK).then_some(register)
}

/// `mov r, gs:[0x58]; lea r, [r + 0]; ret`, with the distance in four bytes. Like the read alone it changes no flags.
fn read_and_add(register: u8) -> Vec<u8> {
    let (high, low) = (register >> 3, register & 7);
    let mut code = vec![0x65, 0x48 | high << 2, 0x8B, low << 3 | 4, 0x25, 0x58, 0, 0, 0];
    code.extend([0x48 | high << 2 | high, 0x8D, 0x80 | low << 3 | low]);
    if low == STACK {
        code.push(0x24);
    }
    code.extend([0, 0, 0, 0, 0xC3]);
    code
}

fn call(from: usize, to: usize) -> [u8; LENGTH] {
    let [a, b, c, d] = (to.wrapping_sub(from + 5) as i32).to_le_bytes();
    [0xE8, a, b, c, d, 0x0F, 0x1F, 0x40, 0x00]
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: usize = 0x4000;
    const CODE: usize = 0x1000;
    const TABLE: usize = 0x3000;
    const INDEX: usize = 0x3100;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn VirtualAlloc(address: *const c_void, size: usize, kind: u32, protection: u32) -> *mut c_void;
    }

    fn read(register: u8) -> [u8; LENGTH] {
        [0x65, 0x48 | (register >> 3) << 2, 0x8B, (register & 7) << 3 | 4, 0x25, 0x58, 0, 0, 0]
    }

    /// A function that returns what it reads into `register`, which it saves: push r; (the read); mov rax, r; pop r; ret.
    fn function(register: u8) -> Vec<u8> {
        let (high, low) = (register >> 3, register & 7);
        let mut code = vec![];
        if register != 0 {
            code.extend([0x40 | high, 0x50 | low]);
        }
        code.extend(read(register));
        code.extend([0x48 | high << 2, 0x89, 0xC0 | low << 3]);
        if register != 0 {
            code.extend([0x40 | high, 0x58 | low]);
        }
        code.push(0xC3);
        code
    }

    /// An image with a header, `code` in its section for code and `index` as the number of its place.
    unsafe fn image(code: &[u8], index: u32) -> usize {
        // SAFETY: new memory, written inside its bounds.
        unsafe {
            let base = VirtualAlloc(std::ptr::null(), SIZE, 0x3000, 0x40) as usize;
            assert_ne!(base, 0);
            let put = |at: usize, bytes: &[u8]| ((base + at) as *mut u8).copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            let number = |at: usize, number: u32| put(at, &number.to_le_bytes());
            put(0, b"MZ");
            number(0x3C, 0x80);
            put(0x80, b"PE\0\0");
            number(0x84, 1 << 16); // one section
            number(0x94, 240); // the size of the options
            put(0x98, &[0x0B, 0x02]);
            number(0x80 + 80, SIZE as u32);
            number(0x80 + 208, TABLE as u32);
            let section = 0x98 + 240;
            put(section, b".text\0\0\0");
            number(section + 8, 0x1000);
            number(section + 12, CODE as u32);
            number(section + 16, 0x1000);
            number(section + 36, 0x6000_0020);
            put(CODE, code);
            put(TABLE + 16, &(base + INDEX).to_le_bytes());
            number(INDEX, index);
            base
        }
    }

    /// What FasterMP's `sixm_host.dll` does to find the place, as its code has it.
    unsafe fn found_by_fastermp(base: usize) -> Option<u32> {
        // SAFETY: the image above and the memory its calls go to.
        unsafe {
            let code = std::slice::from_raw_parts((base + CODE) as *const u8, 0x1000);
            (0..code.len() - 8).find_map(|at| {
                let number = |at: usize| (at as *const u32).read_unaligned();
                if code[at] != 0xE8 || number(base + CODE + at + 5) != 0x0040_1F0F {
                    return None;
                }
                let to = (base + CODE + at + 5).wrapping_add_signed(number(base + CODE + at + 1) as i32 as isize);
                if region_of(to).is_none_or(|region| region.state != 0x1000 || region.protection & 0x101 != 0) {
                    return None;
                }
                let is_read = number(to) & 0x00FF_FBFF == 0x008B_4865 && number(to + 5) == 0x58;
                let more = usize::from(number(to + 11) & 7 == 4);
                is_read.then(|| number(to + 12 + more) >> 3)
            })
        }
    }

    #[test]
    fn fastermp_finds_the_first_place_and_the_code_reads_the_same() {
        for register in (0..16).filter(|&register| register != STACK) {
            // SAFETY: the image above. Its code takes nothing and returns a number.
            unsafe {
                let base = image(&function(register), 0);
                let run = || std::mem::transmute::<usize, extern "system" fn() -> usize>(base + CODE)();
                let before = run();
                assert_ne!(before, 0);
                assert_eq!(found_by_fastermp(base), None);
                let at = show(base, Image::at(base).unwrap());
                assert_eq!(at, Ok(base + CODE + if register == 0 { 0 } else { 2 }), "register {register}");
                assert_eq!(found_by_fastermp(base), Some(0), "register {register}");
                assert_eq!(run(), before, "register {register}");
            }
        }
    }

    #[test]
    fn only_one_read_is_changed() {
        let code = [function(1), function(2)].concat();
        // SAFETY: the image above.
        unsafe {
            let base = image(&code, 0);
            show(base, Image::at(base).unwrap()).unwrap();
            let now = std::slice::from_raw_parts((base + CODE) as *const u8, code.len());
            assert_ne!(now[2..11], code[2..11]);
            assert_eq!((&now[..2], &now[11..]), (&code[..2], &code[11..]));
        }
    }

    #[test]
    fn nothing_is_changed_without_a_read_or_with_another_place() {
        let others = [[read(STACK).as_slice(), &[0xC3]].concat(), vec![0x90; 32]];
        // SAFETY: the image above.
        unsafe {
            for (code, index) in [(function(1), 3), (others[0].clone(), 0), (others[1].clone(), 0)] {
                let base = image(&code, index);
                assert!(show(base, Image::at(base).unwrap()).is_err());
                assert_eq!(std::slice::from_raw_parts((base + CODE) as *const u8, code.len()), code);
            }
        }
    }
}
