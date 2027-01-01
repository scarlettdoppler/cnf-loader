//! Why cnf ended, and all logs in one file to send to somebody.

use std::fmt::Write as _;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use crate::github::sha256;
use crate::mods::{CREATE_NO_WINDOW, Folder, Loader, Mod, Place, State};

/// So many of cnf's logs go into a report, and so much of each file: its beginning and its end.
const LOGS: usize = 3;
const BEGINNING: u64 = 256 << 10;
const END: u64 = 1536 << 10;
/// The mark of a line in cnf's log that says why it ends.
const FATAL: &str = " FATAL ";

/// cnf's logs, the newest first. They lie next to the folder of `cnf.exe`.
fn logs(folder: &Folder) -> Vec<PathBuf> {
    let places = [folder.path().parent(), Some(folder.path())].into_iter().flatten().map(|path| path.join("logs"));
    let mut found: Vec<(SystemTime, PathBuf)> = places.flat_map(fs::read_dir).flatten().flatten().filter_map(|entry| is_log(&entry)).collect();
    found.sort_by(|a, b| b.cmp(a));
    found.into_iter().map(|(_, path)| path).collect()
}

fn is_log(entry: &fs::DirEntry) -> Option<(SystemTime, PathBuf)> {
    let (path, about) = (entry.path(), entry.metadata().ok()?);
    (about.is_file() && path.extension().is_some_and(|end| end.eq_ignore_ascii_case("log"))).then(|| Some((about.modified().ok()?, path)))?
}

/// Why cnf ended by itself the last time. Nothing if it did not.
pub fn why(folder: &Folder, mods: &[Mod]) -> Option<String> {
    reason(&read(logs(folder).first()?), mods)
}

fn reason(log: &str, mods: &[Mod]) -> Option<String> {
    let mut lines = log.lines().skip_while(|line| !line.contains(FATAL));
    let first = lines.next()?.split_once(FATAL)?.1;
    // After the part of cnf and the thread's number.
    let text = first.split_once("] ").map_or(first, |(_, text)| text).trim();
    // The places the thread came from: `#4  0x7FFA12345678 some.dll+0x1234`.
    let stack: Vec<&str> = lines
        .filter_map(|line| line.trim().strip_prefix('#')?.split_whitespace().nth(2))
        .map(|place| place.split_once("+0x").map_or(place, |(module, _)| module))
        .collect();
    let named = |module: &&&str| mods.iter().any(|one| one.name.eq_ignore_ascii_case(module));
    let by = stack.iter().find(named).map(|module| (*module).to_owned());
    if !text.starts_with("unhandled exception") {
        // What is for the makers of cnf is in the report.
        let text = text.split(" (options").next().unwrap_or(text).replace(" (unnamed)", "");
        return Some(by.map_or_else(|| text.clone(), |by| format!("{by}: {text}")));
    }
    let place = match stack.first() {
        Some(&"title") => "the game",
        Some(module) => module,
        None => "an unknown place",
    };
    Some(match by {
        Some(by) if by != place => format!("Crash in {place}, called by {by}"),
        _ => format!("Crash in {place}"),
    })
}

