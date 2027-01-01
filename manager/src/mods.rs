//! The files: cnf's folder, the loader and the mods in it.

use std::cmp::Ordering;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{Error, ErrorKind};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW};
use windows::core::{HSTRING, w};

/// The loader this program installs.
const LOADER: &[u8] = include_bytes!(env!("LOADER"));
const LOADER_FILE: &str = "avrt.dll";
const PROGRAM: &str = "cnf.exe";
const OFF: &str = ".disabled";
/// VISE lies next to `cnf.exe` and is started by its `xinput1_4.dll`. Without that file it is off; the name for it is the one VISE's own tools use.
const VISE: &str = "VISE";
const VISE_CORE: &str = "vise_core.dll";
const VISE_START: [&str; 2] = ["xinput1_4.dll.off", "xinput1_4.dll"];
/// What belongs to VISE in its download.
const VISE_PARTS: [&str; 9] = [VISE_CORE, VISE_START[1], "vise.ini", "vise-bundle.json", "plugins", "profiles", "scripts", "licenses", "mods"];
/// A name every plugin made for VISE has in it.
const VISE_PLUGIN: &[u8] = b"vise_plugin_";
/// Names of Windows' DLLs under which a mod is loaded by launchers that have no folder for mods.
const FOR_OTHERS: [&str; 6] = ["winmm.dll", "version.dll", "dinput8.dll", "dsound.dll", "winhttp.dll", "wininet.dll"];
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, PartialEq, Eq)]
pub enum Loader {
    Missing,
    /// As new as the one this program has, or newer.
    Ready(String),
    Old(String),
    /// A file of that name that is not the loader.
    Other,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Mod {
    /// The file's name without the ending that switches it off.
    pub name: String,
    pub on: bool,
    pub place: Place,
    pub version: Option<String>,
    /// What became of it when cnf last started.
    pub state: State,
}

/// Where a mod lies, seen from `cnf.exe`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Mods,
    /// Next to `cnf.exe`: VISE itself.
    Beside,
    /// `plugins` and `scripts`, for VISE.
    Plugins,
    Scripts,
}

impl Place {
    const fn folder(self) -> &'static str {
        match self {
            Self::Mods => "mods",
            Self::Beside => "",
            Self::Plugins => "plugins",
            Self::Scripts => "scripts",
        }
    }

    const fn endings(self) -> &'static [&'static str] {
        match self {
            Self::Mods => &["dll", "asi"],
            Self::Beside => &[],
            Self::Plugins => &["asi"],
            Self::Scripts => &["luau"],
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum State {
    New,
    Loaded,
    /// Another mod loads it.
    Plugin(String),
    Failed(String),
}

/// What [`Folder::add`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Added {
    pub mods: Vec<String>,
    /// Settings that were there already and have been left as they are.
    pub kept: bool,
}

/// Why [`Folder::add`] did not add something.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// It is made for VISE, which is not installed.
    NeedsVise,
    Because(String),
}

impl From<String> for Refused {
    fn from(text: String) -> Self {
        Self::Because(text)
    }
}

/// The folder `cnf.exe` lies in.
#[derive(Clone, Debug)]
pub struct Folder(PathBuf);

