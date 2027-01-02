//! A `mods` folder for cnf.
//!
//! `cnf.exe` imports `avrt.dll`, a DLL of Windows, by name only, and Windows looks for it beside the program first. This DLL takes that place: it passes
//! every call on to Windows' own `avrt.dll` ([`system`]) and, before the program's first instruction runs, loads each `.dll` and `.asi` file of the
//! `mods` folder beside it. It waits for the game ([`game`]) and shows it to the mods in the way they expect ([`view`]).

use std::ffi::{OsString, c_void};
use std::io::{Error, Write as _};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

mod first;
mod game;
mod gaps;
mod keys;
mod lock;
mod memory;
mod moved;
mod pe;
mod slot;
mod storage;
mod system;
mod view;

/// The only program mods are loaded into. Any other program in the same folder that imports `avrt.dll` just gets Windows' functions.
const PROGRAM: &str = "cnf.exe";
const MODS: &str = "mods";
const LOG: &str = "mods.log";
/// VISE, a loader for mods of its own. It is installed next to `cnf.exe`, where its [`XINPUT`] starts it, and takes its plugins from `plugins` there.
const VISE: &str = "vise_core.dll";
/// The one DLL of Windows that cnf imports whose place a mod may take. Next to `cnf.exe` Windows sees to that, in the `mods` folder [`game::take_imports`].
const XINPUT: &str = "xinput1_4.dll";
/// Mods that load the `.asi` files beside them themselves.
const PLUGIN_LOADERS: [&str; 1] = ["vicehook.dll"];
/// `.asi` files that are loaded at once all the same. VI Interiors raises the game's limit for models, which the game has already read when ViceHook
/// loads its plugins.
const EARLY: [&str; 1] = ["addon-packs.asi"];

const DLL_PROCESS_ATTACH: u32 = 1;

/// The folder the log lies in.
static HOME: OnceLock<PathBuf> = OnceLock::new();

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleFileNameW(module: usize, name: *mut u16, size: u32) -> u32;
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
}

/// Called by Windows when the DLL is loaded.
#[unsafe(no_mangle)]
pub extern "system" fn DllMain(module: *mut c_void, reason: u32, _reserved: *mut c_void) -> i32 {
    if reason == DLL_PROCESS_ATTACH {
        // A panic must not leave this function; without mods the program still starts.
        let _ = std::panic::catch_unwind(|| {
            if is_program()
                && let Some(dir) = folder_of(module)
            {
                load_mods(&dir);
            }
        });
    }
    1
}

fn is_program() -> bool {
    std::env::current_exe().is_ok_and(|path| path.file_name().is_some_and(|name| name.eq_ignore_ascii_case(PROGRAM)))
}

/// The folder a loaded module lies in.
fn folder_of(module: *mut c_void) -> Option<PathBuf> {
    let mut name = vec![0u16; 32_768];
    // SAFETY: a loaded module, and a buffer of the size given.
    let len = unsafe { GetModuleFileNameW(module as usize, name.as_mut_ptr(), name.len() as u32) } as usize;
    if len == 0 || len >= name.len() {
        return None;
    }
    PathBuf::from(OsString::from_wide(&name[..len])).parent().map(Path::to_path_buf)
}

/// Loads the mods of `dir\mods` and writes what happened to `dir\mods.log`. Without that folder nothing is done, unless VISE is there.
fn load_mods(dir: &Path) {
    let mods = dir.join(MODS);
    let entries = std::fs::read_dir(&mods);
    let vise = [VISE, XINPUT].iter().all(|name| dir.join(name).is_file());
    if entries.is_err() && !vise {
        return;
    }
    let files = entries.into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.is_file());
    let (mut now, plugins) = without_plugins(mods_in_order(files));
    let _ = std::fs::write(dir.join(LOG), format!("cnf-loader {}\n", env!("CARGO_PKG_VERSION")));
    let _ = HOME.set(dir.to_path_buf());
    view::watch(dir, &mods);
    game::fill_gaps(dir);
    let exports = game::exports();
    let first = now.iter().position(|path| first::is_first(path)).map(|at| now.remove(at));
    let rest = Rest { dir: dir.to_path_buf(), now, plugins, exports, vise };
    let rest = match first {
        Some(path) if load_and_log(dir, &path) => first::wait(&path, rest),
        _ => Some(rest),
    };
    if let Some(rest) = rest {
        rest.load(|_| true, "");
    }
}

/// The mods that are not loaded yet.
struct Rest {
    dir: PathBuf,
    now: Vec<PathBuf>,
    /// `.asi` files that a mod among them may load itself.
    plugins: Vec<PathBuf>,
    /// What cnf's DLLs exported before the first mod.
    exports: Vec<usize>,
    /// Whether VISE is there. It is loaded by its own DLL.
    vise: bool,
}

