//! Reads from memory on a queue for files.
//!
//! The game reads its packages with DirectStorage, and cnf gives each of its queues one kind of source: files or memory. For a file a mod adds on its own,
//! outside of a package, the game asks a queue for files to take what it has in memory already. Other launchers do that; cnf ends the program. Here such a
//! request is served at once: what is not packed is copied, and the rest goes to a queue for memory, which is cnf's as well.

use std::ffi::{c_char, c_void};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::pe::{self, Image};

const NAME: &[u8] = b"DStorageGetFactory";

/// The places of the functions in the objects' tables.
const CREATE_STATUS: usize = 5;
const CREATE_QUEUE: usize = 10;
const ENQUEUE: usize = 3;
const ENQUEUE_STATUS: usize = 4;
const SUBMIT: usize = 6;
const IS_COMPLETE: usize = 3;
const RESULT: usize = 4;

/// The option of a request whose source is memory.
const FROM_MEMORY: u64 = 1 << 22;
/// The same as a queue's kind.
const MEMORY: u64 = 1;

type Id = [u32; 4];
type Out = *mut *mut Object;

/// An object of an interface: the address of its table.
#[repr(C)]
struct Object {
    table: *mut usize,
}

/// What a queue is made from.
#[repr(C)]
struct Queue {
    source: u64,
    capacity: u16,
    priority: i8,
    name: *const c_char,
    one: u64,
}

/// What the game asks a queue for.
#[repr(C)]
struct Request {
    options: u64,
    to: *mut u8,
    _page: u64,
    to_size: u32,
    /// An address, or a file.
    from: *const u8,
    _offset: u64,
    from_size: u32,
}

type GetFactory = unsafe extern "system" fn(*const Id, Out) -> i32;
type CreateStatus = unsafe extern "system" fn(*mut Object, u32, *const c_char, *const Id, Out) -> i32;
type CreateQueue = unsafe extern "system" fn(*mut Object, *const Queue, *const Id, Out) -> i32;
type Enqueue = unsafe extern "system" fn(*mut Object, *const Request);
type EnqueueStatus = unsafe extern "system" fn(*mut Object, *mut Object, u32);
type Submit = unsafe extern "system" fn(*mut Object);
type IsComplete = unsafe extern "system" fn(*mut Object, u32) -> bool;
type ResultOf = unsafe extern "system" fn(*mut Object, u32) -> i32;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn Sleep(milliseconds: u32);
}

/// cnf's own functions, in the places of which those here stand.
static GET_FACTORY: AtomicUsize = AtomicUsize::new(0);
static OWN_STATUS: AtomicUsize = AtomicUsize::new(0);
static OWN_QUEUE: AtomicUsize = AtomicUsize::new(0);
static OWN_ENQUEUE: AtomicUsize = AtomicUsize::new(0);

static KNOWN: Mutex<Known> = Mutex::new(Known { factory: 0, queue_id: None, status_id: None, for_memory: Vec::new() });
/// Ours: a queue for memory and a status with one entry. Locked as long as a request is in it.
static OURS: Mutex<Option<(usize, usize)>> = Mutex::new(None);

struct Known {
    factory: usize,
    /// What the game asks for by its queues and statuses.
    queue_id: Option<Id>,
    status_id: Option<Id>,
    /// The game's own queues for memory.
    for_memory: Vec<usize>,
}

/// An entry in cnf's list of the functions it has for the game.
#[repr(C)]
#[derive(Clone, Copy)]
struct Entry {
    dll: *const u8,
    dll_length: usize,
    name: *const u8,
    name_length: usize,
    function: usize,
}

/// Puts [`get_factory`] into cnf's list. Called before cnf's own code runs, which gives the game its functions from that list later. So the functions here
/// come right before cnf's: plugins of VISE take the same places after that, and ask for memory themselves when they have a texture of a mod. In a cnf in
/// which the entry is not found, all stays as it is.
pub fn watch(program: Image) -> bool {
    let Some(entry) = find(program) else {
        return false;
    };
    // SAFETY: `find` has seen an entry there.
    unsafe {
        GET_FACTORY.store((*entry).function, Ordering::Release);
        pe::write(&raw mut (*entry).function, get_factory as *const () as usize);
    }
    true
}

