//! What mods see of the game.
//!
//! Most mods were made for larp and its descendants, where the game is a loaded DLL named `larp-image-<hash>.dll`. They look for it among the modules of the
//! process, in its memory, or wait for Windows to report it. Under cnf it is none of that. So each mod gets functions of this file in the place of the ones
//! of Windows it asks with ([`function`]): they answer as Windows does, and for the game as Windows does under larp. cnf itself is not touched.

use std::collections::HashSet;
use std::ffi::{CStr, OsStr, c_void};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use crate::keys;
use crate::memory::{Region, region_of};
use crate::pe::Image;

type Handle = *mut c_void;

/// `UNICODE_STRING`.
#[repr(C)]
struct Text {
    bytes: u16,
    room: u16,
    text: *const u16,
}

/// `LDR_DLL_NOTIFICATION_DATA`.
#[repr(C)]
struct Report {
    flags: u32,
    path: *const Text,
    name: *const Text,
    base: usize,
    size: u32,
}

type Watcher = unsafe extern "system" fn(u32, *const Report, *mut c_void);

/// `MODULEINFO`.
#[repr(C)]
struct ModuleInfo {
    base: usize,
    size: u32,
    entry: usize,
}

/// `MODULEENTRY32`, with characters of type `C`.
#[repr(C)]
struct ModuleEntry<C> {
    record_size: u32,
    id: u32,
    process: u32,
    global_uses: u32,
    uses: u32,
    base: usize,
    size: u32,
    module: usize,
    name: [C; 256],
    path: [C; 260],
}

const LOADED: u32 = 1;
const MEM_PRIVATE: u32 = 0x2_0000;
const MEM_IMAGE: u32 = 0x100_0000;
const FROM_ADDRESS: u32 = 4;
const UNCHANGED_COUNT: u32 = 2;
const NO_MORE_FILES: u32 = 18;
const INSUFFICIENT_BUFFER: u32 = 122;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcessId() -> u32;
    fn GetLastError() -> u32;
    fn GetModuleFileNameA(module: usize, out: *mut u8, room: u32) -> u32;
    fn GetModuleFileNameW(module: usize, out: *mut u16, room: u32) -> u32;
    fn GetModuleHandleA(name: *const u8) -> usize;
    fn GetModuleHandleExA(flags: u32, what: *const u8, out: *mut usize) -> i32;
    fn GetModuleHandleExW(flags: u32, what: *const u16, out: *mut usize) -> i32;
    fn GetModuleHandleW(name: *const u16) -> usize;
    fn GetProcAddress(module: usize, name: *const u8) -> usize;
    fn GetProcessId(process: Handle) -> u32;
    fn K32EnumProcessModules(process: Handle, out: *mut usize, room: u32, needed: *mut u32) -> i32;
    fn K32EnumProcessModulesEx(process: Handle, out: *mut usize, room: u32, needed: *mut u32, filter: u32) -> i32;
    fn K32GetModuleBaseNameA(process: Handle, module: usize, out: *mut u8, room: u32) -> u32;
    fn K32GetModuleBaseNameW(process: Handle, module: usize, out: *mut u16, room: u32) -> u32;
    fn K32GetModuleFileNameExA(process: Handle, module: usize, out: *mut u8, room: u32) -> u32;
    fn K32GetModuleFileNameExW(process: Handle, module: usize, out: *mut u16, room: u32) -> u32;
    fn K32GetModuleInformation(process: Handle, module: usize, out: *mut ModuleInfo, size: u32) -> i32;
    fn Module32First(snapshot: Handle, out: *mut ModuleEntry<u8>) -> i32;
    fn Module32FirstW(snapshot: Handle, out: *mut ModuleEntry<u16>) -> i32;
    fn Module32Next(snapshot: Handle, out: *mut ModuleEntry<u8>) -> i32;
    fn Module32NextW(snapshot: Handle, out: *mut ModuleEntry<u16>) -> i32;
    fn SetLastError(error: u32);
    fn VirtualQuery(address: *const c_void, out: *mut Region, size: usize) -> usize;
    fn VirtualQueryEx(process: Handle, address: *const c_void, out: *mut Region, size: usize) -> usize;
    fn WideCharToMultiByte(page: u32, flags: u32, text: *const u16, length: i32, out: *mut u8, room: i32, other: *const u8, used: *mut i32) -> i32;
}

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn LdrRegisterDllNotification(flags: u32, watcher: Watcher, context: *mut c_void, cookie: *mut usize) -> i32;
    fn LdrUnregisterDllNotification(cookie: usize) -> i32;
}