impl Folder {
    /// From a folder or a file in it: `cnf.exe` is there, or in `bin` below.
    pub fn of(path: &Path) -> Option<Self> {
        let folders = [Some(path), path.parent()].into_iter().flatten();
        folders.flat_map(|folder| [folder.to_path_buf(), folder.join("bin")]).find(|folder| folder.join(PROGRAM).is_file()).map(Self)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn mods_folder(&self) -> PathBuf {
        self.0.join("mods")
    }

    pub fn loader(&self) -> Loader {
        let Ok(file) = fs::read(self.0.join(LOADER_FILE)) else {
            return Loader::Missing;
        };
        match version_in(&file) {
            None => Loader::Other,
            Some(version) if version_in(LOADER).is_some_and(|own| compare(&version, &own) == Ordering::Greater) || file == LOADER => Loader::Ready(version),
            Some(version) => Loader::Old(version),
        }
    }

    /// Puts the loader beside `cnf.exe` and makes the mods folder. A file of that name that is not the loader is kept as `avrt.dll.old`.
    pub fn install_loader(&self) -> Result<(), String> {
        let file = self.0.join(LOADER_FILE);
        if self.loader() == Loader::Other {
            let old = (0..).map(|n| self.0.join(if n == 0 { "avrt.dll.old".to_owned() } else { format!("avrt.dll.old{n}") })).find(|path| !path.exists());
            fs::rename(&file, old.unwrap_or_default()).map_err(|error| explain(&error))?;
        }
        fs::write(&file, LOADER).map_err(|error| explain(&error))?;
        fs::create_dir_all(self.mods_folder()).map_err(|error| explain(&error))
    }

    /// Whether VISE is where it has to be, switched on or off.
    pub fn has_vise(&self) -> bool {
        self.0.join(VISE_CORE).is_file() && VISE_START.iter().any(|name| self.0.join(name).is_file())
    }

    pub fn mods(&self) -> Vec<Mod> {
        let log = fs::read_to_string(self.0.join("mods.log")).unwrap_or_default();
        let mut mods = self.mods_in(Place::Mods, &log);
        if self.has_vise() {
            let state = if log.lines().any(|line| line.starts_with(VISE_CORE)) { State::Loaded } else { State::New };
            let on = self.0.join(VISE_START[1]).is_file();
            mods.push(Mod { name: VISE.to_owned(), on, place: Place::Beside, version: version_of(&self.0.join(VISE_CORE)), state });
            mods.extend([Place::Plugins, Place::Scripts].into_iter().flat_map(|place| self.mods_in(place, &log)));
        }
        mods
    }

    fn mods_in(&self, place: Place, log: &str) -> Vec<Mod> {
        let files = fs::read_dir(self.0.join(place.folder())).into_iter().flatten().flatten().filter(|entry| entry.path().is_file());
        let one = |entry: fs::DirEntry| Some(Mod { version: version_of(&entry.path()), ..to_mod(&entry.file_name().to_string_lossy(), place, log)? });
        let mut mods: Vec<Mod> = files.filter_map(one).collect();
        mods.sort_by_key(|one| one.name.to_lowercase());
        mods
    }

    fn file(&self, one: &Mod, on: bool) -> PathBuf {
        match one.place {
            Place::Beside => self.0.join(VISE_START[usize::from(on)]),
            place if on => self.0.join(place.folder()).join(&one.name),
            place => self.0.join(place.folder()).join(format!("{}{OFF}", one.name)),
        }
    }

    pub fn switch(&self, one: &Mod, on: bool) -> Result<(), String> {
        if self.file(one, on).exists() {
            return Err(format!("{} is there twice, switched on and off. Remove one of the two files first.", one.name));
        }
        fs::rename(self.file(one, !on), self.file(one, on)).map_err(|error| explain(&error))
    }

    /// What goes when the mod is removed. Its settings stay.
    pub fn files_of(&self, one: &Mod) -> Vec<PathBuf> {
        let core = (one.place == Place::Beside).then(|| self.0.join(VISE_CORE));
        [Some(self.file(one, one.on)), core].into_iter().flatten().filter(|path| path.exists()).collect()
    }

    /// The mod's settings (`ini`) or log.
    pub fn beside(&self, one: &Mod, extension: &str) -> Option<PathBuf> {
        let name = if one.place == Place::Beside { "vise.dll" } else { &one.name };
        Some(self.0.join(one.place.folder()).join(name).with_extension(extension)).filter(|path| path.is_file())
    }

    /// Copies a mod to where it belongs: a file, a folder, or an archive with one of them in it. An older one is replaced, its settings (`.ini`) stay.
    pub fn add(&self, path: &Path) -> Result<Added, Refused> {
        let (name, mut added) = (path.file_name().unwrap_or_default().to_string_lossy(), Added::default());
        if path.is_dir() {
            self.add_folder(path, &name, &mut added)?;
        } else if has_extension(path, &["zip", "7z", "rar"]) {
            self.add_folder(&Unpacked::new(path)?.0, &name, &mut added)?;
        } else if let Some(place) = place_of(path) {
            copy(path, &as_it_is_there(self.folder_for(place)?.join(path.file_name().unwrap_or_default())), &mut added)?;
        } else if is_vises_manager(path) {
            return Err(self.not_vise(&format!("{name} is a mod manager of its own, not VISE.")));
        } else {
            return Err(format!("{name} is not a mod. Mods are .dll, .asi, .luau or .zip files.").into());
        }
        Ok(added)
    }

    /// For what is easily taken for VISE. Says how to get that if it is not there.
    fn not_vise(&self, text: &str) -> Refused {
        Refused::Because(if self.has_vise() { text.to_owned() } else { format!("{text} Press Install next to VISE instead.") })
    }

    fn add_folder(&self, top: &Path, name: &str, added: &mut Added) -> Result<(), Refused> {
        let folders = folders_with_mods(top)?;
        if let Some(vise) = folders.iter().find(|folder| folder.join(VISE_CORE).is_file()) {
            if !vise.join(VISE_START[1]).is_file() {
                return Err(self.not_vise(&format!("{name} is VISE for another launcher.")));
            }
            for part in VISE_PARTS.iter().filter(|part| vise.join(part).exists()) {
                copy(&vise.join(part), &self.0.join(part), added)?;
            }
            // Switched off or not before, it is on now.
            let _ = fs::remove_file(self.0.join(VISE_START[0]));
            // Put there by hand it would be loaded a second time.
            let wrong = self.mods_folder();
            if wrong.join(VISE_CORE).is_file() {
                for name in [VISE_CORE, VISE_START[1]] {
                    let _ = fs::rename(wrong.join(name), wrong.join(format!("{name}{OFF}")));
                }
            }
            added.mods = vec![VISE.to_owned()];
            return Ok(());
        }
        // A mod may have a folder for each place, named as the place is.
        let names_place = |folder: &PathBuf| [Place::Mods, Place::Plugins, Place::Scripts].iter().any(|place| folder.ends_with(place.folder()));
        match folders.as_slice() {
            [] if paths_in(top)?.iter().any(|path| is_vises_manager(path)) => {
                return Err(self.not_vise(&format!("{name} is a mod manager of its own, not VISE.")));
            }
            [] if has_installer(top)? => {
                return Err(format!("{name} has its own installer. Unpack it, start that and give it cnf's bin\\mods folder.").into());
            }
            [] => return Err(format!("There is no mod in {name}.").into()),
            [_] => {}
            several if several.iter().all(names_place) => {}
            several => {
                let names: Vec<_> = several.iter().map(|path| path.file_name().unwrap_or_default().to_string_lossy()).collect();
                return Err(format!("There is more than one folder with mods in {name}: {}. Drop the one you want.", names.join(", ")).into());
            }
        }
        for folder in &folders {
            let places: Vec<Place> = paths_in(folder)?.iter().filter_map(|path| place_of(path)).collect();
            let place = [Place::Plugins, Place::Mods].into_iter().find(|place| places.contains(place)).unwrap_or(Place::Scripts);
            let to = self.folder_for(place)?;
            let paths = paths_in(folder)?;
            for path in paths.iter().filter(|path| !is_left_out(path, &paths)) {
                copy(path, &to.join(path.file_name().unwrap_or_default()), added)?;
            }
        }
        Ok(())
    }

    fn folder_for(&self, place: Place) -> Result<PathBuf, Refused> {
        if place != Place::Mods && !self.has_vise() {
            return Err(Refused::NeedsVise);
        }
        let folder = self.0.join(place.folder());
        fs::create_dir_all(&folder).map_err(|error| explain(&error))?;
        Ok(folder)
    }
}

fn is_vises_manager(path: &Path) -> bool {
    has_extension(path, &["exe"]) && path.file_stem().is_some_and(|name| name.to_string_lossy().to_lowercase().starts_with("vise-manager"))
}

/// Where a mod's file belongs. None if it is not a mod.
fn place_of(path: &Path) -> Option<Place> {
    let for_vise = || fs::read(path).is_ok_and(|file| file.windows(VISE_PLUGIN.len()).any(|bytes| bytes == VISE_PLUGIN));
    match path {
        _ if !path.is_file() => None,
        _ if has_extension(path, &["luau"]) => Some(Place::Scripts),
        _ if has_extension(path, &["asi"]) && for_vise() => Some(Place::Plugins),
        _ if has_extension(path, &["dll", "asi"]) => Some(Place::Mods),
        _ => None,
    }
}

/// The same mod under its other ending, if that is there and this one is not: some come as `.dll` and as `.asi`, and two of them would both be loaded.
fn as_it_is_there(file: PathBuf) -> PathBuf {
    let is_there = |path: &Path| {
        path.is_file() || path.with_file_name([path.file_name().unwrap_or_default(), OsStr::new(OFF)].into_iter().collect::<OsString>()).is_file()
    };
    let other = file.with_extension(if has_extension(&file, &["asi"]) { "dll" } else { "asi" });
    if has_extension(&file, &["dll", "asi"]) && !is_there(&file) && is_there(&other) { other } else { file }
}

/// Whether a file that comes with a mod is not needed: what is for reading, scripts that install it for other launchers, and the mod once more, as `.asi`
/// or under the name of a DLL of Windows for launchers that load no mods.
fn is_left_out(path: &Path, all: &[PathBuf]) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let is_mod = |path: &Path| path.is_file() && has_extension(path, &["dll", "asi"]);
    let is_start = |path: &Path| path.file_name().is_some_and(|name| FOR_OTHERS.iter().any(|other| name.eq_ignore_ascii_case(other)));
    let is_copy = |other: &Path| other.is_file() && fs::read(path).ok().is_some_and(|own| fs::read(other).is_ok_and(|file| file == own));
    path.is_file()
        && (has_extension(path, &["bat", "cmd", "md", "sh"])
            || (has_extension(path, &["txt"]) && ["readme", "license", "changelog"].iter().any(|start| name.starts_with(start)))
            || (is_start(path) && all.iter().any(|other| is_mod(other) && !is_start(other)))
            || (has_extension(path, &["asi"]) && is_copy(&path.with_extension("dll"))))
}