fn find(program: Image) -> Option<*mut Entry> {
    let code = program.section(b".text")?.as_ptr_range();
    let texts = program.section(b".rdata")?.as_ptr_range();
    let is_it = |entry: &Entry| {
        let inside = |text: *const u8| texts.contains(&text) && texts.contains(&text.wrapping_add(NAME.len()));
        entry.name_length == NAME.len()
            && code.contains(&(entry.function as *const u8))
            && inside(entry.name)
            // SAFETY: inside the section.
            && unsafe { std::slice::from_raw_parts(entry.name, NAME.len()) } == NAME
    };
    [&b".data"[..], b".rdata"].into_iter().filter_map(|name| program.filled(name)).find_map(|data| {
        let places = (data.len() / 8).saturating_sub(size_of::<Entry>() / 8 - 1);
        // SAFETY: inside the section, which begins at a page. Any bytes are numbers.
        (0..places)
            .map(|place| unsafe { data.as_ptr().cast::<usize>().add(place) }.cast::<Entry>())
            .find(|&entry| is_it(unsafe { &*entry }))
            .map(<*const Entry>::cast_mut)
    })
}

/// The function in a place of an object's table.
///
/// # Safety
/// An object of cnf with as many places, and the type of that function.
unsafe fn function<F: Copy>(object: *mut Object, place: usize) -> F {
    // SAFETY: as promised by the caller.
    unsafe { (&raw const *(*object).table.add(place)).cast::<F>().read() }
}

/// Puts `own` into that place, for all objects with this table. `kept` gets what was there. A function another mod has put before it stays.
///
/// # Safety
/// As for [`function`].
unsafe fn replace(object: *mut Object, place: usize, own: usize, kept: &AtomicUsize) {
    // SAFETY: as promised by the caller.
    unsafe {
        let slot = (*object).table.add(place);
        let present = slot.read();
        let _ = kept.compare_exchange(0, present, Ordering::AcqRel, Ordering::Acquire);
        if present != own && present == kept.load(Ordering::Acquire) {
            pe::write(slot, own);
        }
    }
}

fn known() -> std::sync::MutexGuard<'static, Known> {
    KNOWN.lock().unwrap_or_else(|e| e.into_inner())
}

unsafe extern "system" fn get_factory(id: *const Id, out: Out) -> i32 {
    // SAFETY: cnf's function with the game's arguments, and the object it gives.
    unsafe {
        let result = std::mem::transmute::<usize, GetFactory>(GET_FACTORY.load(Ordering::Acquire))(id, out);
        if result >= 0 && !out.is_null() && !(*out).is_null() {
            known().factory = *out as usize;
            replace(*out, CREATE_STATUS, create_status as *const () as usize, &OWN_STATUS);
            replace(*out, CREATE_QUEUE, create_queue as *const () as usize, &OWN_QUEUE);
        }
        result
    }
}

unsafe extern "system" fn create_status(factory: *mut Object, count: u32, name: *const c_char, id: *const Id, out: Out) -> i32 {
    // SAFETY: cnf's function with the game's arguments.
    unsafe {
        if !id.is_null() {
            known().status_id = Some(id.read_unaligned());
        }
        std::mem::transmute::<usize, CreateStatus>(OWN_STATUS.load(Ordering::Acquire))(factory, count, name, id, out)
    }
}

unsafe extern "system" fn create_queue(factory: *mut Object, queue: *const Queue, id: *const Id, out: Out) -> i32 {
    // SAFETY: cnf's function with the game's arguments, and the object it gives.
    unsafe {
        let result = std::mem::transmute::<usize, CreateQueue>(OWN_QUEUE.load(Ordering::Acquire))(factory, queue, id, out);
        if result >= 0 && !queue.is_null() && !id.is_null() && !out.is_null() && !(*out).is_null() {
            let mut known = known();
            known.queue_id = Some(id.read_unaligned());
            // An address is used again after a queue is gone.
            known.for_memory.retain(|&other| other != *out as usize);
            if (*queue).source == MEMORY {
                known.for_memory.push(*out as usize);
            }
            replace(*out, ENQUEUE, enqueue as *const () as usize, &OWN_ENQUEUE);
        }
        result
    }
}

