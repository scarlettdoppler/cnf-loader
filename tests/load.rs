//! The built DLL beside a program that imports it, with a `mods` folder, without cnf.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// The folder cargo builds into, `target/debug` or `target/release`, with the DLL in it: for a test cargo does not build a library of this kind.
fn built() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let mut build = Command::new(env!("CARGO"));
        build.args(["build", "--lib", "--locked"]).current_dir(env!("CARGO_MANIFEST_DIR"));
        if !cfg!(debug_assertions) {
            build.arg("--release");
        }
        assert!(build.status().expect("cargo runs").success(), "the DLL does not build");
        let test = std::env::current_exe().expect("the test's path");
        test.ancestors().nth(2).expect("target/<profile>/deps/<test>").to_path_buf()
    })
}

/// A new folder with the program under the name given, the DLL, and a `mods` folder with a mod, one switched off and one that is no DLL.
fn folder(test: &str, program: &str) -> PathBuf {
    let dir = built().join("load-test").join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("mods")).expect("a folder");
    let copy = |from: &str, to: &str| {
        std::fs::copy(built().join(from), dir.join(to)).unwrap_or_else(|error| panic!("{from}: {error}"));
    };
    copy("examples/host.exe", program);
    copy("avrt.dll", "avrt.dll");
    copy("examples/sample_mod.dll", "mods/sample_mod.asi");
    copy("examples/sample_mod.dll", "mods/off.dll.disabled");
    std::fs::write(dir.join("mods/broken.dll"), "no DLL").expect("a file");
    dir
}

/// What the program prints of the game it starts: the loader leaves no trace in it, and the program does not see it.
const GAME: &str = "the game returns: 4321\nits code is back: true\nthe program sees it: false\n";

fn run(dir: &Path, program: &str) -> String {
    std::fs::write(dir.join("game.exe"), "the game's file").expect("a file");
    let output = Command::new(dir.join(program)).arg(dir.join("game.exe")).current_dir(dir).output().expect("the program starts");
    assert!(output.status.success(), "{output:?}");
    String::from_utf8_lossy(&output.stdout).replace('\r', "")
}

/// What the sample mod finds of the game.
const FOUND: &str = "\
reported: larp-image-1234567805000000.dll
in the module list: 1
base name: larp-image-1234567805000000.dll
its file is there: true
by name: true
by address: true
in a snapshot: 1
memory of a DLL: true
";

#[test]
fn mods_are_loaded_into_cnf_before_its_own_code() {
    let dir = folder("load", "cnf.exe");
    assert_eq!(run(&dir, "cnf.exe"), format!("mod first: true\nsame answers: true\npads from a mod: false\n{GAME}"));
    let log = std::fs::read_to_string(dir.join("mods.log")).expect("the log");
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 4, "{log}");
    assert_eq!(lines[0], concat!("cnf-loader ", env!("CARGO_PKG_VERSION")));
    assert!(lines[1].starts_with("broken.dll: not loaded: ") && lines[1].contains("193"), "{log}");
    assert_eq!(lines[2], "sample_mod.asi: loaded");
    assert_eq!(lines[3], "game: at 0x140000000, shown to mods as larp-image-1234567805000000.dll");
}

#[test]
fn a_mod_finds_the_game_in_every_way_it_would_under_larp() {
    let dir = folder("game", "cnf.exe");
    run(&dir, "cnf.exe");
    let found = std::fs::read_to_string(dir.join("sample_mod.game.txt")).expect("the game was reported");
    assert_eq!(found, format!("{FOUND}pads from a mod: false\n"));
    let file = dir.join("cnf-loader/larp-image-1234567805000000.dll");
    assert_eq!(std::fs::read_to_string(file).expect("the game's file"), "the game's file");
}

