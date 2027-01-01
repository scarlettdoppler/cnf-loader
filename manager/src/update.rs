//! Replaces this program with its newest release, and the loader in cnf's folder with the one in this program.

use std::ffi::{OsStr, OsString};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{env, fs, process, thread};

use windows::Win32::Foundation::{CloseHandle, HWND, RECT, WAIT_OBJECT_0};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowRect, IsIconic, IsZoomed, SW_SHOWMAXIMIZED, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use crate::github::{get, hashes, sha256, target};
use crate::mods::{Folder, Loader};

/// The version of this program and of the loader in it.
pub const OWN: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "/scarlettdoppler/cnf-loader/releases";
/// The program's name in a release. The user may have given it another one.
const FILE: &str = "cnf-mods.exe";
const SUMS: &str = "SHA256SUMS";
/// The ending of the program that was replaced. It is deleted by the new one, as it still runs until that is there.
const OLD: &str = "old";

/// A newer version, downloaded.
pub struct Newer {
    version: String,
    file: Vec<u8>,
}

/// The newest version, if it is newer than this one.
pub fn find() -> Result<Option<String>, String> {
    let address = target(&format!("{RELEASES}/latest"))?;
    let version = version_in(&address).ok_or("GitHub did not say what the newest version is. Try again later.")?;
    Ok(is_newer(version, OWN).then(|| version.to_owned()))
}

/// Nothing if this program's file is the one of that release already: another window has replaced it, or the release has the wrong number.
pub fn download(version: &str) -> Result<Option<Newer>, String> {
    let file = |name: &str| get(&format!("{RELEASES}/download/v{version}/{name}"), FILE, &mut |_| {});
    let sums = file(SUMS)?;
    let hash = hash_in(&String::from_utf8_lossy(&sums)).ok_or_else(|| format!("The release of version {version} has no {FILE}."))?;
    if env::current_exe().and_then(fs::read).is_ok_and(|own| sha256(&own) == hash) {
        return Ok(None);
    }
    let file = file(FILE)?;
    if sha256(&file) != hash {
        return Err(format!("The download of {FILE} was damaged on the way. Try again."));
    }
    Ok(Some(Newer { version: version.to_owned(), file }))
}

/// Puts the newer version in the place of this program and starts it. This one is to be closed then. If it fails, all is as before.
pub fn install(newer: &Newer, window: HWND, folder: Option<&Folder>) -> Result<(), String> {
    let version = &newer.version;
    let failed = |error: io::Error| match error.kind() {
        ErrorKind::PermissionDenied => format!("This program's folder cannot be written to. {version} is on github.com{RELEASES}"),
        _ => format!("{version} could not be saved: {error}"),
    };
    let program = env::current_exe().map_err(failed)?;
    // Another window of this program was faster.
    let is_there = fs::read(&program).is_ok_and(|file| file == newer.file);
    let new = beside(&program, &format!("{}.new", process::id()));
    if !is_there && let Err(error) = write(&new, &newer.file).and_then(|()| swap(&program, &new)) {
        let _ = fs::remove_file(&new);
        return Err(failed(error));
    }
    if start(&program, window, folder).unwrap_or(false) {
        return Ok(());
    }
    if !is_there {
        let _ = rename(&beside(&program, OLD), &program);
    }
    Err(format!("{version} could not be started. {OWN} has been kept."))
}

/// Whether this program has just replaced an older one.
pub fn is_fresh() -> bool {
    env::current_exe().is_ok_and(|program| beside(&program, OLD).is_file())
}

/// Deletes the program this one has replaced. It may take a moment to end.
pub fn clean() {
    let Ok(program) = env::current_exe() else { return };
    for _ in 0..100 {
        match fs::remove_file(beside(&program, OLD)) {
            Err(error) if error.kind() != ErrorKind::NotFound => thread::sleep(Duration::from_millis(100)),
            _ => return,
        }
    }
}

/// Updates the loader if an older one is installed. Not while cnf runs: its file cannot be written to then.
pub fn renew_loader(folder: &Folder) -> bool {
    matches!(folder.loader(), Loader::Old(version) if is_newer(OWN, &version)) && folder.install_loader().is_ok()
}

/// The version in the address of a release.
fn version_in(address: &str) -> Option<&str> {
    let (_, version) = address.split_once(&format!("{RELEASES}/tag/v"))?;
    numbers(version).map(|_| version)
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let number = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit()).then(|| part.parse().ok())?;
    let numbers: Option<Vec<u32>> = version.split('.').map(number).collect();
    numbers?.try_into().ok()
}