unsafe extern "system" fn enqueue(queue: *mut Object, request: *const Request) {
    // SAFETY: the game's request, and cnf's function with the game's arguments.
    unsafe {
        let own = std::mem::transmute::<usize, Enqueue>(OWN_ENQUEUE.load(Ordering::Acquire));
        let other_kind = !request.is_null() && (*request).options & FROM_MEMORY != 0 && !known().for_memory.contains(&(queue as usize));
        // Not in one expression: the lock has to be open again.
        if !other_kind || !std::panic::catch_unwind(|| serve(own, request)).unwrap_or_default() {
            own(queue, request);
        }
    }
}

/// Does what the request asks for and comes back when it is done. Without a queue of ours it is cnf's to answer.
unsafe fn serve(own: Enqueue, request: *const Request) -> bool {
    // SAFETY: a request of the game: both places are as large as it says. The objects are cnf's.
    unsafe {
        let asked = &*request;
        if asked.options == FROM_MEMORY {
            std::ptr::copy(asked.from, asked.to, asked.from_size.min(asked.to_size) as usize);
            return true;
        }
        let mut ours = OURS.lock().unwrap_or_else(|e| e.into_inner());
        if ours.is_none() {
            *ours = make();
        }
        let Some((queue, status)) = ours.map(|(queue, status)| (queue as *mut Object, status as *mut Object)) else {
            return false;
        };
        own(queue, request);
        function::<EnqueueStatus>(queue, ENQUEUE_STATUS)(queue, status, 0);
        function::<Submit>(queue, SUBMIT)(queue);
        let is_complete = function::<IsComplete>(status, IS_COMPLETE);
        while !is_complete(status, 0) {
            Sleep(1);
        }
        let result = function::<ResultOf>(status, RESULT)(status, 0);
        if result < 0 {
            crate::note(&format!("a file of a mod could not be read from memory (options {:#x}, error {result:#x})", asked.options));
        }
        true
    }
}

/// A queue for memory and its status.
fn make() -> Option<(usize, usize)> {
    let (factory, queue_id, status_id) = {
        let known = known();
        (known.factory as *mut Object, known.queue_id?, known.status_id?)
    };
    let name = c"cnf-loader".as_ptr();
    let (mut queue, mut status) = (std::ptr::null_mut(), std::ptr::null_mut());
    let about = Queue { source: MEMORY, capacity: 128, priority: 0, name, one: 1 };
    // SAFETY: cnf's functions with arguments like the game's.
    unsafe {
        let queue_made = std::mem::transmute::<usize, CreateQueue>(OWN_QUEUE.load(Ordering::Acquire))(factory, &about, &queue_id, &mut queue);
        let status_made = std::mem::transmute::<usize, CreateStatus>(OWN_STATUS.load(Ordering::Acquire))(factory, 1, name, &status_id, &mut status);
        (queue_made >= 0 && status_made >= 0 && !queue.is_null() && !status.is_null()).then_some((queue as usize, status as usize))
    }
}

