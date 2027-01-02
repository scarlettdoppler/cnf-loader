//! Functions of the game that mods compare and cnf has changed inside.
//!
//! cnf puts calls of its own into some functions of the game. Mods that hook such a function look first whether it is the one they know: ViceGarage at its
//! first 12 bytes, ViceGarageBoats at a checksum of all after byte 16. Here both find what they know, and what runs is still cnf's.
//!
//! In one function cnf only leads a call elsewhere. That call now goes to unused bytes between the game's functions, and from there on to cnf: for a checksum
//! a call into the game's code is as good as another. The others are copied, with cnf's changes. Bytes 12 to 16 lead to the copy, by way of unused bytes as
//! well, and the game's own bytes are put back after them.

use std::ffi::c_void;
use std::ops::Range;

use crate::game;
use crate::memory::Region;

/// One that is made to look like the game's.
struct Function {
    at: usize,
    size: usize,
    /// Of the game's own code.
    checksum: u64,
    /// Where cnf has changed an instruction, and what was there.
    changed: usize,
    own: [u8; 7],
    /// For one that is copied: where a distance to something outside of it lies, other than in the changed instruction. It differs in the copy.
    copied: Option<&'static [u16]>,
}

/// A call and a jump with a distance.
const CALL: u8 = 0xE8;
const GO: u8 = 0xE9;
/// The length of both.
const LENGTH: usize = 5;
/// Where the jump to a copy lies. What comes before has been done when it is reached. Its last byte is the game's own, so it has a reach of 16 MB.
const JUMP_AT: usize = 12;
/// What is between the game's functions, and how many of it in a row are looked for. The number the game divides by ten with has seven of them in it.
const UNUSED: u8 = 0xCC;
const IN_A_ROW: usize = 12;

static FUNCTIONS: [Function; 3] = [
    Function {
        at: 0x2B0_4760,
        size: 0x534,
        checksum: 0x69E3_ADF2_3570_6DA8,
        changed: 0x415,
        own: [0x48, 0x8B, 0x35, 0xBC, 0x22, 0x05, 0x08],
        copied: Some(&[77, 84, 102, 131, 172, 214, 223, 230, 262, 285, 307, 318, 344, 368, 389, 416, 746, 766, 877, 1066, 1131, 1146, 1165, 1172, 1177, 1187]),
    },
    Function {
        at: 0x2B0_5CB0,
        size: 0x447,
        checksum: 0x15D1_C368_D311_0B3F,
        changed: 0x37C,
        own: [0x48, 0x8B, 0x1D, 0x05, 0x0E, 0x05, 0x08],
        copied: Some(&[64, 71, 89, 106, 140, 149, 156, 188, 211, 233, 244, 270, 294, 315, 322, 913, 970, 985, 1006, 1055, 1060, 1070]),
    },
    Function { at: 0x3C1_35B0, size: 0x85, checksum: 0x4AC5_449E_DE7F_9945, changed: 0x60, own: [0xE8, 0x3B, 0x0D, 0xF6, 0xFD, 0x48, 0x89], copied: None },
];

const MEM_COMMIT_RESERVE: u32 = 0x3000;
const MEM_COMMIT: u32 = 0x1000;
const MEM_FREE: u32 = 0x1_0000;
const PAGE_READWRITE: u32 = 0x04;
const PAGE_EXECUTE_READ: u32 = 0x20;
const EXECUTABLE: u32 = 0xF0;
/// Windows gives memory in pieces that begin at multiples of this.
pub const STEP: usize = 0x1_0000;
/// How far behind the game's image the copies may lie: near enough for the distances in its code.
const NEAR: usize = 0x3000_0000;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn RtlAddFunctionTable(table: *const [u32; 3], count: u32, base: u64) -> u8;
    fn RtlLookupFunctionEntry(address: u64, base: *mut u64, history: *mut c_void) -> *const [u32; 3];
    fn VirtualAlloc(address: *const c_void, size: usize, kind: u32, protection: u32) -> *mut c_void;
    fn VirtualProtect(address: *const c_void, size: usize, protection: u32, old: *mut u32) -> i32;
    fn VirtualQuery(address: *const c_void, out: *mut Region, size: usize) -> usize;
}

/// Changes those of the functions that cnf has changed.
///
/// # Safety
/// The game of `size` bytes is mapped at `base` and none of its code runs yet.
pub unsafe fn move_all(base: usize, size: usize) {
    // SAFETY: as promised by the caller.
    unsafe { move_those(&FUNCTIONS, base, size) };
}

