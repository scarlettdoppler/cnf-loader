//! A program or DLL as it lies in memory.

use std::ffi::{CStr, c_void};

const PAGE_READWRITE: u32 = 0x04;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn VirtualProtect(address: *const c_void, size: usize, protection: u32, old: *mut u32) -> i32;
}

#[derive(Clone, Copy)]
pub struct Image {
    base: usize,
    header: usize,
}

impl Image {
    /// # Safety
    /// `base` is 0 or the start of a mapped image whose headers can be read, for as long as the value is used.
    pub unsafe fn at(base: usize) -> Option<Self> {
        if base == 0 {
            return None;
        }
        // SAFETY: as promised by the caller; the second read lies where the first says the header is.
        unsafe {
            if (base as *const [u8; 2]).read() != *b"MZ" {
                return None;
            }
            let header = base + ((base + 0x3C) as *const u32).read() as usize;
            let is_pe = (header as *const [u8; 4]).read_unaligned() == *b"PE\0\0" && ((header + 24) as *const u16).read_unaligned() == 0x20B;
            is_pe.then_some(Self { base, header })
        }
    }

    fn field(self, offset: usize) -> u32 {
        // SAFETY: a field of the header `at` has found.
        unsafe { ((self.header + offset) as *const u32).read_unaligned() }
    }

    pub fn time_stamp(self) -> u32 {
        self.field(8)
    }

    pub fn entry(self) -> usize {
        self.base + self.field(40) as usize
    }

    pub fn size(self) -> usize {
        self.field(80) as usize
    }

    /// Puts another function into the place of each function imported by name for which `with` has one. `with` gets the name and the present address.
    pub fn replace_imports(self, mut with: impl FnMut(&[u8], usize) -> Option<usize>) {
        let table = self.field(144) as usize;
        if table == 0 {
            return;
        }
        // SAFETY: the import table of a mapped image: descriptors up to one without a name, each with two lists of the same length that end with a zero.
        unsafe {
            let mut descriptor = (self.base + table) as *const [u32; 5];
            while (*descriptor)[3] != 0 {
                let [names, _, _, _, slots] = *descriptor;
                let mut name = (self.base + names as usize) as *const usize;
                let mut slot = (self.base + slots as usize) as *mut usize;
                while names != 0 && *name != 0 {
                    if *name >> 63 == 0 {
                        let text = CStr::from_ptr((self.base + *name + 2) as *const _);
                        if let Some(function) = with(text.to_bytes(), *slot) {
                            write(slot, function);
                        }
                    }
                    name = name.add(1);
                    slot = slot.add(1);
                }
                descriptor = descriptor.add(1);
            }
        }
    }
}

unsafe fn write(slot: *mut usize, value: usize) {
    let mut old = 0;
    // SAFETY: an entry of an import table, made writable first.
    unsafe {
        if VirtualProtect(slot.cast(), 8, PAGE_READWRITE, &mut old) != 0 {
            slot.write(value);
            VirtualProtect(slot.cast(), 8, old, &mut old);
        }
    }
}