/// VISE's own install: nothing of it is in the `mods` folder, which does not even have to be there.
#[test]
fn vise_finds_the_game_next_to_the_program() {
    let dir = folder("vise", "cnf.exe");
    std::fs::remove_dir_all(dir.join("mods")).expect("no mods");
    for name in ["xinput1_4.dll", "vise_core.dll"] {
        std::fs::copy(built().join("examples/sample_mod.dll"), dir.join(name)).expect("a file");
    }
    assert!(run(&dir, "cnf.exe").ends_with(&format!("pads from a mod: true\n{GAME}")));
    let found = std::fs::read_to_string(dir.join("sample_mod.game.txt")).expect("the game was reported");
    assert_eq!(found, format!("{FOUND}pads from a mod: true\n"));
    let log = std::fs::read_to_string(dir.join("mods.log")).expect("the log");
    assert!(log.contains("\nvise_core.dll: next to cnf.exe, started by xinput1_4.dll\n"), "{log}");
}

/// The same files in the `mods` folder: the program gets the pads from the mod there.
#[test]
fn vise_finds_the_game_from_the_mods_folder() {
    let dir = folder("vise-in-mods", "cnf.exe");
    for name in ["xinput1_4.dll", "vise_core.dll"] {
        std::fs::copy(built().join("examples/sample_mod.dll"), dir.join("mods").join(name)).expect("a file");
    }
    assert_eq!(run(&dir, "cnf.exe"), format!("mod first: true\nsame answers: true\npads from a mod: true\n{GAME}"));
    let found = std::fs::read_to_string(dir.join("sample_mod.game.txt")).expect("the game was reported");
    assert_eq!(found, format!("{FOUND}pads from a mod: true\n"));
}

/// A mod changes what Windows' DLL exports. The program has its imports already, and gets the mod's function all the same.
#[test]
fn a_replaced_export_reaches_the_program() {
    let dir = folder("export", "cnf.exe");
    std::fs::copy(built().join("examples/sample_mod.dll"), dir.join("mods/export_mod.dll")).expect("a file");
    assert_eq!(run(&dir, "cnf.exe"), format!("mod first: true\nsame answers: true\npads from a mod: true\n{GAME}"));
}

/// A mod that calls a function cnf does not have is told so. The program itself gets cnf's own.
#[test]
fn a_function_cnf_does_not_have_does_not_end_it_for_a_mod() {
    let dir = folder("gaps", "cnf.exe");
    std::fs::copy(built().join("examples/sample_mod.dll"), dir.join("mods/asks.dll")).expect("a file");
    let found = "the program: 77\nXGameSave interface: 0x80004001\nIGameInputReading: 0x0\nIAcpHal: 0x80004001\n";
    assert_eq!(run(&dir, "cnf.exe"), format!("mod first: true\nsame answers: true\npads from a mod: false\n{GAME}{found}"));
    let log = std::fs::read_to_string(dir.join("mods.log")).expect("the log");
    assert!(log.contains("\nasks.dll: called function 26 of XGameSave interface, which cnf does not have\n"), "{log}");
}

/// For a mod that compares the beginning of the game's lock it is the game's again, and the lock is still cnf's.
#[test]
fn the_lock_begins_as_the_games() {
    let dir = folder("lock", "cnf.exe");
    std::fs::copy(built().join("examples/sample_mod.dll"), dir.join("mods/native_input.dll")).expect("a file");
    let found = "the lock begins as the game's: true\nthe lock is the program's: true, registers kept: true, answer: 99\n";
    assert_eq!(run(&dir, "cnf.exe"), format!("mod first: true\nsame answers: true\npads from a mod: false\n{GAME}{found}"));
}

/// A mod that was made for cnf finds the game by itself and is not told of it. The others are.
#[test]
fn a_mod_that_knows_cnf_is_left_to_itself() {
    let dir = folder("knows-cnf", "cnf.exe");
    std::fs::copy(built().join("examples/sample_mod.dll"), dir.join("mods/knows_cnf.dll")).expect("a file");
    assert_eq!(run(&dir, "cnf.exe"), format!("mod first: true\nsame answers: true\npads from a mod: false\n{GAME}"));
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).expect(name);
    assert_eq!(read("knows_cnf.txt"), "found by itself\n");
    assert_eq!(read("sample_mod.game.txt"), format!("{FOUND}pads from a mod: false\n"));
    assert!(read("mods.log").contains("\nknows_cnf.dll: finds the game by itself\n"));
}