/// Puts cnf's last logs, those of the loader, VISE and the mods, and a list of what is installed into a `.zip` file next to cnf's logs.
pub fn save(folder: &Folder, mods: &[Mod]) -> Result<PathBuf, String> {
    let failed = |error: std::io::Error| format!("The report could not be made: {error}");
    let logs = logs(folder);
    let name = logs.first().and_then(|log| log.file_stem()).map_or_else(|| "cnf".to_owned(), |name| name.to_string_lossy().into_owned());
    let to = logs.first().and_then(|log| log.parent()).unwrap_or(folder.path()).join(format!("report-{name}.zip"));
    let parts = std::env::temp_dir().join(format!("cnf-report-{}", std::process::id()));
    let _ = fs::remove_dir_all(&parts);
    fs::create_dir_all(&parts).map_err(failed)?;
    let put = |below: &str, file: &Path| {
        let dir = parts.join(below);
        let name = file.file_name().unwrap_or_default();
        fs::create_dir_all(&dir).and_then(|()| fs::write(dir.join(name), read(file)))
    };
    let result = (|| {
        fs::write(parts.join("report.txt"), about(folder, mods, logs.first().map(PathBuf::as_path)))?;
        for log in logs.iter().take(LOGS) {
            put("cnf", log)?;
        }
        for file in ["mods.log", "vise.log", "vise.ini"].map(|name| folder.path().join(name)) {
            if file.is_file() {
                put("", &file)?;
            }
        }
        for place in [Place::Mods, Place::Plugins] {
            for file in logs_in(&folder.path().join(place.folder()), 2) {
                put(place.folder(), &file)?;
            }
        }
        let _ = fs::remove_file(&to);
        // Each by its name: Windows shows a `.zip` file made of `.` as empty.
        let names = fs::read_dir(&parts)?.map(|part| part.map(|part| part.file_name())).collect::<Result<Vec<_>, _>>()?;
        let done = Command::new("tar").creation_flags(CREATE_NO_WINDOW).args(["-a", "-c", "-f"]).arg(&to).arg("-C").arg(&parts).args(names).status()?;
        if done.success() { Ok(()) } else { Err(std::io::Error::other("the files could not be packed")) }
    })();
    let _ = fs::remove_dir_all(&parts);
    result.map(|()| to).map_err(failed)
}

/// The logs in a folder and, so many levels deep, in those in it.
fn logs_in(folder: &Path, deep: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.path().is_dir() && deep > 1 {
            found.extend(logs_in(&entry.path(), deep - 1));
        } else if let Some((_, path)) = is_log(&entry) {
            found.push(path);
        }
    }
    found
}

fn about(folder: &Folder, mods: &[Mod], log: Option<&Path>) -> String {
    let loader = match folder.loader() {
        Loader::Ready(version) | Loader::Old(version) => version,
        Loader::Other => "another avrt.dll".into(),
        Loader::Missing => "not installed".into(),
    };
    let mut text = format!("Loader: {loader}\nMod manager: {}\ncnf.exe: {}\n", env!("CARGO_PKG_VERSION"), print(&folder.path().join("cnf.exe")));
    let ended = log.map_or_else(|| "no log".into(), |log| reason(&read(log), mods).unwrap_or_else(|| "without an error in its log".into()));
    let _ = writeln!(text, "cnf ended: {ended}\n\nMods:");
    for one in mods {
        let state = match &one.state {
            _ if !one.on => "off".into(),
            State::New => "not started yet".into(),
            State::Loaded => "loaded".into(),
            State::Plugin(by) => format!("plugin of {by}"),
            State::Failed(error) => error.clone(),
        };
        let file = folder.files_of(one).last().map(|file| print(file)).unwrap_or_default();
        let _ = writeln!(text, "{} {}: {state}; {file}", one.name, one.version.as_deref().unwrap_or("-"));
    }
    text
}

/// What tells one version of a file from another.
fn print(file: &Path) -> String {
    fs::read(file).map_or_else(|error| error.to_string(), |bytes| format!("{} bytes, SHA-256 {}", bytes.len(), &sha256(&bytes)[..16]))
}

/// A log without the user's name in its paths. The middle of a long one is left out.
fn read(file: &Path) -> String {
    let part = || {
        let mut file = fs::File::open(file)?;
        let size = file.metadata()?.len();
        let mut text = Vec::new();
        if size <= BEGINNING + END {
            file.read_to_end(&mut text)?;
        } else {
            (&mut file).take(BEGINNING).read_to_end(&mut text)?;
            text.extend_from_slice(b"\n[...]\n");
            file.seek(SeekFrom::Start(size - END))?;
            file.read_to_end(&mut text)?;
        }
        Ok::<_, std::io::Error>(text)
    };
    let text = String::from_utf8_lossy(&part().unwrap_or_default()).into_owned();
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    Path::new(&home).file_name().map_or_else(|| text.clone(), |name| without_name(&text, &name.to_string_lossy()))
}

