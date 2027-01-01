//! The files: cnf's folder, the loader and the mods in it.

use std::cmp::Ordering;
use std::ffi::OsStr;
use std::fs;
use std::io::{Error, ErrorKind};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The loader this program installs.
const LOADER: &[u8] = include_bytes!(env!("LOADER"));
const LOADER_FILE: &str = "avrt.dll";
const PROGRAM: &str = "cnf.exe";
const OFF: &str = ".disabled";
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
    pub state: String,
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

    pub fn mods(&self) -> Vec<Mod> {
        let log = fs::read_to_string(self.0.join("mods.log")).unwrap_or_default();
        let names = fs::read_dir(self.mods_folder()).into_iter().flatten().flatten().filter(|entry| entry.path().is_file());
        let mut mods: Vec<Mod> = names.filter_map(|entry| to_mod(&entry.file_name().to_string_lossy(), &log)).collect();
        mods.sort_by_key(|one| one.name.to_lowercase());
        mods
    }

    fn file(&self, name: &str, on: bool) -> PathBuf {
        self.mods_folder().join(if on { name.to_owned() } else { format!("{name}{OFF}") })
    }

    pub fn switch(&self, name: &str, on: bool) -> Result<(), String> {
        if self.file(name, on).exists() {
            return Err(format!("{name} is there twice, switched on and off. Remove one of the two files first."));
        }
        fs::rename(self.file(name, !on), self.file(name, on)).map_err(|error| explain(&error))
    }

    /// The mod's file as it is now.
    pub fn file_of(&self, one: &Mod) -> PathBuf {
        self.file(&one.name, one.on)
    }

    /// A file with the mod's name and another ending, for example its settings.
    pub fn beside(&self, name: &str, extension: &str) -> Option<PathBuf> {
        Some(self.mods_folder().join(name).with_extension(extension)).filter(|path| path.is_file())
    }

    /// Copies a mod into the mods folder: a file, a folder, or an archive with one of them in it. `replace` is asked before a file is overwritten.
    pub fn add(&self, path: &Path, replace: &mut dyn FnMut(&str) -> bool) -> Result<(), String> {
        let mods = self.mods_folder();
        fs::create_dir_all(&mods).map_err(|error| explain(&error))?;
        let name = path.file_name().unwrap_or_default();
        if path.is_dir() {
            return match folder_with_mods(path)? {
                Some(folder) => copy_content(&folder, &mods, replace),
                None => copy(path, &mods.join(name), replace),
            };
        }
        if has_extension(path, &["zip", "7z", "rar"]) {
            let unpacked = Unpacked::new(path)?;
            let folder = folder_with_mods(&unpacked.0)?.ok_or_else(|| format!("There is no .dll or .asi file in {}.", name.to_string_lossy()))?;
            return copy_content(&folder, &mods, replace);
        }
        if has_extension(path, &["exe", "msi", "bat", "cmd", "ps1"]) {
            return Err(format!("{} is a program, not a mod. If it is an installer, start it yourself.", name.to_string_lossy()));
        }
        copy(path, &mods.join(name), replace)
    }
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

fn to_mod(file: &str, log: &str) -> Option<Mod> {
    let (name, on) = match file.len().checked_sub(OFF.len()).and_then(|at| file.split_at_checked(at)) {
        Some((name, end)) if end.eq_ignore_ascii_case(OFF) => (name, false),
        _ => (file, true),
    };
    if !has_extension(Path::new(name), &["dll", "asi"]) {
        return None;
    }
    let result = log.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(": "));
    let state = match result {
        _ if !on => "Off".to_owned(),
        None => "Not started yet".to_owned(),
        Some("loaded") => "Loaded".to_owned(),
        Some(text) => match (text.strip_prefix("left to "), text.strip_prefix("not loaded: ")) {
            (Some(other), _) => format!("Plugin of {other}"),
            (_, Some(error)) => format!("Failed: {error}"),
            _ => text.to_owned(),
        },
    };
    Some(Mod { name: name.to_owned(), on, state })
}

