//! Keys for mods that read the keyboard with a hook.
//!
//! cnf reads the raw keyboard. Windows then does not call the keyboard hooks (`WH_KEYBOARD_LL`) of the same program while its window is in front, so a mod
//! gets no keys from its hook. The hooks mods set are kept here and called for each key cnf reads. cnf does not get a key a hook keeps for itself, as with
//! Windows.

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use crate::view;

type Hook = unsafe extern "system" fn(i32, usize, *const Key) -> isize;
type Read = unsafe extern "system" fn(usize, u32, *mut c_void, *mut u32, u32) -> u32;

/// `KBDLLHOOKSTRUCT`.
#[repr(C)]
#[derive(Debug, PartialEq)]
pub struct Key {
    code: u32,
    scan: u32,
    flags: u32,
    time: u32,
    extra: usize,
}

/// `RAWINPUT` of a keyboard.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RawKey {
    kind: u32,
    size: u32,
    device: usize,
    parameter: usize,
    scan: u16,
    flags: u16,
    reserved: u16,
    code: u16,
    message: u32,
    extra: u32,
}

/// `INPUT` of a keyboard.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SentKey {
    kind: u32,
    space: u32,
    code: u16,
    scan: u16,
    flags: u32,
    time: u32,
    extra: usize,
    rest: u64,
}

const KEYBOARD_HOOK: i32 = 13;
const SENT_KEYBOARD: u32 = 1;
const READ_INPUT: u32 = 0x1000_0003;
const RAW_KEYBOARD: u32 = 1;
/// A kind of device cnf does not read.
const RAW_OTHER: u32 = 2;
const RAW_UP: u16 = 1;
const RAW_EXTENDED: u16 = 2;
/// Not a key: a part of the codes some keys send.
const NO_KEY: u16 = 0xFF;
const EXTENDED: u32 = 1;
const SENT: u32 = 0x10;
const ALT_DOWN: u32 = 0x20;
const UP: u32 = 0x80;
const SHIFT: u16 = 0x10;
const CONTROL: u16 = 0x11;
const ALT: u16 = 0x12;
const RIGHT_SHIFT_SCAN: u16 = 0x36;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetAsyncKeyState(key: i32) -> i16;
    fn GetForegroundWindow() -> usize;
    fn GetMessageTime() -> i32;
    fn GetWindowThreadProcessId(window: usize, process: *mut u32) -> u32;
    fn SendInput(count: u32, inputs: *const SentKey, size: i32) -> u32;
    fn SetWindowsHookExA(kind: i32, hook: usize, module: usize, thread: u32) -> usize;
    fn SetWindowsHookExW(kind: i32, hook: usize, module: usize, thread: u32) -> usize;
    fn UnhookWindowsHookEx(handle: usize) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcessId() -> u32;
    fn GetLastError() -> u32;
    fn SetLastError(error: u32);
}

/// What was in the place of [`read`] in cnf's import table.
pub static READ: AtomicUsize = AtomicUsize::new(0);
/// The keyboard hooks of mods: handle and function, the newest last.
static HOOKS: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
/// Marks mods have put on keys they send. Raw input keeps the lower half of one only.
static MARKS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

/// The function a mod gets in the place of the one of this name.
pub fn function(name: &[u8]) -> Option<usize> {
    let function = match name {
        b"SendInput" => send as *const (),
        b"SetWindowsHookExA" => set_a as *const (),
        b"SetWindowsHookExW" => set_w as *const (),
        b"UnhookWindowsHookEx" => remove as *const (),
        _ => return None,
    };
    Some(function as usize)
}

unsafe extern "system" fn set_a(kind: i32, hook: usize, module: usize, thread: u32) -> usize {
    // SAFETY: the mod's own call.
    keep(kind, hook, unsafe { SetWindowsHookExA(kind, hook, module, thread) })
}

unsafe extern "system" fn set_w(kind: i32, hook: usize, module: usize, thread: u32) -> usize {
    // SAFETY: the mod's own call.
    keep(kind, hook, unsafe { SetWindowsHookExW(kind, hook, module, thread) })
}

fn keep(kind: i32, hook: usize, handle: usize) -> usize {
    if kind == KEYBOARD_HOOK && handle != 0 {
        let mut hooks = lock(&HOOKS);
        // A mod may set its hook again and again to stay the first.
        let known = hooks.iter().any(|&(_, other)| other == hook);
        hooks.push((handle, hook));
        drop(hooks);
        if !known {
            view::note(hook, "reads the keyboard with a hook, gets its keys from cnf");
        }
    }
    handle
}

unsafe extern "system" fn remove(handle: usize) -> i32 {
    lock(&HOOKS).retain(|&(other, _)| other != handle);
    // SAFETY: the mod's own call.
    unsafe { UnhookWindowsHookEx(handle) }
}

unsafe extern "system" fn send(count: u32, inputs: *const SentKey, size: i32) -> u32 {
    if size as usize == size_of::<SentKey>() && !inputs.is_null() {
        for at in 0..count as usize {
            // SAFETY: the mod gives this many records of this size.
            let input = unsafe { inputs.add(at).read_unaligned() };
            let mut marks = lock(&MARKS);
            if input.kind == SENT_KEYBOARD && input.extra > u32::MAX as usize && !marks.contains(&input.extra) {
                marks.push(input.extra);
            }
        }
    }
    // SAFETY: the mod's own call.
    unsafe { SendInput(count, inputs, size) }
}

