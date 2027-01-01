//! A mod that decides about the others: see `src/first.rs`. The test's program calls `decide` when it has begun. Of the other mods it then allows those
//! with `allowed` in their name; beside a file `all.txt` every one of them.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

type Allows = unsafe extern "system" fn(*const u16) -> i32;
type Load = unsafe extern "system" fn(Option<Allows>);

static LOAD: AtomicUsize = AtomicUsize::new(0);

#[unsafe(no_mangle)]
pub extern "system" fn cnf_loader_first(load: Load) -> i32 {
    LOAD.store(load as usize, Ordering::Release);
    1
}

/// # Safety
/// Called once, after `cnf_loader_first`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn decide() {
    let all = std::env::current_exe().unwrap_or_else(|_| PathBuf::new()).with_file_name("all.txt").is_file();
    // SAFETY: the function the loader has given.
    unsafe { std::mem::transmute::<usize, Load>(LOAD.load(Ordering::Acquire))(if all { None } else { Some(allows) }) };
}

unsafe extern "system" fn allows(path: *const u16) -> i32 {
    // SAFETY: a path that ends with a zero.
    let path: Vec<u16> = unsafe { (0..).map(|i| *path.add(i)).take_while(|&c| c != 0).collect() };
    i32::from(String::from_utf16_lossy(&path).contains("allowed"))
}