/// How the paths of mods begin, in lower case: the mods folder, the one for temporary files, from which a plugin loader may run copies, and VISE with the
/// folder of its plugins next to the program.
static PLACES: OnceLock<[String; 4]> = OnceLock::new();
/// A mod that stands for a DLL of Windows, with the DLL's name.
static REPLACED: OnceLock<(&str, usize)> = OnceLock::new();
/// Mods that find the game under cnf by themselves. They do what cnf needs then, so they are not told of it.
static KNOW_CNF: Mutex<Vec<usize>> = Mutex::new(Vec::new());
/// The folder of the loader.
static HOME: OnceLock<PathBuf> = OnceLock::new();
static GAME: OnceLock<Game> = OnceLock::new();
/// Mods that want to know of loaded DLLs: cookie, function and context.
static WATCHERS: Mutex<Vec<(usize, Watcher, usize)>> = Mutex::new(Vec::new());
/// Module snapshots in which the game has been given.
static SNAPSHOTS: Mutex<Option<HashSet<usize>>> = Mutex::new(None);

struct Game {
    base: usize,
    size: usize,
    entry: usize,
    name: Names,
    path: Names,
}

/// A text as the two kinds of functions take it, without the zero at its end.
struct Names {
    wide: Vec<u16>,
    narrow: Vec<u8>,
}

impl Names {
    fn new(text: &OsStr) -> Self {
        let wide: Vec<u16> = text.encode_wide().collect();
        let length = wide.len() as i32;
        let mut narrow = vec![0; 4 * wide.len()];
        // SAFETY: a text and a buffer of the lengths given; page 0 is the one of the system.
        let used =
            unsafe { WideCharToMultiByte(0, 0, wide.as_ptr(), length, narrow.as_mut_ptr(), narrow.len() as i32, std::ptr::null(), std::ptr::null_mut()) };
        narrow.truncate(used.max(0) as usize);
        Self { wide, narrow }
    }
}

impl Game {
    fn holds(&self, address: usize) -> bool {
        (self.base..self.base + self.size).contains(&address)
    }

    /// Whether Windows would take `name` for the game's DLL.
    fn is_named(&self, name: &str) -> bool {
        let own = String::from_utf16_lossy(&self.name.wide);
        let same = |text: &str| text.eq_ignore_ascii_case(&own) || own.strip_suffix(".dll").is_some_and(|stem| text.eq_ignore_ascii_case(stem));
        same(name) || name.eq_ignore_ascii_case(&String::from_utf16_lossy(&self.path.wide))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

fn is_own(process: Handle) -> bool {
    // SAFETY: plain calls.
    unsafe { GetProcessId(process) == GetCurrentProcessId() }
}

/// The game, if `module` is it.
fn game_at(module: usize) -> Option<&'static Game> {
    GAME.get().filter(|game| game.base == module)
}

/// The DLL or program `address` lies in, 0 if none. The game is in none.
pub fn module_of(address: usize) -> usize {
    let mut module = 0;
    // SAFETY: an address that is only looked up.
    unsafe { GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_COUNT, address as *const u16, &mut module) };
    module
}