/// In the place of `GetRawInputData` in cnf's import table.
pub unsafe extern "system" fn read(input: usize, command: u32, data: *mut c_void, size: *mut u32, header: u32) -> u32 {
    // SAFETY: the function that was there, with the caller's arguments.
    let length = unsafe { std::mem::transmute::<usize, Read>(READ.load(Ordering::Acquire))(input, command, data, size, header) };
    if command == READ_INPUT && !data.is_null() && length != u32::MAX && length as usize >= size_of::<RawKey>() {
        // SAFETY: this much has been written there. cnf may look at the error of its own call.
        unsafe {
            let error = GetLastError();
            let key = data.cast::<RawKey>().read_unaligned();
            if key.kind == RAW_KEYBOARD && in_front() && is_taken(&key) {
                data.cast::<u32>().write_unaligned(RAW_OTHER);
            }
            SetLastError(error);
        }
    }
    length
}

/// Whether the window in front is one of this program. For others Windows calls the hooks itself.
fn in_front() -> bool {
    let mut process = 0;
    // SAFETY: plain calls.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut process);
        process == GetCurrentProcessId()
    }
}

/// Calls the hooks, the newest first, until one keeps the key for itself.
fn is_taken(raw: &RawKey) -> bool {
    let hooks = lock(&HOOKS).clone();
    if hooks.is_empty() || raw.code >= NO_KEY {
        return false;
    }
    // SAFETY: plain calls.
    let (time, alt) = unsafe { (GetMessageTime() as u32, GetAsyncKeyState(i32::from(ALT)) < 0) };
    let key = key_of(raw, time, alt);
    hooks.iter().rev().any(|&(_, hook)| {
        // SAFETY: a hook a mod has set and not removed, in a DLL that is still loaded, called as Windows does.
        view::module_of(hook) != 0 && unsafe { std::mem::transmute::<usize, Hook>(hook)(0, raw.message as usize, &key) } != 0
    })
}

/// The key as a hook gets it.
fn key_of(raw: &RawKey, time: u32, alt: bool) -> Key {
    let extended = raw.flags & RAW_EXTENDED != 0;
    let code = match raw.code {
        SHIFT => 0xA0 + u32::from(raw.scan == RIGHT_SHIFT_SCAN),
        CONTROL => 0xA2 + u32::from(extended),
        ALT => 0xA4 + u32::from(extended),
        code => u32::from(code),
    };
    let flag = |set: bool, flag: u32| if set { flag } else { 0 };
    let flags = flag(extended, EXTENDED) | flag(raw.device == 0, SENT) | flag(alt, ALT_DOWN) | flag(raw.flags & RAW_UP != 0, UP);
    let extra = lock(&MARKS).iter().copied().find(|&mark| raw.device == 0 && mark as u32 == raw.extra).unwrap_or(raw.extra as usize);
    Key { code, scan: u32::from(raw.scan), flags, time, extra }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    const DOWN: u32 = 0x100;
    const LEFT: u16 = 0x25;
    const MARK: usize = 0x5753_4B59_0000_0001;
    static CALLS: AtomicU32 = AtomicU32::new(0);

    fn raw(code: u16, scan: u16, flags: u16, device: usize, extra: u32) -> RawKey {
        RawKey { kind: RAW_KEYBOARD, size: 48, device, parameter: 0, scan, flags, reserved: 0, code, message: DOWN + u32::from(flags & RAW_UP), extra }
    }

    unsafe extern "system" fn keeps_left(code: i32, message: usize, key: *const Key) -> isize {
        assert_eq!((code, message), (0, DOWN as usize));
        // SAFETY: called with a key.
        isize::from(unsafe { (*key).code } == u32::from(LEFT))
    }

    unsafe extern "system" fn counts(_: i32, _: usize, _: *const Key) -> isize {
        CALLS.fetch_add(1, Ordering::Relaxed);
        0
    }

    #[test]
    fn records_have_the_size_windows_gives_them() {
        assert_eq!((size_of::<Key>(), size_of::<RawKey>(), size_of::<SentKey>()), (24, 40, 40));
    }

    #[test]
    fn a_key_is_what_a_hook_expects() {
        assert_eq!(key_of(&raw(LEFT, 0x4B, RAW_EXTENDED, 7, 0), 5, false), Key { code: 0x25, scan: 0x4B, flags: EXTENDED, time: 5, extra: 0 });
        assert_eq!(key_of(&raw(SHIFT, RIGHT_SHIFT_SCAN, RAW_UP, 7, 0), 5, false).code, 0xA1);
        assert_eq!(key_of(&raw(CONTROL, 0x1D, 0, 7, 0), 5, false).code, 0xA2);
        assert_eq!(key_of(&raw(ALT, 0x38, RAW_EXTENDED | RAW_UP, 7, 0), 5, true).flags, EXTENDED | ALT_DOWN | UP);
    }

    #[test]
    fn a_mark_on_a_sent_key_is_whole_again() {
        lock(&MARKS).push(MARK);
        assert_eq!(key_of(&raw(0xE8, 0, 0, 0, 1), 5, false).extra, MARK);
        assert_eq!(key_of(&raw(0xE8, 0, 0, 7, 1), 5, false).extra, 1, "a real keyboard's own");
    }

    #[test]
    fn the_newest_hook_is_first_and_may_keep_the_key() {
        *lock(&HOOKS) = vec![(1, counts as *const () as usize), (2, keeps_left as *const () as usize)];
        assert!(is_taken(&raw(LEFT, 0x4B, RAW_EXTENDED, 7, 0)));
        assert_eq!(CALLS.load(Ordering::Relaxed), 0);
        assert!(!is_taken(&raw(0x41, 0x1E, 0, 7, 0)));
        assert_eq!(CALLS.load(Ordering::Relaxed), 1);
        assert!(!is_taken(&raw(NO_KEY, 0x2A, RAW_EXTENDED, 7, 0)));
        assert_eq!(CALLS.load(Ordering::Relaxed), 1);
    }
}