unsafe fn move_those(functions: &[Function], base: usize, size: usize) {
    // SAFETY: as promised by the caller. The copies are in new memory with room for all of them.
    unsafe {
        let mut entries = Vec::new();
        let mut copies: Option<Range<usize>> = None;
        for function in functions.iter().filter(|function| function.at + function.size <= size) {
            let from = base + function.at;
            let Some(mut code) = function.changed_code(from) else {
                continue;
            };
            let Some(distances) = function.copied else {
                function.lead_call(from, &code, base..base + size);
                continue;
            };
            if copies.is_none() {
                copies = near(base + size).map(|at| at..at + STEP);
            }
            let Some(room) = &mut copies else {
                return;
            };
            let to = room.start;
            if !function.aim(&mut code, distances, from, to) {
                continue;
            }
            // The jump's distance is made of three bytes that are free and the one behind them.
            let first = (from + JUMP_AT + LENGTH).wrapping_add_signed((i32::from(code[JUMP_AT + LENGTH - 1] as i8) << 24) as isize);
            let Some(between) = unused(first.max(base)..(first + (1 << 24)).min(base + size)) else {
                continue;
            };
            (to as *mut u8).copy_from_nonoverlapping(code.as_ptr(), code.len());
            let mut image = 0;
            let entry = RtlLookupFunctionEntry(from as u64, &mut image, std::ptr::null_mut());
            if !entry.is_null() && image == base as u64 {
                entries.push([(to - base) as u32, (to - base + function.size) as u32, (*entry)[2]]);
            }
            game::write_code(between, go(GO, between, to + JUMP_AT));
            game::write_code(from + function.changed, function.own);
            game::write_code(from + JUMP_AT, go(GO, from + JUMP_AT, between));
            room.start += function.size.next_multiple_of(16);
        }
        if let Some(room) = copies {
            VirtualProtect((room.end - STEP) as *const c_void, STEP, PAGE_EXECUTE_READ, &mut 0);
        }
        if !entries.is_empty() {
            // Windows reads them as long as the program runs.
            let entries = entries.leak();
            RtlAddFunctionTable(entries.as_ptr(), entries.len() as u32, base as u64);
        }
    }
}

impl Function {
    /// The code as it is, if it is the game's with cnf's change in it.
    unsafe fn changed_code(&self, from: usize) -> Option<Vec<u8>> {
        // SAFETY: inside the game's code.
        let code = unsafe { std::slice::from_raw_parts(from as *const u8, self.size) }.to_vec();
        let place = self.changed..self.changed + self.own.len();
        if code[self.changed] != CALL || code[place.clone()] == self.own {
            return None;
        }
        let mut own = code.clone();
        own[place].copy_from_slice(&self.own);
        (checksum(&own) == self.checksum).then_some(code)
    }

    /// Lets the changed call go by way of unused bytes of the game.
    unsafe fn lead_call(&self, from: usize, code: &[u8], game: Range<usize>) {
        let call = from + self.changed;
        let target = (call + LENGTH).wrapping_add_signed(distance(code, self.changed + 1) as isize);
        // SAFETY: bytes nothing uses, and a call in the game's code.
        unsafe {
            if let Some(between) = unused(call..game.end).filter(|_| !game.contains(&target)) {
                game::write_code(between, go(GO, between, target));
                game::write_code(call, go(CALL, call, between));
            }
        }
    }

    /// Makes the distances in `code` those from `to`. Whether all of them fit.
    fn aim(&self, code: &mut [u8], distances: &[u16], from: usize, to: usize) -> bool {
        let distances = distances.iter().map(|&at| usize::from(at)).chain([self.changed + 1]);
        distances.into_iter().all(|at| {
            let new = i32::try_from(i64::from(distance(code, at)) + from as i64 - to as i64);
            new.is_ok_and(|new| {
                code[at..at + 4].copy_from_slice(&new.to_le_bytes());
                true
            })
        })
    }
}

fn distance(code: &[u8], at: usize) -> i32 {
    i32::from_le_bytes([code[at], code[at + 1], code[at + 2], code[at + 3]])
}

/// The jump or call from one place to another, which is less than 2 GB away.
fn go(way: u8, from: usize, to: usize) -> [u8; LENGTH] {
    let [a, b, c, d] = (to.wrapping_sub(from + LENGTH) as i32).to_le_bytes();
    [way, a, b, c, d]
}

/// The first place in the game's code with room for a jump between two functions. The byte before it is left.
///
/// # Safety
/// The range is inside the game's image.
unsafe fn unused(within: Range<usize>) -> Option<usize> {
    let mut at = within.start;
    while at < within.end {
        let mut region = Region::default();
        // SAFETY: a region record of the size given, and memory that is there and can be read.
        unsafe {
            if VirtualQuery(at as *const c_void, &mut region, size_of::<Region>()) == 0 {
                return None;
            }
            let end = (region.base + region.size).min(within.end);
            if region.state == MEM_COMMIT && region.protection & EXECUTABLE != 0 && end > at {
                let code = std::slice::from_raw_parts(at as *const u8, end - at);
                let between = |&found: &usize| {
                    code[found..found + IN_A_ROW] == [UNUSED; IN_A_ROW]
                        && RtlLookupFunctionEntry((at + found + 1) as u64, &mut 0, std::ptr::null_mut()).is_null()
                };
                if let Some(found) = (0..code.len().saturating_sub(IN_A_ROW)).find(between) {
                    return Some(at + found + 1);
                }
            }
            at = end.max(at + 1);
        }
    }
    None
}

/// FNV-1a.
fn checksum(code: &[u8]) -> u64 {
    code.iter().fold(0xCBF2_9CE4_8422_2325, |sum, &byte| (sum ^ u64::from(byte)).wrapping_mul(0x100_0000_01B3))
}