/// The mod with this function finds the game by itself. Returns its path.
pub fn knows_cnf(function: usize) -> Option<PathBuf> {
    let module = module_of(function);
    let path = file_of(module)?;
    lock(&KNOW_CNF).push(module);
    Some(path)
}

/// The path of a loaded DLL. None for 0.
pub fn file_of(module: usize) -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    // SAFETY: a loaded DLL, and a buffer of the size given.
    let length = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) };
    (module != 0).then(|| PathBuf::from(String::from_utf16_lossy(&path[..length as usize])))
}

/// Writes a line on the mod this function is of into the log.
pub fn note(function: usize, text: &str) {
    let path = file_of(module_of(function)).unwrap_or_default();
    if let (Some(home), Some(name)) = (HOME.get(), path.file_name()) {
        crate::log(home, &format!("{}: {text}", name.to_string_lossy()));
    }
}

/// Mods that ask for the DLL of this name get `module`.
pub fn replaced(name: &'static str, module: usize) {
    let _ = REPLACED.set((name, module));
}

/// From now on each DLL that is loaded from one of the [`PLACES`] gets this file's functions, before its own code runs.
pub fn watch(home: &Path, mods: &Path) {
    let lower = |path: &Path| path.to_string_lossy().trim_end_matches('\\').to_lowercase();
    let folder = |path: &Path| format!("{}\\", lower(path));
    let _ = PLACES.set([folder(mods), folder(&std::env::temp_dir()), folder(&home.join("plugins")), lower(&home.join(crate::VISE))]);
    let _ = HOME.set(home.to_path_buf());
    let mut cookie = 0;
    // SAFETY: a function that stays loaded: Windows never unloads a DLL the program itself imports.
    unsafe { LdrRegisterDllNotification(0, on_load, std::ptr::null_mut(), &mut cookie) };
}

/// Called by Windows for each loaded DLL, when its imports are set and before its `DllMain`.
unsafe extern "system" fn on_load(reason: u32, report: *const Report, _: *mut c_void) {
    if reason != LOADED {
        return;
    }
    let _ = std::panic::catch_unwind(|| {
        // SAFETY: Windows gives a report with a path, and the DLL is mapped.
        unsafe {
            let path = &*(*report).path;
            let path = String::from_utf16_lossy(std::slice::from_raw_parts(path.text, usize::from(path.bytes) / 2)).to_lowercase();
            if PLACES.get().is_some_and(|places| places.iter().any(|place| path.starts_with(place)))
                && let Some(image) = Image::at((*report).base)
            {
                image.replace_imports(|name, _| function(name));
            }
        }
    });
}

/// The game is there and about to begin: from now on mods see it, and those that wait for it are told.
pub fn show(base: usize, image: Image) {
    let name = name_of(image);
    let Some(home) = HOME.get() else {
        return;
    };
    let path = file_for(&home.join("cnf-loader").join(&name));
    let game = Game { base, size: image.size(), entry: image.entry(), name: Names::new(OsStr::new(&name)), path: Names::new(path.as_os_str()) };
    if GAME.set(game).is_err() {
        return;
    }
    crate::log(home, &format!("game: at {base:#x}, shown to mods as {name}"));
    let Some(game) = GAME.get() else {
        return;
    };
    let text = |wide: &Vec<u16>| Text { bytes: 2 * wide.len() as u16, room: 2 * wide.len() as u16, text: wide.as_ptr() };
    let (path, name) = (text(&game.path.wide), text(&game.name.wide));
    let report = Report { flags: 0, path: &path, name: &name, base, size: game.size as u32 };
    let watchers = lock(&WATCHERS).clone();
    let know_cnf = lock(&KNOW_CNF).clone();
    for (_, watcher, context) in watchers {
        if know_cnf.contains(&module_of(watcher as usize)) {
            continue;
        }
        // SAFETY: a function a mod has registered for this, with its context and a report as Windows gives it.
        unsafe { watcher(LOADED, &report, context as *mut c_void) };
    }
}