/// Puts `<user>` in the place of the name after `Users\`, `Users/` and `Users\\`.
fn without_name(text: &str, name: &str) -> String {
    let (lower, name) = (text.to_ascii_lowercase(), name.to_ascii_lowercase());
    let (mut clean, mut from) = (String::with_capacity(text.len()), 0);
    for (at, word) in lower.match_indices("users") {
        let start = at + word.len() + lower[at + word.len()..].bytes().take_while(|byte| matches!(byte, b'\\' | b'/')).count();
        if start > at + word.len() && start >= from && !name.is_empty() && lower[start..].starts_with(&name) {
            clean.push_str(&text[from..start]);
            clean.push_str("<user>");
            from = start + name.len();
        }
    }
    clean.push_str(&text[from..]);
    clean
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(name: &str) -> Mod {
        Mod { name: name.into(), on: true, place: Place::Mods, version: None, state: State::Loaded }
    }

    #[test]
    fn the_log_says_why_cnf_ended() {
        let mods = [of("Some.dll")];
        let stack =
            |first: &str| format!("   1.0 FATAL host    [5] at 0x1 {first}\n   stack:\n   #0  0x1 {first}\n   #1  0x2 some.dll+0x20\n   #2  0x3 title\n");
        let crash = "   0.5 INFO  host    [5] hello\n   1.0 FATAL host    [5] unhandled exception 0xC0000005 (access violation) on thread 5 at 0x1\n";
        assert_eq!(reason(&format!("{crash}{}", stack("cnf.exe+0x10")), &mods).as_deref(), Some("Crash in cnf.exe, called by some.dll"));
        assert_eq!(reason(&format!("{crash}{}", stack("some.dll+0x10")), &mods).as_deref(), Some("Crash in some.dll"));
        assert_eq!(reason(&format!("{crash}{}", stack("title")), &[]).as_deref(), Some("Crash in the game"));
        let asked = "   1.0 FATAL storage [5] a request (unnamed) asks for something (options 0x4, 16 bytes), which is not there\n";
        assert_eq!(reason(asked, &mods).as_deref(), Some("a request asks for something"));
        assert_eq!(reason("   0.5 INFO  host    [5] hello\n", &mods), None);
    }

    #[test]
    fn the_users_name_is_left_out() {
        let text = r"C:\Users\Some One\x, c:/users/some one/y, C:\\Users\\Some One\\z, Users, \Users\Else, É";
        assert_eq!(without_name(text, "Some One"), r"C:\Users\<user>\x, c:/users/<user>/y, C:\\Users\\<user>\\z, Users, \Users\Else, É");
    }

    #[test]
    fn a_report_has_the_logs_and_what_is_installed() {
        let path = std::env::temp_dir().join(format!("cnf-mods-test-{}-report", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        for (file, text) in [("bin/cnf.exe", ""), ("bin/mods/some.dll", "x"), ("bin/mods/some/some.log", "a"), ("bin/mods.log", "b"), ("logs/cnf-1.log", "c")] {
            fs::create_dir_all(path.join(file).parent().unwrap()).unwrap();
            fs::write(path.join(file), text).unwrap();
        }
        let folder = Folder::of(&path).unwrap();
        let file = save(&folder, &folder.mods()).unwrap();
        assert_eq!(file, path.join("logs").join("report-cnf-1.zip"));
        let list = Command::new("tar").arg("-tf").arg(&file).output().unwrap().stdout;
        let list = String::from_utf8_lossy(&list);
        for name in ["report.txt", "mods.log", "cnf/cnf-1.log", "mods/some.log"] {
            assert!(list.lines().any(|line| line == name), "{name} in {list}");
        }
        fs::remove_dir_all(&path).unwrap();
    }
}
