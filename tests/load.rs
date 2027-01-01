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
fn folder(program: &str) -> PathBuf {
    let dir = built().join("load-test").join(program);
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

fn run(dir: &Path, program: &str) -> String {
    let output = Command::new(dir.join(program)).current_dir(dir).output().expect("the program starts");
    assert!(output.status.success(), "{output:?}");
    String::from_utf8_lossy(&output.stdout).replace('\r', "")
}

#[test]
fn mods_are_loaded_into_cnf_before_its_own_code() {
    let dir = folder("cnf.exe");
    assert_eq!(run(&dir, "cnf.exe"), "mod first: true\nsame answers: true\n");
    let log = std::fs::read_to_string(dir.join("mods.log")).expect("the log");
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 3, "{log}");
    assert_eq!(lines[0], concat!("cnf-loader ", env!("CARGO_PKG_VERSION")));
    assert!(lines[1].starts_with("broken.dll: not loaded: ") && lines[1].contains("193"), "{log}");
    assert_eq!(lines[2], "sample_mod.asi: loaded");
}

#[test]
fn any_other_program_gets_only_the_functions() {
    let dir = folder("other.exe");
    assert_eq!(run(&dir, "other.exe"), "mod first: false\nsame answers: true\n");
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