const _: () = assert!(size_of::<*mut c_void>() == 8 && std::mem::offset_of!(Request, from) == 0x20 && std::mem::offset_of!(Request, from_size) == 0x30);

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    /// A queue as cnf's: its kind, and how many requests it got.
    #[repr(C)]
    struct TestQueue {
        object: Object,
        source: u64,
    }

    static WRONG: AtomicU32 = AtomicU32::new(0);
    static PACKED: AtomicU32 = AtomicU32::new(0);
    static ASKED: AtomicU32 = AtomicU32::new(0);

    fn object(places: &[(usize, usize)]) -> Object {
        let mut table = vec![0usize; 16];
        for &(place, function) in places {
            table[place] = function;
        }
        Object { table: Box::leak(table.into_boxed_slice()).as_mut_ptr() }
    }

    unsafe extern "system" fn factory(_: *const Id, out: Out) -> i32 {
        let made = object(&[(CREATE_STATUS, status as *const () as usize), (CREATE_QUEUE, queue as *const () as usize)]);
        // SAFETY: the test's own place.
        unsafe { *out = Box::leak(Box::new(made)) };
        0
    }

    unsafe extern "system" fn status(_: *mut Object, _: u32, _: *const c_char, _: *const Id, out: Out) -> i32 {
        unsafe extern "system" fn is_complete(_: *mut Object, _: u32) -> bool {
            ASKED.fetch_add(1, Ordering::Relaxed) > 1
        }
        unsafe extern "system" fn result(_: *mut Object, _: u32) -> i32 {
            0
        }
        let made = object(&[(IS_COMPLETE, is_complete as *const () as usize), (RESULT, result as *const () as usize)]);
        // SAFETY: as above.
        unsafe { *out = Box::leak(Box::new(made)) };
        0
    }

    unsafe extern "system" fn queue(_: *mut Object, about: *const Queue, _: *const Id, out: Out) -> i32 {
        unsafe extern "system" fn take(queue: *mut Object, request: *const Request) {
            // SAFETY: a queue and a request of the test.
            let (source, options) = unsafe { ((*queue.cast::<TestQueue>()).source, (*request).options) };
            if (source == MEMORY) != (options & FROM_MEMORY != 0) {
                WRONG.fetch_add(1, Ordering::Relaxed);
            } else if source == MEMORY {
                PACKED.fetch_add(1, Ordering::Relaxed);
            }
        }
        unsafe extern "system" fn take_status(_: *mut Object, _: *mut Object, _: u32) {}
        unsafe extern "system" fn submit(_: *mut Object) {}
        static TABLE: Mutex<usize> = Mutex::new(0);
        let mut table = TABLE.lock().unwrap();
        if *table == 0 {
            let places = [(ENQUEUE, take as *const () as usize), (ENQUEUE_STATUS, take_status as *const () as usize), (SUBMIT, submit as *const () as usize)];
            *table = object(&places).table as usize;
        }
        // SAFETY: as above.
        unsafe {
            *out = Box::leak(Box::new(TestQueue { object: Object { table: *table as *mut usize }, source: (*about).source })) as *mut TestQueue as *mut Object
        };
        0
    }

    #[test]
    fn a_queue_for_files_takes_memory_too() {
        GET_FACTORY.store(factory as *const () as usize, Ordering::Release);
        let (mut made, mut ready, mut files, mut memory) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
        let (from, mut to) = ([1u8, 2, 3, 4], [0u8; 4]);
        let about = |source| Queue { source, capacity: 128, priority: 0, name: std::ptr::null(), one: 1 };
        // SAFETY: the objects above, used as the game does.
        unsafe {
            get_factory(&[1; 4], &mut made);
            function::<CreateStatus>(made, CREATE_STATUS)(made, 1, std::ptr::null(), &[2; 4], &mut ready);
            function::<CreateQueue>(made, CREATE_QUEUE)(made, &about(0), &[3; 4], &mut files);
            function::<CreateQueue>(made, CREATE_QUEUE)(made, &about(MEMORY), &[3; 4], &mut memory);
            let mut ask = |queue, options| {
                let request = Request { options, to: to.as_mut_ptr(), _page: 0, to_size: 4, from: from.as_ptr(), _offset: 0, from_size: 4 };
                function::<Enqueue>(queue, ENQUEUE)(queue, &request);
            };
            ask(files, FROM_MEMORY);
            ask(files, FROM_MEMORY | 1);
            ask(files, 1);
            ask(memory, FROM_MEMORY);
        }
        assert_eq!(to, from);
        assert_eq!((WRONG.load(Ordering::Relaxed), PACKED.load(Ordering::Relaxed)), (0, 2));
    }
}
