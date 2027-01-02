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
const TRUEKEYS: &str = "truekeys.dll";
const PROGRAM: &str = "cnf.exe";
const OFF: &str = ".disabled";
/// VISE lies next to `cnf.exe` and is started by its `xinput1_4.dll`. Without that file it is off; the name for it is the one VISE's own tools use.
const VISE: &str = "VISE";
const VISE_CORE: &str = "vise_core.dll";
const VISE_START: [&str; 2] = ["xinput1_4.dll.off", "xinput1_4.dll"];
/// VISE's own file of this name. Mods made for ViceHook load through it, and installers of mods know VISE by it.
const VISE_HOOK: &str = "ViceHook.dll";
/// What belongs to VISE in its download.
const VISE_PARTS: [&str; 10] = [VISE_CORE, VISE_START[1], VISE_HOOK, "vise.ini", "vise-bundle.json", "plugins", "profiles", "scripts", "licenses", "mods"];
/// A name every plugin made for VISE has in it.
const VISE_PLUGIN: &[u8] = b"vise_plugin_";
/// The file that makes a folder in `packages` a mod for VISE.
const PACKAGE: &str = "vise.mod.json";
/// The folders in `mods` that VISE reads.
const VISE_DATA: [&str; 7] = ["stream", "textures", "patches", "overrides", "ranges", "tables", "entries"];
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
    /// `packages`, `plugins` and `scripts`, for VISE. A package is a folder.
    Packages,
    Plugins,
    Scripts,
}