/// The name larp gives the game's DLL. Its hash is known for build 1.0.2.1 only; another build gets the two numbers that tell builds apart.
fn name_of(image: Image) -> String {
    match (image.time_stamp(), image.size()) {
        (0x6AF7_83D4, 0x0B06_D000) => "larp-image-b99f876b74d4a77f.dll".to_owned(),
        (stamp, size) => format!("larp-image-{stamp:08x}{size:08x}.dll"),
    }
}

/// The game's file under the name mods expect: a second name of the same file, or a copy where that is not possible. If neither can be made, the game's file.
fn file_for(file: &Path) -> PathBuf {
    let Some(game) = game_file() else {
        return file.to_path_buf();
    };
    let state = |path: &Path| std::fs::metadata(path).ok().map(|data| (data.len(), data.modified().ok()));
    if state(file).is_some() && state(file) == state(&game) {
        return file.to_path_buf();
    }
    let _ = file.parent().map(std::fs::create_dir_all);
    let _ = std::fs::remove_file(file);
    let made = std::fs::hard_link(&game, file).is_ok() || std::fs::copy(&game, file).is_ok();
    if made { file.to_path_buf() } else { game }
}

/// The game's file: the first `.exe` cnf was started with, or the one it has kept.
fn game_file() -> Option<PathBuf> {
    let is_program = |path: &PathBuf| path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("exe")) && path.is_file();
    std::env::args_os().skip(1).map(PathBuf::from).find(is_program).or_else(|| {
        let kept = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("cnf").join("game.txt");
        Some(PathBuf::from(std::fs::read_to_string(kept).ok()?.trim())).filter(is_program)
    })
}

/// The function a mod gets in the place of the one of this name.
fn function(name: &[u8]) -> Option<usize> {
    let function = match name {
        b"GetModuleFileNameA" => file_name_a as *const (),
        b"GetModuleFileNameW" => file_name_w as *const (),
        b"GetModuleHandleA" => handle_a as *const (),
        b"GetModuleHandleExA" => handle_ex_a as *const (),
        b"GetModuleHandleExW" => handle_ex_w as *const (),
        b"GetModuleHandleW" => handle_w as *const (),
        b"GetProcAddress" => address_of as *const (),
        b"VirtualQuery" => query as *const (),
        b"VirtualQueryEx" => query_ex as *const (),
        _ => return asked_for(name),
    };
    Some(function as usize)
}

/// The same for a mod that asks for the function while it runs. The ones above are left out: a mod that asks for one of them may want to change Windows' own.
fn asked_for(name: &[u8]) -> Option<usize> {
    let function = match name {
        b"EnumProcessModules" | b"K32EnumProcessModules" => modules as *const (),
        b"EnumProcessModulesEx" | b"K32EnumProcessModulesEx" => modules_ex as *const (),
        b"GetModuleBaseNameA" | b"K32GetModuleBaseNameA" => base_name_a as *const (),
        b"GetModuleBaseNameW" | b"K32GetModuleBaseNameW" => base_name_w as *const (),
        b"GetModuleFileNameExA" | b"K32GetModuleFileNameExA" => file_name_ex_a as *const (),
        b"GetModuleFileNameExW" | b"K32GetModuleFileNameExW" => file_name_ex_w as *const (),
        b"GetModuleInformation" | b"K32GetModuleInformation" => information as *const (),
        b"LdrRegisterDllNotification" => register as *const (),
        b"LdrUnregisterDllNotification" => unregister as *const (),
        b"Module32First" => first_a as *const (),
        b"Module32FirstW" => first_w as *const (),
        b"Module32Next" => next_a as *const (),
        b"Module32NextW" => next_w as *const (),
        _ => return keys::function(name),
    };
    Some(function as usize)
}

