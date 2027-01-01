//! The game's lock, which cnf replaces with its own.
//!
//! cnf puts a jump on the first bytes of the function. VISE, ViceHook and JF PC Native Controls compare these bytes with the game's before they use it, and turn a part
//! of theirs off if they differ. Here the bytes are put back and the jump goes behind them: [`undo`] takes back what the bytes have done and goes on where
//! cnf's jump went, so the lock is still cnf's.

use std::arch::naked_asm;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::game;

pub const AT: usize = 0x4B40;
/// What the function begins with: it saves six registers, makes room for 0x28 bytes and reads two numbers into registers it has saved. VISE compares up to
/// all of it.
const BEGIN: [u8; 18] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x8B, 0x69, 0x1C, 0x48, 0x8B, 0x19];
/// cnf's jump: one byte and the distance.
const JUMP: usize = 5;

/// Where cnf's jump goes.
static LOCK: AtomicUsize = AtomicUsize::new(0);

/// Moves cnf's jump in the game at `base`. Without one on that function nothing is done.
///
/// # Safety
/// The game is mapped there and none of its code runs yet.
pub unsafe fn move_jump(base: usize) -> bool {
    let at = base + AT;
    // SAFETY: inside the game's code.
    let now = unsafe { (at as *const [u8; BEGIN.len()]).read_unaligned() };
    if now[0] != 0xE9 || now[JUMP..] != BEGIN[JUMP..] {
        return false;
    }
    let distance = i32::from_le_bytes([now[1], now[2], now[3], now[4]]);
    LOCK.store((at + JUMP).wrapping_add_signed(distance as isize), Ordering::Release);
    let mut code = [0; BEGIN.len() + game::JUMP];
    code[..BEGIN.len()].copy_from_slice(&BEGIN);
    code[BEGIN.len()..].copy_from_slice(&game::jump_to(undo as *const () as usize));
    // SAFETY: the function is longer than that, and nothing in it goes back to these bytes.
    unsafe { game::write_code(at, code) };
    true
}

#[unsafe(naked)]
unsafe extern "system" fn undo() {
    naked_asm!(
        "add rsp, 0x28",
        "pop rbx",
        "pop rbp",
        "pop rdi",
        "pop rsi",
        "pop r14",
        "pop r15",
        "jmp qword ptr [rip + {lock}]",
        lock = sym LOCK,
    )
}