/// Whether there is a program or script at the top, or in the one folder there.
fn has_installer(top: &Path) -> Result<bool, String> {
    let paths = paths_in(top)?;
    let program = paths.iter().any(|path| path.is_file() && has_extension(path, &["exe", "msi", "bat", "cmd"]));
    match paths.as_slice() {
        [only] if only.is_dir() => has_installer(only),
        _ => Ok(program),
    }
}

fn paths_in(folder: &Path) -> Result<Vec<PathBuf>, String> {
    Ok(fs::read_dir(folder).map_err(|error| explain(&error))?.flatten().map(|entry| entry.path()).collect())
}

/// The version Windows shows in the file's properties.
fn version_of(path: &Path) -> Option<String> {
    let name = HSTRING::from(path);
    // SAFETY: a buffer of the size Windows asks for; what is read lies in it.
    let version = unsafe {
        let mut data = vec![0u8; GetFileVersionInfoSizeW(&name, None) as usize];
        if data.is_empty() {
            return None;
        }
        GetFileVersionInfoW(&name, None, data.len() as u32, data.as_mut_ptr().cast()).ok()?;
        let (mut found, mut length) = (std::ptr::null_mut(), 0);
        if !VerQueryValueW(data.as_ptr().cast(), w!("\\"), &mut found, &mut length).as_bool() || (length as usize) < size_of::<VS_FIXEDFILEINFO>() {
            return None;
        }
        found.cast::<VS_FIXEDFILEINFO>().read_unaligned()
    };
    let parts = [version.dwFileVersionMS >> 16, version.dwFileVersionMS & 0xFFFF, version.dwFileVersionLS >> 16, version.dwFileVersionLS & 0xFFFF];
    let length = if parts[3] == 0 { 3 } else { 4 };
    (parts != [0; 4]).then(|| parts[..length].iter().map(u32::to_string).collect::<Vec<_>>().join("."))
}