/// Writes `text` with a zero at its end, as Windows' functions for names do: cut if there is no room.
unsafe fn give<C: Copy + Default>(text: &[C], out: *mut C, room: u32) -> u32 {
    let room = room as usize;
    if out.is_null() || room == 0 {
        return 0;
    }
    let length = text.len().min(room - 1);
    let cut = length < text.len();
    // SAFETY: the caller's buffer has room for that many characters.
    unsafe {
        out.copy_from_nonoverlapping(text.as_ptr(), length);
        out.add(length).write(C::default());
        SetLastError(if cut { INSUFFICIENT_BUFFER } else { 0 });
    }
    if cut { room as u32 } else { length as u32 }
}

// The functions. Each has the arguments of the one of Windows it stands for and passes them on to it.

unsafe extern "system" fn file_name_a(module: usize, out: *mut u8, room: u32) -> u32 {
    // SAFETY: the caller's arguments.
    unsafe { game_at(module).map_or_else(|| GetModuleFileNameA(module, out, room), |game| give(&game.path.narrow, out, room)) }
}

unsafe extern "system" fn file_name_w(module: usize, out: *mut u16, room: u32) -> u32 {
    // SAFETY: the caller's arguments.
    unsafe { game_at(module).map_or_else(|| GetModuleFileNameW(module, out, room), |game| give(&game.path.wide, out, room)) }
}

unsafe extern "system" fn file_name_ex_a(process: Handle, module: usize, out: *mut u8, room: u32) -> u32 {
    let game = game_at(module).filter(|_| is_own(process));
    // SAFETY: the caller's arguments.
    unsafe { game.map_or_else(|| K32GetModuleFileNameExA(process, module, out, room), |game| give(&game.path.narrow, out, room)) }
}

unsafe extern "system" fn file_name_ex_w(process: Handle, module: usize, out: *mut u16, room: u32) -> u32 {
    let game = game_at(module).filter(|_| is_own(process));
    // SAFETY: the caller's arguments.
    unsafe { game.map_or_else(|| K32GetModuleFileNameExW(process, module, out, room), |game| give(&game.path.wide, out, room)) }
}

unsafe extern "system" fn base_name_a(process: Handle, module: usize, out: *mut u8, room: u32) -> u32 {
    let game = game_at(module).filter(|_| is_own(process));
    // SAFETY: the caller's arguments.
    unsafe { game.map_or_else(|| K32GetModuleBaseNameA(process, module, out, room), |game| give(&game.name.narrow, out, room)) }
}

unsafe extern "system" fn base_name_w(process: Handle, module: usize, out: *mut u16, room: u32) -> u32 {
    let game = game_at(module).filter(|_| is_own(process));
    // SAFETY: the caller's arguments.
    unsafe { game.map_or_else(|| K32GetModuleBaseNameW(process, module, out, room), |game| give(&game.name.wide, out, room)) }
}

unsafe extern "system" fn information(process: Handle, module: usize, out: *mut ModuleInfo, size: u32) -> i32 {
    match game_at(module) {
        Some(game) if is_own(process) && !out.is_null() && size as usize >= size_of::<ModuleInfo>() => {
            // SAFETY: the caller's record, of the size checked.
            unsafe { out.write(ModuleInfo { base: game.base, size: game.size as u32, entry: game.entry }) };
            1
        }
        // SAFETY: the caller's arguments.
        _ => unsafe { K32GetModuleInformation(process, module, out, size) },
    }
}

/// Puts the game behind the modules Windows has listed.
unsafe fn add_game(process: Handle, out: *mut usize, room: u32, needed: *mut u32) {
    if let Some(game) = GAME.get()
        && is_own(process)
        && !needed.is_null()
    {
        // SAFETY: the caller's list, written only where there is room, and its length.
        unsafe {
            let used = *needed;
            if used + 8 <= room {
                out.byte_add(used as usize).write(game.base);
            }
            *needed = used + 8;
        }
    }
}

