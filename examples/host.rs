//! A program that imports `avrt.dll` by name, as `cnf.exe` does. It prints whether the sample mod ran before it, and whether a call through the imported
//! `avrt.dll` ends as the same call to the one in the system folder does.

use std::ffi::c_void;

#[link(name = "avrt", kind = "raw-dylib")]
unsafe extern "system" {
    fn AvSetMmThreadCharacteristicsW(task: *const u16, index: *mut u32) -> *mut c_void;
    fn AvRevertMmThreadCharacteristics(task: *mut c_void) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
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

fn main() {
    let program = std::env::current_exe().expect("the program's path");
    println!("mod first: {}", program.with_file_name("sample_mod.txt").exists());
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
}
