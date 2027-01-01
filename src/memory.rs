//! `VirtualQuery` for mods, fast.
//!
//! Windows walks through all pages of a block that are alike to tell its size. cnf keeps the game's memory in blocks of up to a gigabyte, so one question
//! takes milliseconds, and mods ask before they read, many times in a frame. Here a large block is remembered for a moment. An answer from memory is given
//! only after Windows has said that the page asked for and the one behind it are still there with the same protection, which takes about a microsecond.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock};
use std::time::Instant;

/// `MEMORY_BASIC_INFORMATION`.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Region {
    pub base: usize,
    pub allocation: usize,
    pub first_protection: u32,
    pub partition: u16,
    pub size: usize,
    pub state: u32,
    pub protection: u32,
    pub kind: u32,
}

/// `PSAPI_WORKING_SET_EX_INFORMATION`.
#[repr(C)]
struct Page {
    address: usize,
    flags: usize,
}

struct Known {
    region: Region,
    /// When Windows was last asked for it, in milliseconds of [`now`].
    asked: AtomicU64,
}

const PAGE: usize = 0x1000;
/// Smaller blocks are not remembered: Windows is fast there.
const LARGE: usize = 1 << 20;
const BLOCKS: usize = 64;
const KEEP_MS: u64 = 1000;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn K32QueryWorkingSetEx(process: *mut c_void, pages: *mut Page, size: u32) -> i32;
    fn VirtualQuery(address: *const c_void, out: *mut Region, size: usize) -> usize;
}

static KNOWN: RwLock<Vec<Known>> = RwLock::new(Vec::new());

fn now() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// What `VirtualQuery` says about an address of this process. None if it fails.
pub fn region_of(address: usize) -> Option<Region> {
    if let Some(region) = remembered(address) {
        return Some(region);
    }
    let mut region = Region::default();
    // SAFETY: a record of the size given.
    if unsafe { VirtualQuery(address as *const c_void, &mut region, size_of::<Region>()) } == 0 {
        return None;
    }
    if region.size >= LARGE && region.protection != 0 {
        remember(region);
    }
    Some(region)
}

fn remembered(address: usize) -> Option<Region> {
    let page = address & !(PAGE - 1);
    let region = {
        let known = KNOWN.read().unwrap_or_else(|error| error.into_inner());
        let block = known.iter().find(|block| (block.region.base..block.region.base + block.region.size).contains(&page))?;
        let (asked, now) = (block.asked.load(Ordering::Relaxed), now());
        // One thread asks Windows again. The others go on with what is known until it has the answer.
        if now - asked.min(now) > KEEP_MS && block.asked.compare_exchange(asked, now, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
            return None;
        }
        block.region
    };
    let end = region.base + region.size;
    let next = if page + PAGE < end { page + PAGE } else { page };
    let mut pages = [Page { address: page, flags: 0 }, Page { address: next, flags: 0 }];
    // SAFETY: two records of the size given.
    let answered = unsafe { K32QueryWorkingSetEx(GetCurrentProcess(), pages.as_mut_ptr(), size_of_val(&pages) as u32) } != 0;
    let is_there = |page: &Page| page.flags & 1 != 0 && (page.flags >> 4) & 0x7FF == region.protection as usize;
    (answered && pages.iter().all(is_there)).then_some(Region { base: page, size: end - page, ..region })
}

fn remember(region: Region) {
    let end = region.base + region.size;
    let mut known = KNOWN.write().unwrap_or_else(|error| error.into_inner());
    // The answer begins at the page asked for. If the block is known from further down, with the same end, it still begins there.
    let same = |block: &Known| {
        let old = &block.region;
        old.base <= region.base && old.base + old.size == end && Region { base: region.base, size: region.size, ..*old } == region
    };
    if let Some(block) = known.iter().find(|block| same(block)) {
        block.asked.store(now(), Ordering::Relaxed);
        return;
    }
    known.retain(|block| block.region.base + block.region.size <= region.base || end <= block.region.base);
    if known.len() >= BLOCKS
        && let Some(oldest) = (0..known.len()).min_by_key(|&i| known[i].asked.load(Ordering::Relaxed))
    {
        known.swap_remove(oldest);
    }
    known.push(Known { region, asked: AtomicU64::new(now()) });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn VirtualAlloc(address: *const c_void, size: usize, kind: u32, protection: u32) -> *mut c_void;
        fn VirtualFree(address: *mut c_void, size: usize, kind: u32) -> i32;
        fn VirtualProtect(address: *const c_void, size: usize, protection: u32, old: *mut u32) -> i32;
    }

    fn windows(address: usize) -> Region {
        let mut region = Region::default();
        // SAFETY: a record of the size given.
        unsafe { VirtualQuery(address as *const c_void, &mut region, size_of::<Region>()) };
        region
    }

    #[test]
    fn answers_are_those_of_windows() {
        const SIZE: usize = 64 << 20;
        // SAFETY: memory of this test's own, written inside its bounds and not used after it is freed.
        unsafe {
            let base = VirtualAlloc(std::ptr::null(), SIZE, 0x3000, 0x04) as usize;
            assert_ne!(base, 0);
            (base as *mut u8).write_bytes(1, SIZE);
            let places = [0x10, 0x50_0123, 0x0, SIZE - 1, 0x7F_FFFF].map(|offset| base + offset);
            for place in places.into_iter().chain(places) {
                assert_eq!(region_of(place), Some(windows(place)), "{place:#x}");
            }
            assert!(remembered(base + 0x1234).is_some());

            let mut old = 0;
            assert_ne!(VirtualProtect((base + 0x80_0000) as *const c_void, PAGE, 0x02, &mut old), 0);
            assert_eq!(region_of(base + 0x80_0000), Some(windows(base + 0x80_0000)), "a page with another protection");
            assert_eq!(region_of(base + 0x7F_F800).map(|region| region.protection), Some(0x04), "the page before it");

            assert_ne!(VirtualFree((base + 0x200_0000) as *mut c_void, 0x10_0000, 0x4000), 0);
            assert_eq!(region_of(base + 0x200_0000), Some(windows(base + 0x200_0000)), "memory given back");
            assert_ne!(VirtualFree(base as *mut c_void, 0, 0x8000), 0);
            assert_eq!(region_of(base + 0x10), Some(windows(base + 0x10)), "no memory any more");
        }
    }

    #[test]
    fn a_large_block_is_answered_fast() {
        const SIZE: usize = 512 << 20;
        // SAFETY: as above.
        unsafe {
            let base = VirtualAlloc(std::ptr::null(), SIZE, 0x3000, 0x04) as usize;
            assert_ne!(base, 0);
            (base as *mut u8).write_bytes(1, SIZE);
            let time = |ask: &dyn Fn(usize)| {
                let start = Instant::now();
                (0..100).for_each(|i| ask(base + i * 0x1000));
                start.elapsed()
            };
            let (slow, fast) = (time(&|at| _ = std::hint::black_box(windows(at))), time(&|at| _ = std::hint::black_box(region_of(at))));
            println!("100 questions: Windows {slow:?}, here {fast:?}");
            assert!(fast * 5 < slow, "Windows {slow:?}, here {fast:?}");
            VirtualFree(base as *mut c_void, 0, 0x8000);
        }
    }
}