/// An archive unpacked into a new folder, which is deleted afterwards.
struct Unpacked(PathBuf);

impl Unpacked {
    fn new(archive: &Path) -> Result<Self, String> {
        let folder = (0..).map(|n| std::env::temp_dir().join(format!("cnf-mods-{}-{n}", std::process::id()))).find(|path| !path.exists());
        let unpacked = Self(folder.unwrap_or_default());
        fs::create_dir_all(&unpacked.0).map_err(|error| explain(&error))?;
        let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join(r"System32\tar.exe");
        let done = Command::new(tar).arg("-xf").arg(archive).arg("-C").arg(&unpacked.0).creation_flags(CREATE_NO_WINDOW).status();
        if done.is_ok_and(|status| status.success()) {
            Ok(unpacked)
        } else {
            Err(format!("Windows cannot unpack {}. Unpack it yourself and drop the folder here.", archive.file_name().unwrap_or_default().to_string_lossy()))
        }
    }
}

impl Drop for Unpacked {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension().is_some_and(|own| extensions.iter().any(|extension| own.eq_ignore_ascii_case(extension)))
}

fn to_mod(file: &str, place: Place, log: &str) -> Option<Mod> {
    let (name, on) = match file.len().checked_sub(OFF.len()).and_then(|at| file.split_at_checked(at)) {
        Some((name, end)) if end.eq_ignore_ascii_case(OFF) => (name, false),
        _ => (file, true),
    };
    if !has_extension(Path::new(name), place.endings()) {
        return None;
    }
    let result = log.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(": "));
    let state = match result {
        _ if place != Place::Mods => State::Plugin(VISE.to_owned()),
        None => State::New,
        Some("loaded") => State::Loaded,
        Some(text) => match text.strip_prefix("left to ") {
            Some(other) => State::Plugin(other.to_owned()),
            None => State::Failed(reason(text.strip_prefix("not loaded: ").unwrap_or(text)).to_owned()),
        },
    };
    Some(Mod { name: name.to_owned(), on, place, version: None, state })
}