/// New memory of [`STEP`] bytes, the first that is free after `end`.
pub fn near(end: usize) -> Option<usize> {
    let mut at = end.next_multiple_of(STEP);
    while at < end + NEAR {
        let mut region = Region::default();
        // SAFETY: a region record of the size given, and memory nobody has.
        unsafe {
            if VirtualQuery(at as *const c_void, &mut region, size_of::<Region>()) == 0 {
                return None;
            }
            if region.state == MEM_FREE {
                let got = VirtualAlloc(at as *const c_void, STEP, MEM_COMMIT_RESERVE, PAGE_READWRITE);
                if !got.is_null() {
                    return Some(got as usize);
                }
                at += STEP;
            } else {
                at = (region.base + region.size).next_multiple_of(STEP);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: usize = 0x4000;

    /// An image with `own` at its start, two numbers at 0x2000 and unused bytes at 0x1800. What lies before them only looks like it.
    unsafe fn image(own: &[u8]) -> usize {
        // SAFETY: new memory, written inside its bounds.
        unsafe {
            let base = VirtualAlloc(std::ptr::null(), SIZE, MEM_COMMIT_RESERVE, 0x40) as usize;
            put(base, own);
            put(base + 0x1400, &[0x48, 0xB8, 0xCD, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC]); // mov rax, 0xCCCCCCCCCCCCCCCD
            put(base + 0x1800, &[UNUSED; 16]);
            put(base + 0x2000, &40u64.to_le_bytes());
            put(base + 0x2008, &1u64.to_le_bytes());
            base
        }
    }

    unsafe fn put(at: usize, bytes: &[u8]) {
        // SAFETY: as promised by the caller.
        unsafe { (at as *mut u8).copy_from_nonoverlapping(bytes.as_ptr(), bytes.len()) };
    }

    unsafe fn run(base: usize) -> u64 {
        // SAFETY: code that takes nothing and returns a number.
        unsafe { std::mem::transmute::<usize, extern "system" fn() -> u64>(base)() }
    }

    unsafe fn code(base: usize, part: Range<usize>) -> &'static [u8] {
        // SAFETY: inside the image, which stays.
        unsafe { std::slice::from_raw_parts((base + part.start) as *const u8, part.len()) }
    }

    /// Adds two numbers in the image. In the place of the instruction that reads the second the program has put a call of its own.
    #[test]
    fn a_copy_runs_and_the_games_code_is_read() {
        #[rustfmt::skip]
        let own = [
            0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90,
            0x48, 0x81, 0xEC, 0x08, 0, 0, 0, // sub rsp, 8
            0x48, 0x8B, 0x05, 0xE6, 0x1F, 0, 0, // mov rax, [0x2000]
            0x48, 0x8B, 0x0D, 0xE7, 0x1F, 0, 0, // mov rcx, [0x2008]
            0x48, 0x01, 0xC8, // add rax, rcx
            0x48, 0x81, 0xC4, 0x08, 0, 0, 0, 0xC3, // add rsp, 8; ret
        ];
        let function = Function { at: 0, size: own.len(), checksum: checksum(&own), changed: 26, own: own[26..33].try_into().unwrap(), copied: Some(&[22]) };
        // SAFETY: the image above.
        unsafe {
            let base = image(&own);
            assert_eq!(run(base), 41);
            move_those(std::slice::from_ref(&function), base, SIZE);
            assert_eq!(code(base, 0..own.len()), own, "nothing is changed");
            put(base + 26, &[CALL, 0xE1, 0xF, 0, 0, 0x90, 0x90]); // call 0x1000
            put(base + 0x1000, &[0xB9, 2, 0, 0, 0, 0xC3]); // mov ecx, 2; ret
            assert_eq!(run(base), 42);
            move_those(std::slice::from_ref(&function), base, SIZE);
            assert_eq!((code(base, 0..JUMP_AT), code(base, 16..own.len())), (&own[..JUMP_AT], &own[16..]));
            assert_eq!(code(base, JUMP_AT..JUMP_AT + 1), [GO]);
            assert_eq!(run(base), 42);
        }
    }

    #[test]
    fn a_call_goes_by_way_of_the_games_code() {
        let own = [0xE8, 0xFB, 0xF, 0, 0, 0xC3, 0x90]; // call 0x1000; ret
        let function = Function { at: 0, size: own.len(), checksum: checksum(&own), changed: 0, own, copied: None };
        // SAFETY: the image above, and another after it that stands for the program.
        unsafe {
            let base = image(&own);
            let program = near(base + SIZE).unwrap();
            put(program, &[0xB8, 7, 0, 0, 0, 0xC3]); // mov eax, 7; ret
            VirtualProtect(program as *const c_void, STEP, PAGE_EXECUTE_READ, &mut 0);
            put(base, &go(CALL, base, program));
            assert_eq!(run(base), 7);
            move_those(std::slice::from_ref(&function), base, SIZE);
            assert_eq!(code(base, 0..LENGTH), go(CALL, base, base + 0x1801));
            assert_eq!(run(base), 7);
        }
    }
}
