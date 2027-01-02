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

    /// Where the table for what belongs to one thread lies, from the start of the image.
    pub fn thread_table(self) -> Option<usize> {
        Some(self.field(208) as usize).filter(|&at| at != 0)
    }

    /// What lies in memory of the section of that name.
    pub fn section(self, name: &[u8]) -> Option<&'static [u8]> {
        self.find_section(name).map(|(section, _)| section)
    }

    /// The part of a section that comes from the file. What follows is empty at the start.
    pub fn filled(self, name: &[u8]) -> Option<&'static [u8]> {
        self.find_section(name).map(|(section, in_file)| &section[..in_file.min(section.len())])
    }

    /// The section and its size in the file.
    fn find_section(self, name: &[u8]) -> Option<(&'static [u8], usize)> {
        let count = (self.field(4) >> 16) as usize;
        let first = self.header + 24 + (self.field(20) & 0xFFFF) as usize;
        (0..count).map(|index| first + 40 * index).find_map(|entry| {
            // SAFETY: an entry of the section table `at` has found, and the section it describes, which stays mapped.
            unsafe {
                let own = (entry as *const [u8; 8]).read();
                let [size, start, in_file] = ((entry + 8) as *const [u32; 3]).read_unaligned();
                let same = own.starts_with(name) && own[name.len()..].iter().all(|&byte| byte == 0);
                same.then(|| (std::slice::from_raw_parts((self.base + start as usize) as *const u8, size as usize), in_file as usize))
            }
        })
    }

    /// Puts another function into the place of each function imported by name for which `with` has one. `with` gets the name and the present address.
    pub fn replace_imports(self, mut with: impl FnMut(&[u8], usize) -> Option<usize>) {
        // SAFETY: what is no number is a name.
        self.each_import(
            |_, function, present| if function >> 16 == 0 { None } else { with(unsafe { CStr::from_ptr(function as *const _) }.to_bytes(), present) },
        );
    }

    /// The same for the functions of one DLL. `with` gets what `GetProcAddress` takes for the function: its name or its number.
    pub fn replace_imports_of(self, dll: &str, mut with: impl FnMut(usize) -> Option<usize>) {
        self.each_import(|own, function, _| if own.eq_ignore_ascii_case(dll.as_bytes()) { with(function) } else { None });
    }

    /// Calls `with` for each imported function: the DLL's name, the function's name or number, and the present address.
    pub fn each_import(self, mut with: impl FnMut(&[u8], usize, usize) -> Option<usize>) {
        let table = self.field(144) as usize;
        if table == 0 {
            return;
        }
        // SAFETY: the import table of a mapped image: descriptors up to one without a name, each with two lists of the same length that end with a zero.
        unsafe {
            let mut descriptor = (self.base + table) as *const [u32; 5];
            while (*descriptor)[3] != 0 {
                let [names, _, _, dll, slots] = *descriptor;
                let dll = CStr::from_ptr((self.base + dll as usize) as *const _).to_bytes();
                let mut name = (self.base + names as usize) as *const usize;
                let mut slot = (self.base + slots as usize) as *mut usize;
                while names != 0 && *name != 0 {
                    let function = if *name >> 63 == 0 { self.base + *name + 2 } else { *name & 0xFFFF };
                    if let Some(function) = with(dll, function, *slot) {
                        write(slot, function);
                    }
                    name = name.add(1);
                    slot = slot.add(1);
                }
                descriptor = descriptor.add(1);
            }
        }
    }
}

/// Whether the DLL in this file, which is not loaded, exports a function of this name.
pub fn exports(file: &[u8], name: &[u8]) -> bool {
    let number = |at: usize| Some(u32::from_le_bytes(file.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize);
    let find = || {
        let header = number(0x3C)?;
        if file.get(header..header.checked_add(4)?)? != b"PE\0\0" {
            return None;
        }
        let (sections, options) = (number(header + 4)? >> 16, number(header + 20)? & 0xFFFF);
        let in_file = |address: usize| {
            (0..sections).find_map(|i| {
                let section = header + 24 + options + 40 * i;
                let (start, size, at) = (number(section + 12)?, number(section + 16)?, number(section + 20)?);
                address.checked_sub(start).filter(|&inside| inside < size).map(|inside| at + inside)
            })
        };
        let table = in_file(number(header + 24 + 112)?)?;
        let (count, names) = (number(table + 24)?, in_file(number(table + 32)?)?);
        let is_it = |i| {
            let text = in_file(number(names + 4 * i)?)?;
            let own = file.get(text..text + name.len() + 1)?;
            Some(own.starts_with(name) && own.ends_with(&[0]))
        };
        Some((0..count.min(1 << 16)).any(|i| is_it(i).unwrap_or_default()))
    };
    find().unwrap_or_default()
}

/// # Safety
/// `slot` lies in the tables of a mapped image, which nothing else writes to now.
pub unsafe fn write<T>(slot: *mut T, value: T) {
    let (size, mut old) = (size_of::<T>(), 0);
    // SAFETY: as promised by the caller, and made writable first.
    unsafe {
        if VirtualProtect(slot.cast(), size, PAGE_READWRITE, &mut old) != 0 {
            slot.write(value);
            VirtualProtect(slot.cast(), size, old, &mut old);
        }
    }
}