unsafe extern "system" fn modules(process: Handle, out: *mut usize, room: u32, needed: *mut u32) -> i32 {
    // SAFETY: the caller's arguments.
    unsafe {
        let done = K32EnumProcessModules(process, out, room, needed);
        if done != 0 {
            add_game(process, out, room, needed);
        }
        done
    }
}

unsafe extern "system" fn modules_ex(process: Handle, out: *mut usize, room: u32, needed: *mut u32, filter: u32) -> i32 {
    // SAFETY: the caller's arguments.
    unsafe {
        let done = K32EnumProcessModulesEx(process, out, room, needed, filter);
        if done != 0 {
            add_game(process, out, room, needed);
        }
        done
    }
}

/// The game, or the mod that stands for a DLL of Windows, if `name` is its name.
fn named(name: &str) -> Option<usize> {
    let game = GAME.get().filter(|game| game.is_named(name)).map(|game| game.base);
    game.or_else(|| REPLACED.get().filter(|(own, _)| own.eq_ignore_ascii_case(name)).map(|&(_, module)| module))
}

/// The same for a text that ends with a zero.
unsafe fn named_w(name: *const u16) -> Option<usize> {
    if name.is_null() {
        return None;
    }
    // SAFETY: a text that ends with a zero.
    let text = unsafe { std::slice::from_raw_parts(name, (0..).take_while(|&i| *name.add(i) != 0).count()) };
    named(&String::from_utf16_lossy(text))
}

unsafe fn named_a(name: *const u8) -> Option<usize> {
    // SAFETY: a text that ends with a zero, if there is one.
    (!name.is_null()).then(|| unsafe { CStr::from_ptr(name.cast()) }).and_then(|text| named(&text.to_string_lossy()))
}

unsafe extern "system" fn handle_a(name: *const u8) -> usize {
    // SAFETY: the caller's argument.
    unsafe { named_a(name).unwrap_or_else(|| GetModuleHandleA(name)) }
}

unsafe extern "system" fn handle_w(name: *const u16) -> usize {
    // SAFETY: the caller's argument.
    unsafe { named_w(name).unwrap_or_else(|| GetModuleHandleW(name)) }
}

unsafe extern "system" fn handle_ex_a(flags: u32, what: *const u8, out: *mut usize) -> i32 {
    // SAFETY: the caller's arguments; `what` is an address, not a text, if the flag says so.
    unsafe {
        let module = if flags & FROM_ADDRESS != 0 { GAME.get().filter(|game| game.holds(what as usize)).map(|game| game.base) } else { named_a(what) };
        match module {
            Some(module) if !out.is_null() => {
                out.write(module);
                1
            }
            _ => GetModuleHandleExA(flags, what, out),
        }
    }
}

unsafe extern "system" fn handle_ex_w(flags: u32, what: *const u16, out: *mut usize) -> i32 {
    // SAFETY: the caller's arguments; `what` is an address, not a text, if the flag says so.
    unsafe {
        let module = if flags & FROM_ADDRESS != 0 { GAME.get().filter(|game| game.holds(what as usize)).map(|game| game.base) } else { named_w(what) };
        match module {
            Some(module) if !out.is_null() => {
                out.write(module);
                1
            }
            _ => GetModuleHandleExW(flags, what, out),
        }
    }
}

unsafe extern "system" fn address_of(module: usize, name: *const u8) -> usize {
    // SAFETY: the caller's arguments; a name below 0x10000 is a number.
    unsafe {
        let address = GetProcAddress(module, name);
        if address == 0 || (name as usize) < 0x1_0000 {
            return address;
        }
        asked_for(CStr::from_ptr(name.cast()).to_bytes()).unwrap_or(address)
    }
}

/// What a mod is told about an address: the memory of the game is that of a loaded DLL.
fn seen_region(address: usize) -> Option<Region> {
    let region = region_of(address)?;
    match GAME.get() {
        Some(game) if game.holds(region.base) => {
            Some(Region { allocation: game.base, kind: if region.kind == MEM_PRIVATE { MEM_IMAGE } else { region.kind }, ..region })
        }
        _ => Some(region),
    }
}