impl Rest {
    /// Loads those that `may` be loaded, which the mod `by` has decided. Whether VISE is one of them.
    fn load(self, may: impl Fn(&Path) -> bool, by: &str) -> bool {
        let dir = &self.dir;
        let may = |path: &Path| {
            let may = may(path);
            if !may {
                log(dir, &format!("{}: left out by {by}", name_of(path)));
            }
            may
        };
        let vise = self.vise && may(&dir.join(VISE));
        if vise {
            log(dir, &format!("{VISE}: next to {PROGRAM}, started by {XINPUT}"));
        }
        let mut plugin_loader = None;
        for path in self.now.iter().filter(|path| may(path)) {
            let loaded = load_and_log(dir, path);
            if loaded && is_plugin_loader(path) {
                plugin_loader = Some(name_of(path));
            }
            if loaded && name_of(path).eq_ignore_ascii_case(XINPUT) {
                game::take_imports(XINPUT, path);
            }
        }
        // One that loads the plugins itself asks nobody: it is left out with them, or takes all.
        for path in &self.plugins {
            match &plugin_loader {
                Some(loader) => log(dir, &format!("{}: left to {loader}", name_of(path))),
                None if may(path) => {
                    load_and_log(dir, path);
                }
                None => {}
            }
        }
        game::follow_exports(&self.exports);
        game::watch();
        vise
    }
}

fn load_and_log(dir: &Path, path: &Path) -> bool {
    let table = game::table_function();
    let result = load(path);
    log(dir, &format!("{}: {}", name_of(path), result.as_ref().map_or_else(|error| format!("not loaded: {error}"), |()| "loaded".to_owned())));
    let now = game::table_function();
    if now != table
        && let Some(path) = view::knows_cnf(now)
    {
        log(dir, &format!("{}: finds the game by itself", name_of(&path)));
    }
    result.is_ok()
}

/// Adds a line to the log, from anywhere.
fn note(line: &str) {
    if let Some(dir) = HOME.get() {
        log(dir, line);
    }
}

/// Adds a line to the log in `dir`.
fn log(dir: &Path, line: &str) {
    if let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(dir.join(LOG)) {
        let _ = writeln!(file, "{line}");
    }
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn is_plugin_loader(path: &Path) -> bool {
    PLUGIN_LOADERS.iter().any(|name| name_of(path).eq_ignore_ascii_case(name))
}

/// The mods to load first, and the `.asi` files a mod among them loads itself once it is there.
fn without_plugins(mods: Vec<PathBuf>) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let has_loader = mods.iter().any(|path| is_plugin_loader(path));
    let is_early = |path: &Path| EARLY.iter().any(|name| name_of(path).eq_ignore_ascii_case(name));
    mods.into_iter().partition(|path| !(has_loader && path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("asi"))) || is_early(path))
}

/// The `.dll` and `.asi` files among `files`, sorted by name without regard to case.
fn mods_in_order(files: impl Iterator<Item = PathBuf>) -> Vec<PathBuf> {
    let is_mod = |path: &PathBuf| path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("dll") || ext.eq_ignore_ascii_case("asi"));
    let mut mods: Vec<PathBuf> = files.filter(is_mod).collect();
    mods.sort_by_key(|path| path.file_name().map(|name| name.to_string_lossy().to_lowercase()));
    mods
}

/// A path as Windows takes it.
fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// Loads one DLL for as long as the process runs.
fn load(path: &Path) -> Result<(), Error> {
    let name = wide(path);
    // SAFETY: a path that ends with a zero.
    if unsafe { LoadLibraryW(name.as_ptr()) }.is_null() { Err(Error::last_os_error()) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_dll_and_asi_files_sorted_by_name() {
        let files = ["b.asi", "c.dll", "A.DLL", "off.dll.disabled", "c.ini", "dll"];
        let mods = mods_in_order(files.into_iter().map(PathBuf::from));
        assert_eq!(mods, ["A.DLL", "b.asi", "c.dll"].map(PathBuf::from));
    }

    #[test]
    fn plugins_wait_for_the_mod_that_loads_them() {
        let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
        let (now, plugins) = without_plugins(paths(&["a.asi", "b.dll", "ViceHook.dll"]));
        assert_eq!((now, plugins), (paths(&["b.dll", "ViceHook.dll"]), paths(&["a.asi"])));
        let (now, plugins) = without_plugins(paths(&["a.asi", "Addon-Packs.asi", "ViceHook.dll"]));
        assert_eq!((now, plugins), (paths(&["Addon-Packs.asi", "ViceHook.dll"]), paths(&["a.asi"])));
        let (now, plugins) = without_plugins(paths(&["a.asi", "b.dll"]));
        assert_eq!((now, plugins), (paths(&["a.asi", "b.dll"]), paths(&[])));
    }
}
