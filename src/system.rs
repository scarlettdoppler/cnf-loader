//! Windows' own `avrt.dll`: each of its functions is exported here under the same name and passes the call on.

use std::ffi::c_void;
use std::sync::OnceLock;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    fn GetSystemDirectoryW(name: *mut u16, size: u32) -> u32;
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
}

/// The address of a function of Windows' `avrt.dll`, 0 if there is none. `name` ends with a zero.
fn find(name: &'static str) -> usize {
    static MODULE: OnceLock<usize> = OnceLock::new();
    let module = *MODULE.get_or_init(|| {
        let mut path = [0u16; 300];
        // SAFETY: a buffer longer than the size given; the path that is loaded ends with a zero.
        unsafe {
            let len = GetSystemDirectoryW(path.as_mut_ptr(), 260) as usize;
            if len == 0 || len >= 260 {
                return 0;
            }
            for (to, from) in path[len..].iter_mut().zip("\\avrt.dll\0".encode_utf16()) {
                *to = from;
            }
            LoadLibraryW(path.as_ptr()) as usize
        }
    });
    if module == 0 {
        return 0;
    }
    // SAFETY: a module that stays loaded, and a name that ends with a zero.
    unsafe { GetProcAddress(module as *mut c_void, name.as_ptr()) as usize }
}

type Function = unsafe extern "system" fn(usize, usize, usize, usize, usize, usize) -> usize;

/// The documented functions take at most five arguments, all of them integers or pointers. Six are passed on; a function does not read those it does not take.
macro_rules! pass_on {
    ($($name:ident)*) => { $(
        #[unsafe(no_mangle)]
        unsafe extern "system" fn $name(a: usize, b: usize, c: usize, d: usize, e: usize, f: usize) -> usize {
            static TARGET: OnceLock<usize> = OnceLock::new();
            let target = *TARGET.get_or_init(|| find(concat!(stringify!($name), "\0")));
            if target == 0 {
                return 0;
            }
            // SAFETY: Windows' function of this name, called with the caller's own arguments.
            unsafe { std::mem::transmute::<usize, Function>(target)(a, b, c, d, e, f) }
        }
    )* };
}

pass_on! {
    AvCreateTaskIndex
    AvQuerySystemResponsiveness
    AvQueryTaskIndexValue
    AvRevertMmThreadCharacteristics
    AvRtCreateThreadOrderingGroup
    AvRtCreateThreadOrderingGroupExA
    AvRtCreateThreadOrderingGroupExW
    AvRtDeleteThreadOrderingGroup
    AvRtJoinThreadOrderingGroup
    AvRtLeaveThreadOrderingGroup
    AvRtWaitOnThreadOrderingGroup
    AvSetMmMaxThreadCharacteristicsA
    AvSetMmMaxThreadCharacteristicsW
    AvSetMmThreadCharacteristicsA
    AvSetMmThreadCharacteristicsW
    AvSetMmThreadPriority
    AvSetMultimediaMode
    AvTaskIndexYield
    AvTaskIndexYieldCancel
    AvThreadOpenTaskIndex
}