fn is_newer(version: &str, than: &str) -> bool {
    numbers(version).zip(numbers(than)).is_some_and(|(version, than)| version > than)
}

fn hash_in(sums: &str) -> Option<String> {
    hashes(sums).find(|(name, _)| *name == FILE).map(|(_, hash)| hash)
}

fn beside(program: &Path, ending: &str) -> PathBuf {
    let name = [program.file_name().unwrap_or_default(), OsStr::new("."), OsStr::new(ending)];
    program.with_file_name(name.into_iter().collect::<OsString>())
}

fn write(path: &Path, file: &[u8]) -> io::Result<()> {
    let mut to = fs::File::create(path)?;
    to.write_all(file)?;
    to.sync_all()
}

/// A program that runs can be renamed, but not written to.
fn swap(program: &Path, new: &Path) -> io::Result<()> {
    let old = beside(program, OLD);
    rename(program, &old)?;
    rename(new, program).inspect_err(|_| {
        let _ = rename(&old, program);
    })
}

/// Tries for half a second: a virus scanner may have the file open.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    for _ in 0..10 {
        match fs::rename(from, to) {
            Err(error) if error.kind() != ErrorKind::NotFound => thread::sleep(Duration::from_millis(50)),
            result => return result,
        }
    }
    fs::rename(from, to)
}

/// Starts the program with the same folder, where this window is. False if it ended at once.
fn start(program: &Path, window: HWND, folder: Option<&Folder>) -> windows::core::Result<bool> {
    let mut line = OsString::from("\"");
    line.push(program);
    line.push("\"");
    if let Some(folder) = folder {
        line.push(" \"");
        line.push(folder.path().join("cnf.exe"));
        line.push("\"");
    }
    let mut line: Vec<u16> = HSTRING::from(line.as_os_str()).iter().copied().chain([0]).collect();
    let (mut place, mut started) = (RECT::default(), PROCESS_INFORMATION::default());
    let mut how = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, dwFlags: STARTF_USESHOWWINDOW, ..Default::default() };
    // SAFETY: plain calls; texts that end with a zero, and handles that are closed once.
    unsafe {
        let (small, large) = (IsIconic(window).as_bool(), IsZoomed(window).as_bool());
        let show = match GetForegroundWindow() == window {
            _ if small => SW_SHOWMINNOACTIVE,
            false => SW_SHOWNOACTIVATE,
            true if large => SW_SHOWMAXIMIZED,
            true => SW_SHOWNORMAL,
        };
        how.wShowWindow = show.0 as u16;
        if !small && !large && GetWindowRect(window, &mut place).is_ok() {
            (how.dwFlags, how.dwX, how.dwY) = (how.dwFlags | STARTF_USEPOSITION, place.left as u32, place.top as u32);
        }
        let text = Some(PWSTR(line.as_mut_ptr()));
        CreateProcessW(&HSTRING::from(program), text, None, None, false, PROCESS_CREATION_FLAGS(0), None, PCWSTR::null(), &how, &mut started)?;
        // Until its window is there, or it is about to end.
        WaitForInputIdle(started.hProcess, 5_000);
        let runs = WaitForSingleObject(started.hProcess, 500) != WAIT_OBJECT_0;
        let _ = CloseHandle(started.hThread);
        let _ = CloseHandle(started.hProcess);
        Ok(runs)
    }
}

#[cfg(test)]
mod tests {
    use std::os::windows::fs::OpenOptionsExt;

    use super::*;