/// Without the number Rust puts after the system's text.
fn reason(text: &str) -> &str {
    text.rsplit_once(" (os error ").map_or(text, |(text, _)| text)
}

/// The folders nearest to the top with a mod in them.
fn folders_with_mods(top: &Path) -> Result<Vec<PathBuf>, String> {
    let mut level = vec![top.to_path_buf()];
    while !level.is_empty() {
        let (mut found, mut below) = (Vec::new(), Vec::new());
        for folder in level {
            let paths = paths_in(&folder)?;
            if paths.iter().any(|path| place_of(path).is_some()) {
                found.push(folder);
            }
            below.extend(paths.into_iter().filter(|path| path.is_dir()));
        }
        if !found.is_empty() {
            return Ok(found);
        }
        level = below;
    }
    Ok(Vec::new())
}

fn copy_content(from: &Path, to: &Path, added: &mut Added) -> Result<(), String> {
    for path in paths_in(from)? {
        copy(&path, &to.join(path.file_name().unwrap_or_default()), added)?;
    }
    Ok(())
}

fn copy(from: &Path, to: &Path, added: &mut Added) -> Result<(), String> {
    if from.is_dir() {
        fs::create_dir_all(to).map_err(|error| explain(&error))?;
        return copy_content(from, to, added);
    }
    if has_extension(to, &["ini"]) && to.exists() {
        added.kept |= from != to;
        return Ok(());
    }
    let name = to.file_name().unwrap_or_default();
    if has_extension(to, &["dll", "asi", "luau"]) {
        added.mods.push(name.to_string_lossy().into_owned());
    }
    // A mod that is switched off is replaced and stays off.
    let off = to.with_file_name([name, OsStr::new(OFF)].into_iter().collect::<OsString>());
    let to = if off.is_file() { off } else { to.to_path_buf() };
    if from == to { Ok(()) } else { fs::copy(from, &to).map(drop).map_err(|error| explain(&error)) }
}

