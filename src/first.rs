//! Lets one mod decide about the others, for example one that asks the player before the game begins and then does without some of them.
//!
//! Such a mod exports
//!
//! ```c
//! int cnf_loader_first(void (*load)(int (*allows)(const wchar_t *path)));
//! ```
//!
//! It is loaded before all others, and the function is called while Windows still loads the program. When it returns 0 the others follow at once. Otherwise
//! they wait until the mod calls `load`, which it does once and before the program maps the game. `allows` is asked about the file of each mod, and about
//! VISE; 0 leaves it out. Without `allows` all are loaded.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};

use crate::pe::{self, Image};
use crate::{Rest, VISE, XINPUT, name_of, wide};

const NAME: &[u8] = b"cnf_loader_first";
/// Windows' error for a program that is not allowed.
const NOT_ALLOWED: u32 = 1260;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> usize;
    fn GetProcAddress(module: usize, name: *const u8) -> usize;
    fn LoadLibraryExW(name: *const u16, file: usize, flags: u32) -> usize;
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn SetLastError(error: u32);
}

type Allows = unsafe extern "system" fn(*const u16) -> i32;
type First = unsafe extern "system" fn(unsafe extern "system" fn(Option<Allows>)) -> i32;

/// What waits, until the mod has decided.
static WAITING: Mutex<Option<Rest>> = Mutex::new(None);
/// The mod that decides.
static BY: OnceLock<PathBuf> = OnceLock::new();
/// Whether VISE may be loaded, as soon as that is decided.
static VISE_MAY: Mutex<Option<bool>> = Mutex::new(None);
static DECIDED: Condvar = Condvar::new();

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

/// Whether the mod in this file wants to decide.
pub fn is_first(path: &Path) -> bool {
    std::fs::read(path).is_ok_and(|file| pe::exports(&file, NAME))
}

/// Keeps the others until the mod calls [`load`], or gives them back when it does not want that now.
pub fn wait(mod_: &Path, rest: Rest) -> Option<Rest> {
    let vise = rest.vise;
    *lock(&WAITING) = Some(rest);
    let _ = BY.set(mod_.to_path_buf());
    // SAFETY: a loaded DLL, its function with the signature above, and the image of another loaded one.
    unsafe {
        let first = GetProcAddress(GetModuleHandleW(wide(mod_).as_ptr()), c"cnf_loader_first".as_ptr().cast());
        if first == 0 || std::mem::transmute::<usize, First>(first)(load) == 0 {
            return lock(&WAITING).take();
        }
        // A thread of this DLL loads VISE. It cannot run before Windows has loaded the program.
        if vise && let Some(image) = Image::at(GetModuleHandleW(wide(Path::new(XINPUT)).as_ptr())) {
            image.replace_imports(|name, _| match name {
                b"LoadLibraryW" => Some(library as *const () as usize),
                b"LoadLibraryExW" => Some(library_ex as *const () as usize),
                _ => None,
            });
        }
    }
    None
}

/// Called by the mod that decides.
unsafe extern "system" fn load(allows: Option<Allows>) {
    let _ = std::panic::catch_unwind(|| {
        let Some(rest) = lock(&WAITING).take() else {
            return;
        };
        let by = BY.get().map(|path| name_of(path)).unwrap_or_default();
        // SAFETY: the mod's function, with a path that ends with a zero.
        let may = |path: &Path| allows.is_none_or(|allows| unsafe { allows(wide(path).as_ptr()) } != 0);
        let vise = rest.load(may, &by);
        *lock(&VISE_MAY) = Some(vise);
        DECIDED.notify_all();
    });
}

/// Whether the DLL of this name may be loaded. For VISE that is known when the mod has decided.
fn may_load(name: *const u16) -> bool {
    // SAFETY: a name as Windows takes it.
    let name: Vec<u16> = if name.is_null() { Vec::new() } else { unsafe { (0..).map(|i| *name.add(i)).take_while(|&c| c != 0).collect() } };
    let vise: Vec<u16> = Path::new(VISE).as_os_str().encode_wide().collect();
    let is_vise = name.len().checked_sub(vise.len()).is_some_and(|at| String::from_utf16_lossy(&name[at..]).eq_ignore_ascii_case(VISE));
    if !is_vise {
        return true;
    }
    let decided = DECIDED.wait_while(lock(&VISE_MAY), |may| may.is_none());
    let may = decided.unwrap_or_else(|error| error.into_inner()).unwrap_or_default();
    if !may {
        // SAFETY: plain call.
        unsafe { SetLastError(NOT_ALLOWED) };
    }
    may
}

unsafe extern "system" fn library(name: *const u16) -> *mut c_void {
    // SAFETY: the caller's own argument.
    if may_load(name) { unsafe { LoadLibraryW(name) } } else { std::ptr::null_mut() }
}

unsafe extern "system" fn library_ex(name: *const u16, file: usize, flags: u32) -> usize {
    // SAFETY: the caller's own arguments.
    if may_load(name) { unsafe { LoadLibraryExW(name, file, flags) } } else { 0 }
}