/// A mod that decides about the others is loaded before them, and they wait for it: those it does not allow are never loaded, VISE among them.
#[test]
fn a_mod_decides_about_the_others() {
    let dir = folder("first", "cnf.exe");
    let copy = |from: &str, to: &str| {
        std::fs::copy(built().join("examples").join(from), dir.join(to)).expect("a file");
    };
    copy("first_mod.dll", "mods/first_mod.dll");
    copy("sample_mod.dll", "mods/allowed.dll");
    copy("sample_mod.dll", "xinput1_4.dll");
    copy("sample_mod.dll", "vise_core.dll");
    let log = || std::fs::read_to_string(dir.join("mods.log")).expect("the log");
    let answers = format!("mod first: false\nsame answers: true\npads from a mod: true\n{GAME}");

    assert_eq!(run(&dir, "cnf.exe"), answers);
    let first = log();
    let lines: Vec<&str> = first.lines().skip(1).collect();
    let left_out = |name: &str| format!("{name}: left out by first_mod.dll");
    assert_eq!(lines[..5], ["first_mod.dll: loaded", &left_out("vise_core.dll"), "allowed.dll: loaded", &left_out("broken.dll"), &left_out("sample_mod.asi")]);
    assert!(lines[5].starts_with("game: at "), "{first}");

    std::fs::remove_file(dir.join("sample_mod.txt")).expect("left by the mod allowed");
    std::fs::write(dir.join("all.txt"), "").expect("a file");
    assert_eq!(run(&dir, "cnf.exe"), answers);
    let all = log();
    assert!(!all.contains("left out") && all.contains("\nsample_mod.asi: loaded\n"), "{all}");
    assert!(all.contains("\nvise_core.dll: next to cnf.exe, started by xinput1_4.dll\n"), "{all}");
}

#[test]
fn any_other_program_gets_only_the_functions() {
    let dir = folder("other", "other.exe");
    assert_eq!(run(&dir, "other.exe"), format!("mod first: false\nsame answers: true\npads from a mod: false\n{GAME}"));
    assert!(!dir.join("mods.log").exists());
}

#[test]
fn every_function_of_windows_avrt_is_exported() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
    }
    const NAMES: [&str; 20] = [
        "AvCreateTaskIndex",
        "AvQuerySystemResponsiveness",
        "AvQueryTaskIndexValue",
        "AvRevertMmThreadCharacteristics",
        "AvRtCreateThreadOrderingGroup",
        "AvRtCreateThreadOrderingGroupExA",
        "AvRtCreateThreadOrderingGroupExW",
        "AvRtDeleteThreadOrderingGroup",
        "AvRtJoinThreadOrderingGroup",
        "AvRtLeaveThreadOrderingGroup",
        "AvRtWaitOnThreadOrderingGroup",
        "AvSetMmMaxThreadCharacteristicsA",
        "AvSetMmMaxThreadCharacteristicsW",
        "AvSetMmThreadCharacteristicsA",
        "AvSetMmThreadCharacteristicsW",
        "AvSetMmThreadPriority",
        "AvSetMultimediaMode",
        "AvTaskIndexYield",
        "AvTaskIndexYieldCancel",
        "AvThreadOpenTaskIndex",
    ];
    let path: Vec<u16> = built().join("avrt.dll").as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: a path and names that end with a zero.
    unsafe {
        let module = LoadLibraryW(path.as_ptr());
        assert!(!module.is_null(), "{}", std::io::Error::last_os_error());
        for name in NAMES {
            assert!(!GetProcAddress(module, format!("{name}\0").as_ptr()).is_null(), "{name}");
        }
    }
}