impl Place {
    pub const fn folder(self) -> &'static str {
        match self {
            Self::Mods => "mods",
            Self::Beside => "",
            Self::Packages => "packages",
            Self::Plugins => "plugins",
            Self::Scripts => "scripts",
        }
    }

    const fn endings(self) -> &'static [&'static str] {
        match self {
            Self::Mods => &["dll", "asi"],
            Self::Beside | Self::Packages => &[],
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
        folders.flat_map(|folder| [folder.to_path_buf(), folder.join("bin")]).find(|folder| is_cnf(&folder.join(PROGRAM))).map(Self)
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

    /// Puts the loader beside `cnf.exe` and makes the mods folder. A file of that name that is not the loader is kept as `avrt.dll.old`,
    /// truekeys' becomes a mod.
    pub fn install_loader(&self) -> Result<(), String> {
        let file = self.0.join(LOADER_FILE);
        if self.has_truekeys_beside() {
            let to = self.mods_folder().join(TRUEKEYS);
            fs::create_dir_all(self.mods_folder()).and_then(|()| fs::rename(&file, &to)).map_err(|error| explain(&error))?;
        } else if self.loader() == Loader::Other {
            let old = (0..).map(|n| self.0.join(if n == 0 { "avrt.dll.old".to_owned() } else { format!("avrt.dll.old{n}") })).find(|path| !path.exists());
            fs::rename(&file, old.unwrap_or_default()).map_err(|error| explain(&error))?;
        }
        fs::write(&file, LOADER).map_err(|error| explain(&error))?;
        fs::create_dir_all(self.mods_folder()).map_err(|error| explain(&error))
    }

    /// Since 0.7.0 truekeys has a DLL for cnf that takes the loader's place. It works as a mod too.
    pub fn has_truekeys_beside(&self) -> bool {
        is_truekeys(&self.0.join(LOADER_FILE))
    }

    /// Whether VISE is where it has to be, switched on or off.
    pub fn has_vise(&self) -> bool {
        self.0.join(VISE_CORE).is_file() && VISE_START.iter().any(|name| self.0.join(name).is_file())
    }

    /// Before 0.3.6 this program left one of VISE's files out.
    pub fn vise_is_whole(&self) -> bool {
        self.has_vise() && self.0.join(VISE_HOOK).is_file()
    }

    pub fn mods(&self) -> Vec<Mod> {
        // It tells of the last start with the loader. Without that none of them is loaded.
        let is_there = !matches!(self.loader(), Loader::Missing | Loader::Other);
        let log = if is_there { fs::read_to_string(self.0.join("mods.log")).unwrap_or_default() } else { String::new() };
        let mut mods = self.mods_in(Place::Mods, &log);
        if self.has_vise() {
            let state = if log.lines().any(|line| line.starts_with(VISE_CORE)) { State::Loaded } else { State::New };
            let on = self.0.join(VISE_START[1]).is_file();
            mods.push(Mod { name: VISE.to_owned(), on, place: Place::Beside, version: version_of(&self.0.join(VISE_CORE)), state });
            mods.extend(self.packages());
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

    /// Those that are switched off lie in a folder of their own, where VISE and its tools look for them.
    fn packages(&self) -> Vec<Mod> {
        let top = self.0.join(Place::Packages.folder());
        let mut mods = Vec::new();
        for (folder, on) in [(top.join(OFF), false), (top, true)] {
            for path in paths_in(&folder).unwrap_or_default().into_iter().filter(|path| path.join(PACKAGE).is_file()) {
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                mods.push(Mod { name, on, place: Place::Packages, version: in_package(&path, "version"), state: State::Plugin(VISE.to_owned()) });
            }
        }
        mods.sort_by_key(|one| one.name.to_lowercase());
        mods
    }

    fn file(&self, one: &Mod, on: bool) -> PathBuf {
        match one.place {
            Place::Beside => self.0.join(VISE_START[usize::from(on)]),
            Place::Packages if !on => self.0.join(Place::Packages.folder()).join(OFF).join(&one.name),
            place if on => self.0.join(place.folder()).join(&one.name),
            place => self.0.join(place.folder()).join(format!("{}{OFF}", one.name)),
        }
    }

    pub fn switch(&self, one: &Mod, on: bool) -> Result<(), String> {
        if self.file(one, on).exists() {
            return Err(format!("{} is there twice, switched on and off. Remove one of the two files first.", one.name));
        }
        let to = self.file(one, on);
        fs::create_dir_all(to.parent().unwrap_or(&self.0)).map_err(|error| explain(&error))?;
        fs::rename(self.file(one, !on), to).map_err(|error| explain(&error))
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
            let mut part = [(path.to_path_buf(), place)];
            self.lead_to_vise(&mut part)?;
            let name = if path.file_name() == Some(OsStr::new(LOADER_FILE)) && is_truekeys(path) {
                OsStr::new(TRUEKEYS)
            } else {
                path.file_name().unwrap_or_default()
            };
            copy(path, &as_it_is_there(self.folder_for(part[0].1)?.join(name)), &mut added)?;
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
        let folder = match folders.as_slice() {
            [] if paths_in(top)?.iter().any(|path| is_vises_manager(path)) => {
                return Err(self.not_vise(&format!("{name} is a mod manager of its own, not VISE.")));
            }
            [] if has_installer(top)? => {
                return Err(format!("{name} has its own installer. Unpack it, start that and choose cnf.exe or its bin\\mods folder.").into());
            }
            [] => return Err(format!("There is no mod in {name}.").into()),
            [folder] if makes_files(top, folder)? => {
                return Err(format!("{name} has its own installer. Unpack it, start that and choose cnf.exe.").into());
            }
            [folder] => folder,
            several => {
                let names: Vec<_> = several.iter().map(|path| path.file_name().unwrap_or_default().to_string_lossy()).collect();
                return Err(format!("There is more than one folder with mods in {name}: {}. Drop the one you want.", names.join(", ")).into());
            }
        };
        let mut parts = parts_of(folder)?;
        // Without a DLL it is models, textures or the like, which VISE reads.
        let for_vise = parts.iter().any(|(_, place)| *place != Place::Mods) || !parts.iter().any(|(path, _)| place_of(path).is_some());
        if for_vise && !self.has_vise() {
            return Err(Refused::NeedsVise);
        }
        self.lead_to_vise(&mut parts)?;
        for (path, place) in &parts {
            if *place == Place::Packages {
                self.add_package(path, added)?;
            } else if *place == Place::Beside {
                // Its scripts belong to the plugin and are no mods.
                let mut inside = Added::default();
                copy(path, &self.folder_for(*place)?.join(path.file_name().unwrap_or_default()), &mut inside)?;
                added.kept |= inside.kept;
            } else {
                copy(path, &self.folder_for(*place)?.join(path.file_name().unwrap_or_default()), added)?;
            }
        }
        if added.mods.is_empty() {
            added.mods.push(name.to_owned());
        }
        Ok(())
    }

    /// Mods made for ViceHook are loaded by VISE from its plugins, as long as ViceHook itself is not there. What comes with them goes along.
    fn lead_to_vise(&self, parts: &mut [(PathBuf, Place)]) -> Result<(), Refused> {
        let mut mods = parts.iter().filter(|(path, place)| *place == Place::Mods && place_of(path).is_some()).peekable();
        // By name in its imports, or as the text it looks for it with.
        let wide: Vec<u8> = VISE_HOOK.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let is_for_hook = |path: &Path| has_extension(path, &["asi"]) && (has_in_it(path, VISE_HOOK.as_bytes()) || has_in_it(path, &wide));
        if !self.vise_is_whole() || self.mods_folder().join(VISE_HOOK).is_file() || mods.peek().is_none() || !mods.all(|(path, _)| is_for_hook(path)) {
            return Ok(());
        }
        for (path, place) in parts.iter_mut().filter(|(path, place)| *place == Place::Mods && !is_vise_data(path)) {
            *place = Place::Plugins;
            // Before 0.3.7 they were put with the others.
            let (from, to, name) = (self.mods_folder(), self.folder_for(*place)?, path.file_name().unwrap_or_default());
            let off = [name, OsStr::new(OFF)].into_iter().collect::<OsString>();
            for name in [name.to_owned(), off, Path::new(name).with_extension("ini").into_os_string()] {
                if from.join(&name).is_file() && !to.join(&name).exists() {
                    fs::rename(from.join(&name), to.join(&name)).map_err(|error| explain(&error))?;
                }
            }
        }
        Ok(())
    }

    fn add_package(&self, path: &Path, added: &mut Added) -> Result<(), Refused> {
        let name = package_name(path).ok_or_else(|| format!("{} in {} has no id.", PACKAGE, path.display()))?;
        let one = Mod { name, on: true, place: Place::Packages, version: None, state: State::New };
        // One that is switched off is replaced and stays off.
        let off = self.file(&one, false);
        let mut inside = Added::default();
        copy(path, &if off.is_dir() { off } else { self.file(&one, true) }, &mut inside)?;
        added.kept |= inside.kept;
        added.mods.push(one.name);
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

fn has_in_it(path: &Path, text: &[u8]) -> bool {
    fs::read(path).is_ok_and(|file| file.windows(text.len()).any(|bytes| bytes == text))
}

/// Not this program, which has the loader in it and may have been given that name.
fn is_cnf(path: &Path) -> bool {
    path.is_file() && !fs::read(path).is_ok_and(|file| version_in(&file).is_some())
}

fn is_truekeys(path: &Path) -> bool {
    has_in_it(path, b"truekeys_dll_main\0")
}

fn is_vise_data(path: &Path) -> bool {
    path.is_dir() && path.file_name().is_some_and(|name| VISE_DATA.iter().any(|data| name.eq_ignore_ascii_case(data)))
}

/// Where a mod's file belongs. None if it is not a mod.
fn place_of(path: &Path) -> Option<Place> {
    match path {
        _ if !path.is_file() => None,
        _ if has_extension(path, &["luau"]) => Some(Place::Scripts),
        _ if has_extension(path, &["asi"]) && has_in_it(path, VISE_PLUGIN) => Some(Place::Plugins),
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

/// Whether the installer next to a mod does more than copy it: it comes with programs of its own, in a folder without mods.
fn makes_files(top: &Path, folder: &Path) -> Result<bool, String> {
    let paths = paths_in(top)?;
    if let [only] = paths.as_slice()
        && only.is_dir()
        && only != folder
    {
        return makes_files(only, folder);
    }
    let is_program = |path: &PathBuf| path.is_file() && has_extension(path, &["exe", "ps1", "py"]);
    let has_programs = |path: &&PathBuf| path.is_dir() && named_as(path).is_none() && paths_in(path).is_ok_and(|paths| paths.iter().any(is_program));
    Ok(has_installer(top)? && paths.iter().any(|path| has_programs(&path)))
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

/// Windows' own `tar`, by its full path: by its name alone, one lying next to this program would be started.
pub fn tar() -> Command {
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let mut tar = Command::new(PathBuf::from(windows).join(r"System32\tar.exe"));
    tar.creation_flags(CREATE_NO_WINDOW);
    tar
}

/// An archive unpacked into a new folder, which is deleted afterwards.
struct Unpacked(PathBuf);

impl Unpacked {
    fn new(archive: &Path) -> Result<Self, String> {
        let folder = (0..).map(|n| std::env::temp_dir().join(format!("cnf-mods-{}-{n}", std::process::id()))).find(|path| !path.exists());
        let unpacked = Self(folder.unwrap_or_default());
        fs::create_dir_all(&unpacked.0).map_err(|error| explain(&error))?;
        let done = tar().arg("-xf").arg(archive).arg("-C").arg(&unpacked.0).status();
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

/// What a folder has for each place: the files and folders, and where they go. Empty if there is no mod in it.
fn parts_of(folder: &Path) -> Result<Vec<(PathBuf, Place)>, String> {
    if folder.join(PACKAGE).is_file() {
        return Ok(vec![(folder.to_path_buf(), Place::Packages)]);
    }
    let paths = paths_in(folder)?;
    let (own, mut parts) = (main_place(&paths), Vec::new());
    for path in paths.iter().filter(|path| !is_left_out(path, &paths)) {
        match (named_as(path), own) {
            // Next to a DLL they are folders of that mod, apart from these two.
            (Some(place), Some(Place::Mods)) if !matches!(place, Place::Mods | Place::Packages) => parts.push((path.clone(), Place::Mods)),
            (Some(place), _) => {
                let inside = paths_in(path)?;
                let all = inside.iter().filter(|path| !is_left_out(path, &inside)).cloned();
                match place {
                    Place::Packages => parts.extend(all.filter(|path| path.join(PACKAGE).is_file()).map(|path| (path, place))),
                    Place::Mods => parts.extend(all.map(|path| if place_of(&path) == Some(Place::Plugins) { (path, Place::Plugins) } else { (path, place) })),
                    _ => parts.extend(all.map(|path| (path, main_place(&inside).unwrap_or(place)))),
                }
            }
            (None, Some(own)) => parts.push((path.clone(), own)),
            (None, None) => match goes_with_plugin(path, &paths) {
                Some(Place::Beside) => parts.push((path.clone(), Place::Beside)),
                Some(place) => parts.extend(paths_in(path)?.into_iter().map(|path| (path, place))),
                None => {}
            },
        }
    }
    Ok(parts)
}

/// Where a folder without mods belongs in a download laid out like cnf's folder: one with the name of a plugin there is next to `cnf.exe`, where the plugin looks
/// for it, and `scripts` can have just pictures for it.
fn goes_with_plugin(folder: &Path, all: &[PathBuf]) -> Option<Place> {
    let name = folder.file_name().filter(|_| folder.is_dir())?;
    let plugins = all.iter().find(|path| named_as(path) == Some(Place::Plugins))?;
    let is_named = |path: &PathBuf| place_of(path).is_some() && path.file_stem().is_some_and(|plugin| plugin.eq_ignore_ascii_case(name));
    match name.eq_ignore_ascii_case(Place::Scripts.folder()) {
        true => Some(Place::Scripts),
        false => paths_in(plugins).ok()?.iter().any(is_named).then_some(Place::Beside),
    }
}

/// Where files that lie together belong. None if there is no mod among them.
fn main_place(paths: &[PathBuf]) -> Option<Place> {
    let places: Vec<Place> = paths.iter().filter_map(|path| place_of(path)).collect();
    [Place::Plugins, Place::Mods, Place::Scripts].into_iter().find(|place| places.contains(place))
}

/// The place a folder is named after, if something for that place is in it.
fn named_as(folder: &Path) -> Option<Place> {
    let paths = if folder.is_dir() { paths_in(folder).ok()? } else { return None };
    let name = folder.file_name()?;
    let place = [Place::Mods, Place::Packages, Place::Plugins, Place::Scripts].into_iter().find(|place| name.eq_ignore_ascii_case(place.folder()))?;
    let has_some = match place {
        Place::Packages => paths.iter().any(|path| path.join(PACKAGE).is_file()),
        Place::Mods => main_place(&paths).is_some() || paths.iter().any(|path| is_vise_data(path)),
        Place::Scripts => has_script(&paths),
        _ => main_place(&paths).is_some(),
    };
    has_some.then_some(place)
}

fn has_script(paths: &[PathBuf]) -> bool {
    paths.iter().any(|path| if path.is_dir() { paths_in(path).is_ok_and(|paths| has_script(&paths)) } else { has_extension(path, &["luau"]) })
}

/// The name VISE knows a package by, which is also that of its folder.
fn package_name(folder: &Path) -> Option<String> {
    let is_name =
        |name: &String| name.starts_with(|first: char| first.is_ascii_alphanumeric()) && name.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c));
    in_package(folder, "id").filter(is_name)
}

/// A text from a package's description.
fn in_package(folder: &Path, key: &str) -> Option<String> {
    let text = fs::read_to_string(folder.join(PACKAGE)).ok()?;
    let value = text.split_once(&format!("\"{key}\""))?.1.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    Some(value.split_once('"')?.0.to_owned())
}

/// The folders nearest to the top with a mod in them.
fn folders_with_mods(top: &Path) -> Result<Vec<PathBuf>, String> {
    let mut level = vec![top.to_path_buf()];
    while !level.is_empty() {
        let (mut found, mut below) = (Vec::new(), Vec::new());
        for folder in level {
            below.extend(paths_in(&folder)?.into_iter().filter(|path| path.is_dir()));
            if !parts_of(&folder)?.is_empty() {
                found.push(folder);
            }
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
        // The mod manager itself, renamed.
        let own = bin.with_file_name("cnf.exe");
        fs::write(&own, format!("..cnf-loader {}\n..", env!("CARGO_PKG_VERSION"))).expect("a file");
        assert_eq!(Folder::of(&own).expect("found").path(), bin);
        fs::remove_file(bin.join("cnf.exe")).expect("deleted");
        assert!(Folder::of(&own).is_none());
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
        // truekeys has a DLL of that name too, which goes on as a mod.
        fs::write(&file, "..truekeys_dll_main\0..").expect("a file");
        assert!(folder.has_truekeys_beside());
        folder.install_loader().expect("installed");
        let truekeys = folder.mods_folder().join("truekeys.dll");
        assert!(truekeys.is_file() && !folder.has_truekeys_beside() && !folder.path().join("avrt.dll.old1").exists());
        fs::remove_file(&truekeys).expect("deleted");
        let given = folder.path().parent().expect("above").join("avrt.dll");
        fs::write(&given, "..truekeys_dll_main\0..").expect("a file");
        folder.add(&given).map_err(|_| "refused").expect("added");
        assert!(truekeys.is_file() && !folder.mods_folder().join("avrt.dll").exists());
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
        // As Leonida Outfitters comes: the mod is there, its installer makes the rest.
        for file in ["mods/a.dll", "setup/easy.py", "Install.bat"] {
            fs::create_dir_all(above.join("makes").join(file).parent().expect("above")).expect("a folder");
            fs::write(above.join("makes").join(file), "").expect("a file");
        }
        assert!(because(folder.add(&above.join("makes"))).contains("own installer"));
        fs::remove_dir_all(above.join("makes/setup")).expect("deleted");
        assert_eq!(folder.add(&above.join("makes")).expect("added").mods, ["a.dll"]);
        fs::remove_dir_all(above).expect("deleted");
    }

    /// As Parq comes: `bin` with a part for each place.
    #[test]
    fn an_archive_laid_out_like_cnfs_folder_is_added_whole() {
        let folder = folder("whole");
        let above = folder.path().parent().expect("above").to_path_buf();
        let write = |path: &str, text: &str| {
            let path = above.join(path);
            fs::create_dir_all(path.parent().expect("above")).expect("a folder");
            fs::write(path, text).expect("a file");
        };
        write("new/README.md", "");
        write("new/bin/packages/vise_parq/vise.mod.json", r#"{ "schema": "vise.mod.v1", "id": "vise_parq", "version": "0.4.4-alpha" }"#);
        write("new/bin/packages/vise_parq/scripts/vise_parq.luau", "1");
        write("new/bin/packages/vise_parq/plugins/vise-plate.asi", "..vise_plugin_start..");
        write("new/bin/plugins/vise-parq-garage.asi", "..vise_plugin_start..");
        write("new/bin/mods/stream/addon/sign.ydr", "1");
        let zip = above.join("parq.zip");
        let tar = Command::new(r"C:\Windows\System32\tar.exe").arg("-a").arg("-cf").arg(&zip).arg("-C").arg(above.join("new")).arg(".").status();
        assert!(tar.expect("tar runs").success());
        assert_eq!(folder.add(&zip), Err(Refused::NeedsVise));
        assert_eq!(files(folder.path()), ["cnf.exe"], "nothing is added in part");

        write("bin/vise_core.dll", "1");
        write("bin/xinput1_4.dll", "1");
        let mut names = folder.add(&zip).expect("added").mods;
        names.sort();
        assert_eq!(names, ["vise-parq-garage.asi", "vise_parq"]);
        for file in [
            "packages/vise_parq/scripts/vise_parq.luau",
            "packages/vise_parq/plugins/vise-plate.asi",
            "plugins/vise-parq-garage.asi",
            "mods/stream/addon/sign.ydr",
        ] {
            assert!(folder.path().join(file).is_file(), "{file}");
        }
        assert!(!folder.path().join("README.md").exists());
        let parq = || folder.mods().into_iter().find(|one| one.place == Place::Packages).expect("it is listed");
        assert_eq!((parq().name.as_str(), parq().on, parq().version.as_deref()), ("vise_parq", true, Some("0.4.4-alpha")));
        folder.switch(&parq(), false).expect("off");
        assert!(!parq().on && folder.path().join("packages/.disabled/vise_parq/vise.mod.json").is_file());
        write("new/bin/packages/vise_parq/scripts/vise_parq.luau", "2");
        // The package on its own is an update, and it stays off.
        folder.add(&above.join("new/bin/packages/vise_parq")).expect("added");
        assert!(!parq().on);
        folder.switch(&parq(), true).expect("on");
        assert_eq!(fs::read(folder.path().join("packages/vise_parq/scripts/vise_parq.luau")).expect("the script"), b"2");
        assert_eq!(folder.files_of(&parq()), [folder.path().join("packages/vise_parq")]);

        // Only models: for VISE as well.
        write("models/mods/stream/addon/car.yft", "1");
        assert_eq!(folder.add(&above.join("models")).expect("added").mods, ["models"]);
        assert!(folder.path().join("mods/stream/addon/car.yft").is_file());
        // A plugin with a script next to it.
        write("next/plug.asi", "..vise_plugin_start..");
        write("next/scripts/lib/plug.luau", "1");
        folder.add(&above.join("next")).expect("added");
        assert!(folder.path().join("plugins/plug.asi").is_file() && folder.path().join("scripts/lib/plug.luau").is_file());
        // As Leonida Exchange comes: the plugin looks for the folder with its name next to cnf.exe.
        write("along/plugins/Market.asi", "..vise_plugin_start..");
        write("along/Market/lib/prices.luau", "1");
        write("along/scripts/market/icon.png", "1");
        write("along/native/LICENSE.txt", "1");
        assert_eq!(folder.add(&above.join("along")).expect("added").mods, ["Market.asi"]);
        for file in ["plugins/Market.asi", "Market/lib/prices.luau", "scripts/market/icon.png"] {
            assert!(folder.path().join(file).is_file(), "{file}");
        }
        assert!(!folder.path().join("native").exists());
        fs::remove_dir_all(above).expect("deleted");
    }

    /// As Valoria Weather comes.
    #[test]
    fn a_mod_for_vicehook_goes_where_that_is_done_by_vise() {
        let folder = folder("hook");
        let above = folder.path().parent().expect("above").to_path_buf();
        let write = |path: &str, text: &str| {
            let path = above.join(path);
            fs::create_dir_all(path.parent().expect("above")).expect("a folder");
            fs::write(path, text).expect("a file");
        };
        write("new/bin/plugins/snow.asi", "..ViceHook.dll..");
        write("new/source/src/lib.rs", "");
        write("one.asi", "..V\0i\0c\0e\0H\0o\0o\0k\0.\0d\0l\0l\0..");
        let new = above.join("new");
        // Without VISE they are for ViceHook.
        folder.add(&new).expect("added");
        write("bin/mods/snow.ini", "mine");
        assert_eq!(files(&folder.mods_folder()), ["snow.asi", "snow.ini"]);
        folder.switch(&folder.mods()[0], false).expect("off");
        for file in ["bin/vise_core.dll", "bin/xinput1_4.dll", "bin/ViceHook.dll"] {
            write(file, "1");
        }
        folder.add(&new).expect("added");
        folder.add(&above.join("one.asi")).expect("added");
        assert!(files(&folder.mods_folder()).is_empty());
        assert_eq!(files(&folder.path().join("plugins")), ["one.asi", "snow.asi.disabled", "snow.ini"], "it stays off");
        // ViceHook itself loads them from its own folder, and so it is when they come together.
        write("menu/ViceHook.dll", "1");
        write("menu/menu.asi", "..ViceHook.dll..");
        folder.add(&above.join("menu")).expect("added");
        folder.add(&above.join("one.asi")).expect("added");
        assert_eq!(files(&folder.mods_folder()), ["ViceHook.dll", "menu.asi", "one.asi"]);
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

        for part in ["vise_core.dll", "xinput1_4.dll", "ViceHook.dll", "vise.ini", "plugins/vise-menu.asi", "scripts/a.luau", "profiles/p.json", "Install.cmd"]
        {
            write(&format!("VISE/{part}"), "1");
        }
        assert_eq!(folder.add(&above.join("VISE")).expect("added").mods, ["VISE"]);
        assert_eq!(files(&folder.mods_folder()), ["vise_core.dll.disabled", "xinput1_4.dll.disabled"]);
        fs::remove_dir_all(folder.mods_folder()).expect("deleted");
        assert!(folder.vise_is_whole());
        assert_eq!(files(folder.path()), ["ViceHook.dll", "cnf.exe", "plugins", "profiles", "scripts", "vise.ini", "vise_core.dll", "xinput1_4.dll"]);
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