/// The folder nearest to the top with a mod in it. An error if there is more than one at that depth.
fn folder_with_mods(top: &Path) -> Result<Option<PathBuf>, String> {
    let mut level = vec![top.to_path_buf()];
    while !level.is_empty() {
        let (mut found, mut below) = (Vec::new(), Vec::new());
        for folder in level {
            let paths: Vec<PathBuf> = fs::read_dir(&folder).map_err(|error| explain(&error))?.flatten().map(|entry| entry.path()).collect();
            if paths.iter().any(|path| path.is_file() && has_extension(path, &["dll", "asi"])) {
                found.push(folder);
            }
            below.extend(paths.into_iter().filter(|path| path.is_dir()));
        }
        match found.len() {
            0 => level = below,
            1 => return Ok(found.pop()),
            _ => {
                let names: Vec<_> = found.iter().map(|path| path.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
                return Err(format!("There is more than one folder with mods: {}. Drop the one you want.", names.join(", ")));
            }
        }
    }
    Ok(None)
}

fn copy_content(from: &Path, to: &Path, replace: &mut dyn FnMut(&str) -> bool) -> Result<(), String> {
    for entry in fs::read_dir(from).map_err(|error| explain(&error))?.flatten() {
        copy(&entry.path(), &to.join(entry.file_name()), replace)?;
    }
    Ok(())
}

fn copy(from: &Path, to: &Path, replace: &mut dyn FnMut(&str) -> bool) -> Result<(), String> {
    if from.is_dir() {
        fs::create_dir_all(to).map_err(|error| explain(&error))?;
        return copy_content(from, to, replace);
    }
    let name = to.file_name().unwrap_or_default();
    // A mod that is switched off is replaced and stays off.
    let off = to.with_file_name([name, OsStr::new(OFF)].concat_os());
    let to = if off.is_file() { off } else { to.to_path_buf() };
    if from == to || (to.exists() && !replace(&name.to_string_lossy())) {
        return Ok(());
    }
    fs::copy(from, &to).map(drop).map_err(|error| explain(&error))
}

trait ConcatOs {
    fn concat_os(self) -> std::ffi::OsString;
}

impl ConcatOs for [&OsStr; 2] {
    fn concat_os(self) -> std::ffi::OsString {
        self.into_iter().collect()
    }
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
        let log = "cnf-loader 0.3.0\na.dll: loaded\nb.asi: left to ViceHook.dll\nc.dll: not loaded: no\n";
        let state = |file: &str| to_mod(file, log).map(|one| (one.name, one.on, one.state));
        let expected = |name: &str, on: bool, state: &str| Some((name.to_owned(), on, state.to_owned()));
        assert_eq!(state("a.dll"), expected("a.dll", true, "Loaded"));
        assert_eq!(state("b.asi"), expected("b.asi", true, "Plugin of ViceHook.dll"));
        assert_eq!(state("c.dll"), expected("c.dll", true, "Failed: no"));
        assert_eq!(state("d.dll"), expected("d.dll", true, "Not started yet"));
        assert_eq!(state("a.dll.DISABLED"), expected("a.dll", false, "Off"));
        assert_eq!(state("a.ini"), None);
        assert_eq!(state("ü"), None);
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

        let mut never = |name: &str| panic!("{name} is new");
        folder.add(&zip, &mut never).expect("added");
        assert_eq!(files(&folder.mods_folder()), ["one.dll", "one.ini", "scripts"]);
        assert!(folder.beside("one.dll", "ini").is_some());

        folder.switch("one.dll", false).expect("off");
        assert_eq!(folder.mods(), [Mod { name: "one.dll".into(), on: false, state: "Off".into() }]);
        fs::write(new.join("one.dll"), "2").expect("a file");
        folder.add(&above.join("new"), &mut |name| name == "one.dll").expect("added");
        assert_eq!(fs::read_to_string(folder.mods_folder().join("one.dll.disabled")).expect("replaced, still off"), "2");
        folder.switch("one.dll", true).expect("on");
        assert_eq!(files(&folder.mods_folder()), ["one.dll", "one.ini", "scripts"]);

        fs::create_dir_all(above.join("two/x64")).expect("a folder");
        fs::create_dir_all(above.join("two/x86")).expect("a folder");
        fs::write(above.join("two/x64/a.dll"), "").expect("a file");
        fs::write(above.join("two/x86/a.dll"), "").expect("a file");
        assert!(folder.add(&above.join("two"), &mut never).expect_err("not clear which").contains("more than one"));
        fs::write(above.join("setup.exe"), "").expect("a file");
        assert!(folder.add(&above.join("setup.exe"), &mut never).is_err());
        fs::remove_dir_all(above).expect("deleted");
    }
}