fn explain(error: &Error) -> String {
    const SHARING_VIOLATION: i32 = 32;
    match error.raw_os_error() {
        Some(SHARING_VIOLATION) => "The file is in use. Close the game first.".to_owned(),
        _ if error.kind() == ErrorKind::PermissionDenied => {
            "Windows does not allow it. Close the game first, and check that you can write to cnf's folder.".to_owned()
        }
        _ => error.to_string(),
    }
}

/// The version the loader writes into its log, read from its file. None if the file is not the loader.
fn version_in(file: &[u8]) -> Option<String> {
    const MARK: &[u8] = b"cnf-loader ";
    file.windows(MARK.len()).enumerate().filter(|(_, bytes)| *bytes == MARK).find_map(|(at, _)| {
        let text: String = file[at + MARK.len()..].iter().take_while(|byte| byte.is_ascii_digit() || **byte == b'.').map(|&byte| byte as char).collect();
        (text.split('.').count() == 3 && text.split('.').all(|part| !part.is_empty())).then_some(text)
    })
}

fn compare(one: &str, other: &str) -> Ordering {
    let numbers = |text: &str| text.split('.').map(|part| part.parse().unwrap_or(0)).collect::<Vec<u32>>();
    numbers(one).cmp(&numbers(other))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("cnf-mods-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("bin")).expect("a folder");
        fs::write(path.join("bin/cnf.exe"), "").expect("a file");
        Folder::of(&path).expect("cnf's folder")
    }

    fn because(result: Result<Added, Refused>) -> String {
        match result {
            Err(Refused::Because(error)) => error,
            other => panic!("{other:?}"),
        }
    }

    fn files(path: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(path).expect("a folder").flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    #[test]
    fn the_folder_is_found_from_the_program_and_from_above() {
        let folder = folder("find");
        let bin = folder.path().to_path_buf();
        for path in [bin.clone(), bin.join("cnf.exe"), bin.parent().expect("above").to_path_buf(), bin.with_file_name("cnf-mods.exe")] {
            assert_eq!(Folder::of(&path).expect("found").path(), bin);
        }
        assert!(Folder::of(&bin.join("nothing/here")).is_none());
        fs::remove_dir_all(bin.parent().expect("above")).expect("deleted");
    }

    #[test]
    fn the_loader_is_installed_updated_and_told_from_other_files() {
        let folder = folder("loader");
        let file = folder.path().join("avrt.dll");
        let own = version_in(LOADER).expect("the loader has a version");
        assert_eq!(own, env!("CARGO_PKG_VERSION"), "both have the same version");
        assert_eq!(folder.loader(), Loader::Missing);
        fs::write(&file, "..cnf-loader 0.0.1\n..").expect("a file");
        assert_eq!(folder.loader(), Loader::Old("0.0.1".into()));
        fs::write(&file, "..cnf-loader 99.0.0\n..").expect("a file");
        assert_eq!(folder.loader(), Loader::Ready("99.0.0".into()));
        fs::write(&file, "something else").expect("a file");
        assert_eq!(folder.loader(), Loader::Other);
        folder.install_loader().expect("installed");
        assert_eq!(folder.loader(), Loader::Ready(own));
        assert_eq!(fs::read_to_string(folder.path().join("avrt.dll.old")).expect("kept"), "something else");
        assert!(folder.mods_folder().is_dir());
        fs::remove_dir_all(folder.path().parent().expect("above")).expect("deleted");
    }

    #[test]
    fn mods_have_the_state_the_log_gives_them() {
        let log = "cnf-loader 0.3.0\na.dll: loaded\nb.asi: left to ViceHook.dll\nc.dll: not loaded: no (os error 126)\n";
        let state = |file: &str| to_mod(file, Place::Mods, log);
        let expected = |name: &str, on: bool, state: State| Some(Mod { name: name.to_owned(), on, place: Place::Mods, version: None, state });
        assert_eq!(state("a.dll"), expected("a.dll", true, State::Loaded));
        assert_eq!(state("b.asi"), expected("b.asi", true, State::Plugin("ViceHook.dll".into())));
        assert_eq!(state("c.dll"), expected("c.dll", true, State::Failed("no".into())));
        assert_eq!(state("d.dll"), expected("d.dll", true, State::New));
        assert_eq!(state("a.dll.DISABLED"), expected("a.dll", false, State::Loaded));
        assert_eq!(state("a.ini"), None);
        assert_eq!(state("ü"), None);
    }

    #[test]
    fn a_mod_that_comes_in_several_forms_is_added_once() {
        let folder = folder("forms");
        let package = folder.path().join("trainer");
        fs::create_dir_all(package.join("textures")).expect("a folder");
        let all = ["trainer.dll", "trainer.asi", "winmm.dll", "trainer.ini", "data.txt", "README.txt", "LICENSE.txt", "Install.cmd", "textures/readme.txt"];
        for name in all {
            fs::write(package.join(name), if name == "winmm.dll" { "proxy" } else { "mod" }).expect("a file");
        }
        assert_eq!(folder.add(&package).expect("added").mods, ["trainer.dll"]);
        assert_eq!(files(&folder.mods_folder()), ["data.txt", "textures", "trainer.dll", "trainer.ini"]);
        // The other form on its own later is an update of the one that is there.
        fs::write(package.join("trainer.asi"), "newer").expect("a file");
        folder.add(&package.join("trainer.asi")).expect("added");
        assert_eq!(files(&folder.mods_folder()), ["data.txt", "textures", "trainer.dll", "trainer.ini"]);
        assert_eq!(fs::read(folder.mods_folder().join("trainer.dll")).expect("the mod"), b"newer");
        // Two files with different content are two parts of a mod, and a DLL with such a name alone is the mod.
        let parts = folder.path().join("parts");
        fs::create_dir_all(&parts).expect("a folder");
        fs::write(parts.join("car.dll"), "one").expect("a file");
        fs::write(parts.join("car.asi"), "other").expect("a file");
        assert_eq!(folder.add(&parts).expect("added").mods.len(), 2);
        let alone = folder.path().join("alone");
        fs::create_dir_all(&alone).expect("a folder");
        fs::write(alone.join("version.dll"), "mod").expect("a file");
        assert_eq!(folder.add(&alone).expect("added").mods, ["version.dll"]);
        fs::remove_dir_all(folder.path().parent().expect("above")).expect("deleted");
    }

    #[test]
    fn mods_are_added_from_files_folders_and_archives_and_switched() {
        let folder = folder("add");
        let above = folder.path().parent().expect("above").to_path_buf();
        let new = above.join("new/Mod 1.0/bin");
        fs::create_dir_all(new.join("scripts")).expect("a folder");
        for file in ["one.dll", "one.ini", "scripts/a.lua"] {
            fs::write(new.join(file), "1").expect("a file");
        }
        fs::write(above.join("new/readme.txt"), "").expect("a file");
        let zip = above.join("mod.zip");
        let tar = Command::new(r"C:\Windows\System32\tar.exe").arg("-a").arg("-cf").arg(&zip).arg("-C").arg(above.join("new")).arg(".").status();
        assert!(tar.expect("tar runs").success());

        assert_eq!(folder.add(&zip).expect("added"), Added { mods: vec!["one.dll".into()], kept: false });
        assert_eq!(files(&folder.mods_folder()), ["one.dll", "one.ini", "scripts"]);
        assert!(folder.beside(&folder.mods()[0], "ini").is_some());

        folder.switch(&folder.mods()[0], false).expect("off");
        assert_eq!(folder.mods(), [Mod { name: "one.dll".into(), on: false, place: Place::Mods, version: None, state: State::New }]);
        fs::write(new.join("one.dll"), "2").expect("a file");
        fs::write(folder.mods_folder().join("one.ini"), "mine").expect("a file");
        assert_eq!(folder.add(&above.join("new")).expect("added"), Added { mods: vec!["one.dll".into()], kept: true });
        assert_eq!(fs::read_to_string(folder.mods_folder().join("one.ini")).expect("still there"), "mine");
        assert_eq!(fs::read_to_string(folder.mods_folder().join("one.dll.disabled")).expect("replaced, still off"), "2");
        folder.switch(&folder.mods()[0], true).expect("on");
        assert_eq!(files(&folder.mods_folder()), ["one.dll", "one.ini", "scripts"]);

        fs::create_dir_all(above.join("two/x64")).expect("a folder");
        fs::create_dir_all(above.join("two/x86")).expect("a folder");
        fs::write(above.join("two/x64/a.dll"), "").expect("a file");
        fs::write(above.join("two/x86/a.dll"), "").expect("a file");
        assert!(because(folder.add(&above.join("two"))).contains("more than one"));
        fs::write(above.join("setup.exe"), "").expect("a file");
        fs::create_dir_all(above.join("installed/Mod 2")).expect("a folder");
        fs::write(above.join("installed/Mod 2/Install.bat"), "").expect("a file");
        assert!(because(folder.add(&above.join("installed"))).contains("own installer"));
        assert!(folder.add(&above.join("setup.exe")).is_err());
        fs::remove_dir_all(above).expect("deleted");
    }

    #[test]
    fn vise_and_mods_for_it_go_where_it_looks() {
        let folder = folder("vise");
        let above = folder.path().parent().expect("above").to_path_buf();
        let write = |path: &str, text: &str| {
            let path = above.join(path);
            fs::create_dir_all(path.parent().expect("above")).expect("a folder");
            fs::write(path, text).expect("a file");
        };
        write("plugin.asi", "..vise_plugin_start..");
        assert_eq!(folder.add(&above.join("plugin.asi")), Err(Refused::NeedsVise));
        write("manager/VISE-Manager.exe", "");
        write("other/vise_core.dll", "1");
        write("other/plugins/vise-menu.asi", "1");
        for (path, text) in [("manager", "a mod manager"), ("manager/VISE-Manager.exe", "a mod manager"), ("other", "another launcher")] {
            let Err(Refused::Because(error)) = folder.add(&above.join(path)) else { panic!("{path} is not VISE") };
            assert!(error.contains(text) && error.contains("Press Install next to VISE"), "{error}");
        }
        assert!(!folder.has_vise());
        write("bin/mods/vise_core.dll", "1");
        write("bin/mods/xinput1_4.dll", "1");

        for part in ["vise_core.dll", "xinput1_4.dll", "vise.ini", "plugins/vise-menu.asi", "scripts/a.luau", "profiles/p.json", "Install.cmd"] {
            write(&format!("VISE/{part}"), "1");
        }
        assert_eq!(folder.add(&above.join("VISE")).expect("added").mods, ["VISE"]);
        assert_eq!(files(&folder.mods_folder()), ["vise_core.dll.disabled", "xinput1_4.dll.disabled"]);
        fs::remove_dir_all(folder.mods_folder()).expect("deleted");
        assert!(folder.has_vise());
        assert_eq!(files(folder.path()), ["cnf.exe", "plugins", "profiles", "scripts", "vise.ini", "vise_core.dll", "xinput1_4.dll"]);
        folder.add(&above.join("plugin.asi")).expect("added");
        write("both/plugins/b.asi", "..vise_plugin_start..");
        write("both/scripts/b.luau", "");
        assert_eq!(folder.add(&above.join("both")).expect("added").mods.len(), 2);
        let names = || folder.mods().into_iter().map(|one| (one.name, one.on)).collect::<Vec<_>>();
        let expected = |vise| {
            [("VISE", vise), ("b.asi", true), ("plugin.asi", true), ("vise-menu.asi", true), ("a.luau", true), ("b.luau", true)]
                .map(|(name, on)| (name.to_owned(), on))
        };
        assert_eq!(names(), expected(true));
        folder.switch(&folder.mods()[0], false).expect("off");
        assert_eq!(names(), expected(false));
        assert!(folder.path().join("xinput1_4.dll.off").is_file());
        assert_eq!(folder.files_of(&folder.mods()[0]).len(), 2);
        fs::remove_dir_all(above).expect("deleted");
    }
}