unsafe extern "system" fn query(address: *const c_void, out: *mut Region, size: usize) -> usize {
    match seen_region(address as usize) {
        Some(region) if !out.is_null() && size >= size_of::<Region>() => {
            // SAFETY: the caller's record, of the size checked.
            unsafe { out.write(region) };
            size_of::<Region>()
        }
        // SAFETY: the caller's arguments.
        _ => unsafe { VirtualQuery(address, out, size) },
    }
}

unsafe extern "system" fn query_ex(process: Handle, address: *const c_void, out: *mut Region, size: usize) -> usize {
    // SAFETY: the caller's arguments.
    unsafe { if is_own(process) { query(address, out, size) } else { VirtualQueryEx(process, address, out, size) } }
}

/// Fills a record of a module snapshot with the game, once, when Windows has no more modules.
unsafe fn add_entry<C: Copy + Default>(snapshot: Handle, out: *mut ModuleEntry<C>, name: &dyn Fn(&'static Names) -> &'static [C]) -> bool {
    let Some(game) = GAME.get() else {
        return false;
    };
    // SAFETY: the caller's record, which still holds the module before.
    let entry = unsafe {
        if GetLastError() != NO_MORE_FILES || (*out).process != GetCurrentProcessId() {
            return false;
        }
        &mut *out
    };
    if !lock(&SNAPSHOTS).get_or_insert_default().insert(snapshot as usize) {
        return false;
    }
    (entry.base, entry.module, entry.size) = (game.base, game.base, game.size as u32);
    // SAFETY: two buffers of their own lengths.
    unsafe {
        give(name(&game.name), entry.name.as_mut_ptr(), entry.name.len() as u32);
        give(name(&game.path), entry.path.as_mut_ptr(), entry.path.len() as u32);
    }
    true
}

fn begin_snapshot(snapshot: Handle) {
    if let Some(given) = lock(&SNAPSHOTS).as_mut() {
        given.remove(&(snapshot as usize));
    }
}

unsafe extern "system" fn first_a(snapshot: Handle, out: *mut ModuleEntry<u8>) -> i32 {
    begin_snapshot(snapshot);
    // SAFETY: the caller's arguments.
    unsafe { Module32First(snapshot, out) }
}

unsafe extern "system" fn first_w(snapshot: Handle, out: *mut ModuleEntry<u16>) -> i32 {
    begin_snapshot(snapshot);
    // SAFETY: the caller's arguments.
    unsafe { Module32FirstW(snapshot, out) }
}

unsafe extern "system" fn next_a(snapshot: Handle, out: *mut ModuleEntry<u8>) -> i32 {
    // SAFETY: the caller's arguments.
    unsafe { i32::from(Module32Next(snapshot, out) != 0 || add_entry(snapshot, out, &|names| &names.narrow)) }
}

unsafe extern "system" fn next_w(snapshot: Handle, out: *mut ModuleEntry<u16>) -> i32 {
    // SAFETY: the caller's arguments.
    unsafe { i32::from(Module32NextW(snapshot, out) != 0 || add_entry(snapshot, out, &|names| &names.wide)) }
}

unsafe extern "system" fn register(flags: u32, watcher: Watcher, context: *mut c_void, cookie: *mut usize) -> i32 {
    // SAFETY: the caller's arguments.
    unsafe {
        let status = LdrRegisterDllNotification(flags, watcher, context, cookie);
        if status >= 0 && !cookie.is_null() {
            lock(&WATCHERS).push((*cookie, watcher, context as usize));
        }
        status
    }
}

unsafe extern "system" fn unregister(cookie: usize) -> i32 {
    lock(&WATCHERS).retain(|&(other, ..)| other != cookie);
    // SAFETY: the caller's argument.
    unsafe { LdrUnregisterDllNotification(cookie) }
}