    fn folder(name: &str) -> PathBuf {
        let path = env::temp_dir().join(format!("cnf-mods-update-{}-{name}", process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("a folder");
        path
    }

    fn files(folder: &Path) -> Vec<(String, String)> {
        let read = |entry: fs::DirEntry| (entry.file_name().to_string_lossy().into_owned(), fs::read_to_string(entry.path()).expect("readable"));
        let mut files: Vec<_> = fs::read_dir(folder).expect("a folder").flatten().map(read).collect();
        files.sort();
        files
    }

    fn named(files: &[(&str, &str)]) -> Vec<(String, String)> {
        files.iter().map(|&(name, text)| (name.to_owned(), text.to_owned())).collect()
    }

    #[test]
    fn the_version_is_read_from_the_address_of_the_latest_release() {
        let at = |end: &str| version_in(&format!("https://github.com/scarlettdoppler/cnf-loader/releases{end}")).map(str::to_owned);
        assert_eq!(at("/tag/v0.3.6").as_deref(), Some("0.3.6"));
        assert_eq!(at("/tag/v10.20.30").as_deref(), Some("10.20.30"));
        for end in ["", "/latest", "/tag/", "/tag/v", "/tag/0.3.6", "/tag/v0.3", "/tag/v0.3.6.1", "/tag/v0.3.7-beta", "/tag/v0.3.+7", "/tag/v0.3.7/../x"] {
            assert_eq!(at(end), None, "{end}");
        }
        assert_eq!(version_in("https://github.com/someone/else/releases/tag/v0.3.6"), None);
        assert_eq!(version_in(""), None);
    }

    #[test]
    fn only_a_higher_number_is_newer() {
        for (version, than) in [("0.3.10", "0.3.9"), ("0.4.0", "0.3.99"), ("1.0.0", "0.99.99")] {
            assert!(is_newer(version, than), "{version} {than}");
            assert!(!is_newer(than, version), "{than} {version}");
        }
        for version in ["0.3.9", "", "0.3", "0.3.x", "v0.3.10", "0.3.10.0", "0..10", "99999999999.0.0"] {
            assert!(!is_newer(version, "0.3.9"), "{version}");
        }
        assert!(numbers(OWN).is_some());
    }

    #[test]
    fn the_hash_is_that_of_the_program() {
        let (one, other) = ("12".repeat(32), "AB".repeat(32));
        assert_eq!(hash_in(&format!("{one} *avrt.dll\n{other} *cnf-mods.exe\n")), Some(other.to_lowercase()));
        assert_eq!(hash_in(&format!("{one} *avrt.dll\n{one} *old-cnf-mods.exe\n12 *cnf-mods.exe\n")), None);
        assert_eq!(hash_in("Not Found"), None);
    }

    #[test]
    fn the_program_is_replaced_under_its_own_name() {
        let folder = folder("swap");
        let (program, new) = (folder.join("cnf-mods (1).exe"), folder.join("cnf-mods (1).exe.7.new"));
        fs::write(&program, "one").expect("a file");
        write(&new, b"two").expect("a file");
        swap(&program, &new).expect("replaced");
        assert_eq!(files(&folder), named(&[("cnf-mods (1).exe", "two"), ("cnf-mods (1).exe.old", "one")]));
        // One that could not be deleted is in the way of nothing.
        write(&new, b"three").expect("a file");
        swap(&program, &new).expect("replaced");
        assert_eq!(files(&folder), named(&[("cnf-mods (1).exe", "three"), ("cnf-mods (1).exe.old", "two")]));
        fs::remove_dir_all(folder).expect("deleted");
    }

    #[test]
    fn the_program_stays_if_it_cannot_be_replaced() {
        let folder = folder("fail");
        let (program, new) = (folder.join("cnf-mods.exe"), folder.join("cnf-mods.exe.7.new"));
        fs::write(&program, "one").expect("a file");
        assert!(swap(&program, &new).is_err(), "there is no new one");
        assert_eq!(files(&folder), named(&[("cnf-mods.exe", "one")]));
        write(&new, b"two").expect("a file");
        let open = |path: &Path| fs::OpenOptions::new().read(true).share_mode(1).open(path).expect("open");
        for held in [&new, &program] {
            let file = open(held);
            assert!(swap(&program, &new).is_err(), "{} is in use", held.display());
            drop(file);
            assert_eq!(files(&folder), named(&[("cnf-mods.exe", "one"), ("cnf-mods.exe.7.new", "two")]));
        }
        fs::remove_dir_all(folder).expect("deleted");
    }

    #[test]
    fn only_an_older_loader_that_is_not_in_use_is_updated() {
        let above = folder("loader");
        fs::write(above.join("cnf.exe"), "").expect("a file");
        let (folder, file) = (Folder::of(&above).expect("cnf's folder"), above.join("avrt.dll"));
        assert!(!renew_loader(&folder) && !file.exists(), "not installed");
        for text in ["something else".to_owned(), format!("..cnf-loader {OWN}\n.."), "..cnf-loader 99.0.0\n..".to_owned()] {
            fs::write(&file, &text).expect("a file");
            assert!(!renew_loader(&folder), "{text}");
            assert_eq!(fs::read_to_string(&file).expect("still there"), text);
        }
        fs::write(&file, "..cnf-loader 0.0.1\n..").expect("a file");
        let used = fs::OpenOptions::new().read(true).share_mode(1).open(&file).expect("open");
        assert!(!renew_loader(&folder), "in use");
        assert_eq!(folder.loader(), Loader::Old("0.0.1".into()));
        drop(used);
        assert!(renew_loader(&folder));
        assert_eq!(folder.loader(), Loader::Ready(OWN.into()));
        fs::remove_dir_all(above).expect("deleted");
    }
}
