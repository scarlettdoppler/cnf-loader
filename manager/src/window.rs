//! The window: a list like a game's menu, drawn by [`crate::look`], worked with the mouse or the keys it names at the bottom.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::{OsString, c_void};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{InvalidateRect, ValidateRect};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_HDROP;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OPENFILENAMEW,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{
    DROPFILES, DragAcceptFiles, DragFinish, DragQueryFileW, FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, HDROP, SHFILEOPSTRUCTW,
    SHFileOperationW, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use crate::look::*;
use crate::mods::{Folder, Loader, Mod, Place, Refused, State};
use crate::update::{self, Newer};
use crate::{report, vise};

const EDGE: f32 = 28.0;
const HEAD: f32 = 92.0;
/// A line for what the mods need, the loader, and VISE as long as it is not there, and for how cnf ended if that was by itself.
const NEED: f32 = 50.0;
const ROW: f32 = 46.0;
const FOOT: f32 = 62.0;
/// The timers: what moves, and the note at the bottom that goes again.
const MOVE: usize = 1;
const FORGET: usize = 2;
/// The message that there is something in `App::news`.
const NEWS: u32 = WM_APP;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Change,
    Check,
    Install,
    InstallVise,
    Start,
    Add,
    Select(usize),
    Switch(usize),
    Settings,
    Log,
    Report,
    Files,
    Remove,
}

struct Note {
    text: String,
    rgb: u32,
    until: Instant,
}

/// What the other threads say.
enum News {
    /// So much of VISE is there.
    Percent(u32),
    /// VISE's version that is installed now, or why none is.
    Vise(Result<String, String>),
    /// There is a newer version of this program, which is downloaded now.
    Found(String),
    /// It is there. None if there is no newer one.
    Checked(Result<Option<Newer>, String>),
}

/// A newer version of this program.
#[derive(Default)]
enum Update {
    #[default]
    Unknown,
    Checking,
    Downloading(String),
    /// Waits until nothing else is going on.
    Ready(Newer),
}

struct App {
    look: Option<Look>,
    folder: Option<Folder>,
    loader: Option<Loader>,
    mods: Vec<Mod>,
    has_vise: bool,
    /// Why cnf ended the last time, if it did so by itself.
    why: Option<String>,
    /// While VISE is downloaded: how much is there, in percent.
    getting: Option<u32>,
    update: Update,
    /// Whether the user asked for a newer version, and is told if there is none.
    asked: bool,
    /// How many things are going on that the change to a newer version would interrupt.
    busy: u32,
    news: (Sender<News>, Receiver<News>),
    /// Mods that need VISE, added when it is there.
    waiting: Vec<PathBuf>,
    /// The row with the bar: a mod, or the one after the last, which adds mods.
    chosen: usize,
    hover: Option<Action>,
    /// What can be pressed where, as it was drawn last.
    spots: Vec<(Rect, Action)>,
    scroll: f32,
    /// How far each switch is on, by the mod's name; it moves to where it belongs.
    switches: BTreeMap<String, f32>,
    note: Option<Note>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Not to be held while a dialog is open: the window draws itself meanwhile.
fn with<T: Default>(f: impl FnOnce(&mut App) -> T) -> T {
    APP.with_borrow_mut(|app| app.as_mut().map(f).unwrap_or_default())
}

pub fn run(start: Option<PathBuf>) -> windows::core::Result<()> {
    let folder = [start, std::env::current_exe().ok(), remembered()].into_iter().flatten().find_map(|path| Folder::of(&path));
    let look = Some(Look::new()?);
    let app = App {
        look,
        folder,
        loader: None,
        mods: Vec::new(),
        has_vise: false,
        why: None,
        getting: None,
        update: Update::Unknown,
        asked: false,
        busy: 0,
        news: channel(),
        waiting: Vec::new(),
        chosen: 0,
        hover: None,
        spots: Vec::new(),
        scroll: 0.0,
        switches: BTreeMap::new(),
        note: None,
    };
    APP.set(Some(app));
    // SAFETY: plain use of the window functions; texts end with a zero.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let icon = LoadIconW(Some(instance.into()), PCWSTR(std::ptr::without_provenance(1))).or_else(|_| LoadIconW(None, IDI_APPLICATION))?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(on_message),
            hInstance: instance.into(),
            hIcon: icon,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("cnf-mods"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        let size = |units: i32| units * GetDpiForSystem() as i32 / 96;
        let style = WS_OVERLAPPEDWINDOW;
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class.lpszClassName,
            w!("cnf mods"),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            size(800),
            size(600),
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        let (dark, caption) = (1i32, COLORREF(BAND.swap_bytes() >> 8));
        let _ = DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
        let _ = DwmSetWindowAttribute(window, DWMWA_CAPTION_COLOR, (&raw const caption).cast(), 4);
        DragAcceptFiles(window, true);
        read(window);
        if update::is_fresh() {
            note(window, format!("Updated to {}.", update::OWN), GOOD);
            std::thread::spawn(update::clean);
        }
        check(window, false);
        let _ = ShowWindow(window, SW_SHOWDEFAULT);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    // While the libraries it draws with are still there.
    drop(APP.take());
    Ok(())
}

unsafe extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let place = || ((l.0 & 0xFFFF) as i16, (l.0 >> 16 & 0xFFFF) as i16);
    // SAFETY: the window's own messages, with the arguments Windows gives them.
    unsafe {
        match message {
            WM_PAINT => {
                let _ = ValidateRect(Some(window), None);
                with(|app| app.paint(window));
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_SIZE => redraw(window),
            WM_DPICHANGED => {
                let place = &*(l.0 as *const RECT);
                let _ = SetWindowPos(window, None, place.left, place.top, place.right - place.left, place.bottom - place.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            WM_GETMINMAXINFO => {
                let limits = &mut *(l.0 as *mut MINMAXINFO);
                let size = |units: i32| units * GetDpiForWindow(window).max(96) as i32 / 96;
                (limits.ptMinTrackSize.x, limits.ptMinTrackSize.y) = (size(660), size(400));
            }
            // The game may have run meanwhile, or files may have changed.
            WM_ACTIVATE if w.0 & 0xFFFF != 0 => {
                read(window);
                return DefWindowProcW(window, message, w, l);
            }
            WM_MOUSEMOVE => {
                let hover = spot(window, place());
                if with(|app| std::mem::replace(&mut app.hover, hover) != hover) {
                    let mut leave = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut leave);
                    redraw(window);
                }
            }
            WM_MOUSELEAVE => {
                with(|app| app.hover = None);
                redraw(window);
            }
            WM_SETCURSOR if l.0 & 0xFFFF == HTCLIENT as isize => {
                let hand = with(|app| app.hover.is_some_and(|action| !matches!(action, Action::Select(_))));
                SetCursor(LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }).ok());
                return LRESULT(1);
            }
            WM_LBUTTONDOWN => {
                if let Some(action) = spot(window, place()) {
                    busy(window, || act(window, action));
                }
            }
            WM_MOUSEWHEEL => {
                with(|app| app.scroll -= f32::from((w.0 >> 16 & 0xFFFF) as i16) / 120.0 * ROW * 1.5);
                redraw(window);
            }
            WM_KEYDOWN => busy(window, || key(window, VIRTUAL_KEY(w.0 as u16))),
            // The window is moved, or its menu is open.
            WM_ENTERSIZEMOVE | WM_ENTERMENULOOP => with(|app| app.busy += 1),
            WM_EXITSIZEMOVE | WM_EXITMENULOOP => {
                with(|app| app.busy = app.busy.saturating_sub(1));
                renew(window);
            }
            WM_TIMER if w.0 == MOVE => {
                if !with(App::move_on) {
                    let _ = KillTimer(Some(window), MOVE);
                }
                redraw(window);
            }
            WM_TIMER => {
                with(|app| {
                    if app.note.as_ref().is_some_and(|note| note.until <= Instant::now()) {
                        app.note = None;
                    }
                });
                redraw(window);
                renew(window);
            }
            WM_DROPFILES => {
                let drop = HDROP(w.0 as *mut c_void);
                let mut paths = Vec::new();
                for i in 0..DragQueryFileW(drop, u32::MAX, None) {
                    let mut text = vec![0; DragQueryFileW(drop, i, None) as usize + 1];
                    let length = DragQueryFileW(drop, i, Some(&mut text));
                    paths.push(PathBuf::from(OsString::from_wide(&text[..length as usize])));
                }
                DragFinish(drop);
                busy(window, || add(window, &paths));
            }
            NEWS => busy(window, || hear(window)),
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(window, message, w, l),
        }
    }
    LRESULT(0)
}

fn redraw(window: HWND) {
    // SAFETY: plain call.
    let _ = unsafe { InvalidateRect(Some(window), None, false) };
}

fn spot(window: HWND, place: (i16, i16)) -> Option<Action> {
    // SAFETY: plain call.
    let scale = unsafe { GetDpiForWindow(window) }.max(96) as f32 / 96.0;
    let (x, y) = (f32::from(place.0) / scale, f32::from(place.1) / scale);
    // What was drawn last lies on top.
    with(|app| app.spots.iter().rev().find(|(area, _)| inside(area, x, y)).map(|&(_, action)| action))
}

/// Does something the change to a newer version has to wait for.
fn busy(window: HWND, work: impl FnOnce()) {
    with(|app| app.busy += 1);
    work();
    with(|app| app.busy = app.busy.saturating_sub(1));
    renew(window);
}

/// Reads the folder again, and updates the loader in it if that is possible.
fn read(window: HWND) {
    let renewed = with(|app| {
        let renewed = app.folder.as_ref().is_some_and(update::renew_loader);
        app.loader = app.folder.as_ref().map(Folder::loader);
        app.mods = app.folder.as_ref().map(Folder::mods).unwrap_or_default();
        app.has_vise = app.folder.as_ref().is_some_and(Folder::vise_is_whole);
        app.why = app.folder.as_ref().and_then(|folder| report::why(folder, &app.mods));
        app.chosen = app.chosen.min(app.mods.len());
        let places: Vec<(String, f32)> = app.mods.iter().map(|one| (one.name.clone(), f32::from(u8::from(one.on)))).collect();
        let old = std::mem::take(&mut app.switches);
        app.switches = places
            .into_iter()
            .map(|(name, at)| {
                let at = old.get(&name).copied().unwrap_or(at);
                (name, at)
            })
            .collect();
        renewed
    });
    if renewed {
        note(window, format!("Loader updated to {}.", update::OWN), GOOD);
    }
    // SAFETY: a timer of this window.
    unsafe { SetTimer(Some(window), MOVE, 15, None) };
    redraw(window);
}

fn note(window: HWND, text: String, rgb: u32) {
    let time = Duration::from_secs(if rgb == BAD { 9 } else { 5 });
    with(|app| app.note = Some(Note { text, rgb, until: Instant::now() + time }));
    // SAFETY: a timer of this window.
    unsafe { SetTimer(Some(window), FORGET, time.as_millis() as u32 + 50, None) };
    redraw(window);
}

fn key(window: HWND, key: VIRTUAL_KEY) {
    let (chosen, last) = with(|app| (app.chosen, app.mods.len()));
    let select = |to: usize| {
        with(|app| {
            app.chosen = to;
            app.show_chosen();
        });
        redraw(window);
    };
    match key {
        VK_UP => select(chosen.saturating_sub(1)),
        VK_DOWN => select((chosen + 1).min(last)),
        VK_HOME => select(0),
        VK_END => select(last),
        VK_SPACE | VK_RETURN => act(window, if chosen == last { Action::Add } else { Action::Switch(chosen) }),
        VK_A => act(window, Action::Add),
        VK_S => act(window, Action::Settings),
        VK_L => act(window, Action::Log),
        VK_R => act(window, Action::Report),
        VK_F => act(window, Action::Files),
        VK_DELETE => act(window, Action::Remove),
        VK_F5 => read(window),
        _ => {}
    }
}

fn act(window: HWND, action: Action) {
    if action == Action::Change {
        if let Some(path) = choose(window, "Choose cnf.exe", "cnf.exe\0cnf.exe\0", false).pop() {
            if let Some(folder) = Folder::of(&path) {
                remember(folder.path());
                with(|app| {
                    app.folder = Some(folder);
                    app.waiting.clear();
                });
            }
            read(window);
        }
        return;
    }
    if action == Action::Check {
        // One that is there already no longer waits for what the user still has to do.
        let ready = with(|app| {
            let ready = matches!(app.update, Update::Ready(_)) && app.getting.is_none();
            if ready {
                app.waiting.clear();
                app.note = None;
            }
            ready
        });
        if !ready {
            check(window, true);
        }
        return;
    }
    let Some(folder) = with(|app| app.folder.clone()) else {
        return;
    };
    let chosen = |f: &dyn Fn(&Mod) -> Option<PathBuf>| with(|app| app.mods.get(app.chosen).and_then(f));
    match action {
        Action::Change | Action::Check => {}
        Action::Install => {
            let (other, truekeys) = (folder.loader() == Loader::Other, folder.has_truekeys_beside());
            match folder.install_loader() {
                Ok(()) if truekeys => note(window, "Loader installed. truekeys is now one of the mods.".into(), GOOD),
                Ok(()) if other => note(window, "Loader installed. The avrt.dll that was there is now avrt.dll.old.".into(), GOOD),
                Ok(()) => note(window, "Loader installed.".into(), GOOD),
                Err(error) => note(window, error, BAD),
            }
            read(window);
        }
        Action::InstallVise => get_vise(window, folder),
        Action::Add => {
            let kinds = "Mods (*.zip, *.dll, *.asi, *.luau)\0*.zip;*.7z;*.rar;*.dll;*.asi;*.luau\0";
            add(window, &choose(window, "Add mods", kinds, true));
        }
        Action::Select(index) => {
            with(|app| app.chosen = index);
            redraw(window);
        }
        Action::Switch(index) => {
            let result = with(|app| {
                app.chosen = index;
                app.mods.get(index).map(|one| folder.switch(one, !one.on))
            });
            if let Some(Err(error)) = result {
                note(window, error, BAD);
            }
            read(window);
        }
        Action::Settings => {
            if let Some(file) = chosen(&|one| folder.beside(one, "ini")) {
                open(window, &file, &folder);
            }
        }
        Action::Log => {
            let file = chosen(&|one| folder.beside(one, "log")).unwrap_or_else(|| folder.path().join("mods.log"));
            if file.is_file() {
                open(window, &file, &folder);
            } else {
                note(window, "There is no log yet. cnf writes it when it starts.".into(), WARM);
            }
        }
        Action::Report => match with(|app| Some(report::save(&folder, &app.mods))).unwrap_or_else(|| Err(String::new())) {
            Ok(file) => {
                show_file(window, &file);
                let how = if copy(window, &file) { "Paste it into a chat with Ctrl+V." } else { "It is the file that is marked." };
                note(window, format!("Report with all logs saved. {how}"), GOOD);
            }
            Err(error) => note(window, error, BAD),
        },
        Action::Files => {
            let _ = std::fs::create_dir_all(folder.mods_folder());
            open(window, &folder.mods_folder(), &folder);
        }
        Action::Remove => {
            let files = with(|app| app.mods.get(app.chosen).map(|one| (shown(one), folder.files_of(one))));
            if let Some((name, files)) = files {
                if files.iter().all(|file| recycle(window, file)) {
                    note(window, format!("{name} is in the recycle bin."), DIM);
                } else {
                    note(window, format!("{name} could not be removed. Close the game first."), BAD);
                }
                read(window);
            }
        }
        Action::Start => {
            let script = folder.path().parent().map(|above| above.join("launch.cmd")).filter(|path| path.is_file());
            open(window, &script.unwrap_or_else(|| folder.path().join("cnf.exe")), &folder);
        }
    }
}

/// Does something on a thread of its own. `hear` gets what it tells.
fn aside(window: HWND, work: impl FnOnce(&dyn Fn(News)) + Send + 'static) {
    let Some(send) = with(|app| Some(app.news.0.clone())) else {
        return;
    };
    let window = window.0 as usize;
    std::thread::spawn(move || {
        work(&|news| {
            let _ = send.send(news);
            // SAFETY: a message without a pointer; it goes nowhere if the window is gone.
            let _ = unsafe { PostMessageW(Some(HWND(window as *mut c_void)), NEWS, WPARAM(0), LPARAM(0)) };
        });
    });
}

/// Downloads and installs VISE.
fn get_vise(window: HWND, folder: Folder) {
    let free = with(|app| {
        let free = app.getting.is_none();
        if free {
            (app.getting, app.note) = (Some(0), None);
        }
        free
    });
    if !free {
        return;
    }
    redraw(window);
    aside(window, move |tell| {
        let mut last = 0;
        let file = vise::download(|percent| {
            if std::mem::replace(&mut last, percent) != percent {
                tell(News::Percent(percent));
            }
        });
        let installed = file.and_then(|file| match folder.add(&file.path) {
            Ok(_) => Ok(file.version.clone()),
            Err(Refused::Because(error)) => Err(error),
            Err(Refused::NeedsVise) => Err("VISE's download has no VISE in it.".into()),
        });
        tell(News::Vise(installed));
    });
}

/// Looks for a newer version of this program and downloads it. `asked`: by the user.
fn check(window: HWND, asked: bool) {
    let free = with(|app| {
        app.asked |= asked;
        let free = matches!(app.update, Update::Unknown);
        if free {
            app.update = Update::Checking;
        }
        free
    });
    redraw(window);
    if free {
        aside(window, |tell| {
            let newer = update::find().and_then(|version| {
                version.map_or(Ok(None), |version| {
                    tell(News::Found(version.clone()));
                    update::download(&version)
                })
            });
            tell(News::Checked(newer));
        });
    }
}

/// Changes to the newer version if there is one, nothing else is going on and there is nothing left to read.
fn renew(window: HWND) {
    let ready = with(|app| {
        let free = app.busy == 0 && app.getting.is_none() && app.waiting.is_empty() && app.note.is_none();
        (free && matches!(app.update, Update::Ready(_))).then(|| (std::mem::take(&mut app.update), app.folder.clone()))
    });
    let Some((Update::Ready(newer), folder)) = ready else {
        return;
    };
    match update::install(&newer, window, folder.as_ref()) {
        // SAFETY: the window of this thread.
        Ok(()) => drop(unsafe { DestroyWindow(window) }),
        Err(error) => note(window, error, BAD),
    }
}

fn hear(window: HWND) {
    while let Some(news) = with(|app| app.news.1.try_recv().ok()) {
        match news {
            News::Percent(percent) => with(|app| app.getting = Some(percent)),
            News::Vise(result) => {
                with(|app| app.getting = None);
                match result {
                    Err(error) => note(window, error, BAD),
                    Ok(version) => {
                        read(window);
                        note(window, format!("VISE {version} installed. In the game, Insert opens its menu."), GOOD);
                        add(window, &with(|app| std::mem::take(&mut app.waiting)));
                    }
                }
            }
            News::Found(version) => with(|app| app.update = Update::Downloading(version)),
            News::Checked(result) => {
                let asked = with(|app| {
                    app.update = Update::Unknown;
                    std::mem::take(&mut app.asked)
                });
                match result {
                    Ok(Some(newer)) => with(|app| app.update = Update::Ready(newer)),
                    Ok(None) if asked => note(window, "Up to date.".into(), GOOD),
                    Err(error) if asked => note(window, error, BAD),
                    _ => {}
                }
            }
        }
    }
    redraw(window);
}

fn add(window: HWND, paths: &[PathBuf]) {
    let Some(folder) = with(|app| app.folder.clone()) else {
        return;
    };
    let (mut names, mut kept, mut failed) = (Vec::new(), false, None);
    for path in paths {
        match folder.add(path) {
            Ok(added) => {
                names.extend(added.mods);
                kept |= added.kept;
            }
            Err(Refused::Because(error)) => failed = Some(error),
            Err(Refused::NeedsVise) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                failed = Some(format!("{name} needs VISE. Press Install next to VISE, and it is added as well."));
                with(|app| app.waiting.push(path.clone()));
            }
        }
    }
    read(window);
    // VISE itself was among them, after mods that need it.
    if folder.has_vise() {
        let waiting = with(|app| std::mem::take(&mut app.waiting));
        if !waiting.is_empty() {
            return add(window, &waiting);
        }
    }
    if let Some(name) = names.first() {
        with(|app| {
            app.chosen = app.mods.iter().position(|one| one.name == *name).unwrap_or(app.chosen);
            app.show_chosen();
        });
    }
    let kept = if kept { " Settings that were there have been kept." } else { "" };
    match (failed, names.as_slice()) {
        (Some(error), _) => note(window, error, BAD),
        (None, []) => {}
        (None, [name]) => note(window, format!("{} added.{kept}", stem(name)), GOOD),
        (None, several) => note(window, format!("{} files added.{kept}", several.len()), GOOD),
    }
}

/// Opens a file or folder as a double click does.
fn open(window: HWND, path: &Path, folder: &Folder) {
    // SAFETY: texts that end with a zero.
    let result = unsafe { ShellExecuteW(Some(window), None, &HSTRING::from(path), None, &HSTRING::from(folder.path()), SW_SHOWNORMAL) };
    if result.0 as usize <= 32 {
        note(window, format!("{} could not be opened.", path.display()), BAD);
    }
}

/// Opens the folder of a file with the file marked.
fn show_file(window: HWND, file: &Path) {
    let what = HSTRING::from(format!("/select,\"{}\"", file.display()));
    // SAFETY: texts that end with a zero.
    unsafe { ShellExecuteW(Some(window), None, w!("explorer.exe"), &what, None, SW_SHOWNORMAL) };
}

/// Copies a file as Explorer does.
fn copy(window: HWND, file: &Path) -> bool {
    let about = DROPFILES { pFiles: size_of::<DROPFILES>() as u32, fWide: true.into(), ..Default::default() };
    let names: Vec<u16> = file.as_os_str().encode_wide().chain([0, 0]).collect();
    // SAFETY: memory of the size asked for, which belongs to Windows once it has taken it.
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, size_of::<DROPFILES>() + 2 * names.len()) else {
            return false;
        };
        let to = GlobalLock(memory).cast::<u8>();
        if to.is_null() || OpenClipboard(Some(window)).is_err() {
            return false;
        }
        to.cast::<DROPFILES>().write_unaligned(about);
        to.add(size_of::<DROPFILES>()).copy_from_nonoverlapping(names.as_ptr().cast(), 2 * names.len());
        let _ = GlobalUnlock(memory);
        let done = EmptyClipboard().is_ok() && SetClipboardData(CF_HDROP.0.into(), Some(HANDLE(memory.0))).is_ok();
        let _ = CloseClipboard();
        done
    }
}

fn recycle(window: HWND, path: &Path) -> bool {
    let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let flags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16;
    let mut action = SHFILEOPSTRUCTW { hwnd: window, wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()), fFlags: flags, ..Default::default() };
    // SAFETY: a list of one path that ends with two zeros.
    unsafe { SHFileOperationW(&mut action) == 0 && !path.exists() }
}

/// `kinds` is a list of names and patterns, each of them followed by a zero.
fn choose(window: HWND, title: &str, kinds: &str, several: bool) -> Vec<PathBuf> {
    let (title, kinds, mut file) = (HSTRING::from(title), HSTRING::from(kinds), vec![0u16; 32_768]);
    let more = if several { OFN_ALLOWMULTISELECT | OFN_EXPLORER } else { Default::default() };
    let mut request = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: window,
        lpstrFilter: PCWSTR(kinds.as_ptr()),
        lpstrFile: PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | more,
        ..Default::default()
    };
    // SAFETY: a record of the size given, with buffers that live as long as the call.
    if !unsafe { GetOpenFileNameW(&mut request) }.as_bool() {
        return Vec::new();
    }
    // One path, or a folder and the names of files in it.
    let mut parts = file.split(|&c| c == 0).take_while(|part| !part.is_empty()).map(|part| PathBuf::from(OsString::from_wide(part)));
    let first = parts.next().unwrap_or_default();
    let names: Vec<PathBuf> = parts.map(|name| first.join(name)).collect();
    if names.is_empty() { vec![first] } else { names }
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

fn shown(one: &Mod) -> String {
    stem(&one.name).to_owned()
}

/// The dot and the words behind a mod.
fn told(one: &Mod) -> (u32, String, u32) {
    match (&one.state, one.place) {
        _ if !one.on => (HAIR, "Off".into(), DIM),
        (State::Loaded, _) => (GOOD, "Loaded".into(), DIM),
        (State::New, _) => (ACCENT, "Not started yet".into(), DIM),
        (State::Plugin(_), Place::Scripts) => (ACCENT, "VISE script".into(), DIM),
        (State::Plugin(_), Place::Packages) => (ACCENT, "VISE package".into(), DIM),
        (State::Plugin(other), _) => (ACCENT, format!("{} plugin", stem(other)), DIM),
        (State::Failed(error), _) => (BAD, error.clone(), BAD),
    }
}

impl App {
    /// Moves the switches on. False when all are where they belong.
    fn move_on(&mut self) -> bool {
        let mut moving = false;
        for one in &self.mods {
            let to = f32::from(u8::from(one.on));
            let at = self.switches.entry(one.name.clone()).or_insert(to);
            *at = if (to - *at).abs() < 0.13 { to } else { *at + 0.13 * (to - *at).signum() };
            moving |= *at != to;
        }
        moving
    }

    fn show_chosen(&mut self) {
        // The list's height is known when it is drawn; `paint` keeps the row inside then.
        self.scroll = f32::NAN;
    }

    fn paint(&mut self, window: HWND) {
        self.spots.clear();
        // Out of the way while it draws, which changes the rest.
        if let Some(mut look) = self.look.take() {
            let _ = look.paint(window, |look, width, height| self.draw(look, width, height));
            self.look = Some(look);
        }
    }

    fn draw(&mut self, look: &Look, width: f32, height: f32) {
        self.draw_head(look, width);
        let Some(folder) = self.folder.clone() else {
            let middle = rect(EDGE, height / 2.0 - 50.0, EDGE.mul_add(-2.0, width), 30.0);
            look.text("Choose cnf.exe in the folder cnf was unpacked to.", Font::Body, Side::Middle, middle, DIM);
            self.button(look, "Choose", width / 2.0 - 60.0, height / 2.0 - 4.0, 120.0, Action::Change);
            self.draw_note(look, width, height);
            return;
        };
        self.draw_loader(look, width);
        let mut top = HEAD + NEED;
        if !self.has_vise {
            let text = match self.getting {
                None if folder.has_vise() => "A file of it is missing. Some mods need it.".to_owned(),
                None => "Only needed by mods made for it".to_owned(),
                Some(100) => "Installing".to_owned(),
                Some(percent) => format!("Downloading, {percent} %"),
            };
            let (rgb, button) = match self.getting {
                Some(_) => (ACCENT, None),
                None if folder.has_vise() => (BAD, Some(("Repair", Action::InstallVise))),
                None => (HAIR, Some(("Install", Action::InstallVise))),
            };
            self.draw_need(look, width, top, (rgb, "VISE", &text), button);
            look.fill(rect(EDGE, top, EDGE.mul_add(-2.0, width), 1.0), 0.0, HAIR, 0.7);
            top += NEED;
        }
        if let Some(why) = self.why.clone() {
            self.draw_need(look, width, top, (BAD, "cnf stopped", &why), Some(("Report", Action::Report)));
            look.fill(rect(EDGE, top, EDGE.mul_add(-2.0, width), 1.0), 0.0, HAIR, 0.7);
            top += NEED;
        }
        self.draw_list(look, rect(0.0, top, width, height - top - FOOT));
        self.draw_foot(look, &folder, width, height);
        self.draw_note(look, width, height);
    }

    fn draw_note(&self, look: &Look, width: f32, height: f32) {
        if let Some(note) = &self.note {
            let plate = rect(EDGE - 14.0, height - FOOT - 6.0 - ROW, (EDGE - 14.0).mul_add(-2.0, width), ROW);
            look.fill(plate, 0.0, RAISED, 1.0);
            look.fill(Rect { right: plate.left + 4.0, ..plate }, 0.0, note.rgb, 1.0);
            look.text(&note.text, Font::Body, Side::Left, Rect { left: EDGE, right: plate.right - 14.0, ..plate }, WHITE);
        }
    }

    fn draw_head(&mut self, look: &Look, width: f32) {
        look.fill(rect(0.0, 0.0, width, HEAD), 0.0, BAND, 1.0);
        look.text("MODS", Font::Small, Side::Left, rect(EDGE, 18.0, 200.0, 20.0), DIM);
        self.draw_version(look, width);
        let line = |left: f32, width: f32| rect(left, 38.0, width, 40.0);
        let Some(folder) = &self.folder else {
            look.text("cnf was not found", Font::Title, Side::Left, line(EDGE, width - 2.0 * EDGE), WHITE);
            return;
        };
        // The folder cnf was unpacked to says more than the `bin` in it.
        let named = folder.path().parent().filter(|_| folder.path().ends_with("bin")).unwrap_or(folder.path());
        let name = named.file_name().map_or_else(|| "cnf".into(), |name| name.to_string_lossy().into_owned());
        let count = format!("{} / {}", self.mods.iter().filter(|one| one.on).count(), self.mods.len());
        let space = width - 2.0 * EDGE - look.width(&count, Font::Title) - 100.0;
        let used = look.width(&name, Font::Title).min(space);
        look.text(&name, Font::Title, Side::Left, line(EDGE, used + 2.0), WHITE);
        look.text(&count, Font::Title, Side::Right, line(width / 2.0, width / 2.0 - EDGE), WHITE);
        let change = rect(EDGE + used + 14.0, 44.0, look.width("Change", Font::Small) + 4.0, 32.0);
        look.text("Change", Font::Small, Side::Left, change, if self.hover == Some(Action::Change) { WHITE } else { ACCENT });
        self.spots.push((change, Action::Change));
    }

    /// This program's version, and the way to a newer one.
    fn draw_version(&mut self, look: &Look, width: f32) {
        let (text, can_press) = match &self.update {
            Update::Checking if self.asked => ("Checking".to_owned(), false),
            Update::Unknown | Update::Checking => ("Check for updates".to_owned(), true),
            Update::Downloading(version) => (format!("Downloading {version}"), false),
            Update::Ready(_) => ("Restart to update".to_owned(), self.getting.is_none()),
        };
        let used = look.width(&text, Font::Small) + 2.0;
        let place = rect(width - EDGE - used, 12.0, used, 32.0);
        let rgb = if !can_press {
            DIM
        } else if self.hover == Some(Action::Check) {
            WHITE
        } else {
            ACCENT
        };
        look.text(&text, Font::Small, Side::Right, place, rgb);
        look.text(update::OWN, Font::Small, Side::Right, rect(place.left - 114.0, 12.0, 100.0, 32.0), DIM);
        if can_press {
            self.spots.push((place, Action::Check));
        }
    }

    fn draw_loader(&mut self, look: &Look, width: f32) {
        let (rgb, name, text, button) = match &self.loader {
            Some(Loader::Ready(version)) => (GOOD, format!("Loader {version}"), "Installed", None),
            Some(Loader::Old(version)) => (WARM, format!("Loader {version}"), "There is a newer one", Some("Update")),
            Some(Loader::Other) => (WARM, "Loader".into(), "Another avrt.dll is in its place", Some("Replace")),
            _ => (BAD, "Loader".into(), "Not installed. Mods need it.", Some("Install")),
        };
        self.draw_need(look, width, HEAD, (rgb, &name, text), button.map(|button| (button, Action::Install)));
    }

    /// A line with the dot's colour, the name and what there is to say, and a button.
    fn draw_need(&mut self, look: &Look, width: f32, top: f32, (rgb, name, text): (u32, &str, &str), button: Option<(&str, Action)>) {
        look.fill(rect(0.0, top, width, NEED), 0.0, PLATE, 1.0);
        let middle = top + NEED / 2.0;
        look.dot(EDGE + 6.0, middle, 5.0, rgb);
        look.text(name, Font::Body, Side::Left, rect(EDGE + 26.0, top, 240.0, NEED), WHITE);
        let right = if button.is_some() { width - EDGE - 110.0 } else { width - EDGE };
        look.text(text, Font::Body, Side::Right, rect(EDGE + 150.0, top, right - EDGE - 150.0, NEED), DIM);
        if let Some((button, action)) = button {
            self.button(look, button, width - EDGE - 94.0, middle - 16.0, 94.0, action);
        }
    }

    fn draw_list(&mut self, look: &Look, area: Rect) {
        // The row that adds mods comes after the last one and is always in sight.
        let area = Rect { top: area.top + 6.0, bottom: area.bottom - 6.0 - ROW, ..area };
        let (height, all) = (area.bottom - area.top, self.mods.len() as f32 * ROW);
        if self.scroll.is_nan() {
            self.scroll = self.chosen as f32 * ROW - (height - ROW) / 2.0;
        }
        self.scroll = self.scroll.clamp(0.0, (all - height).max(0.0));
        let row = |top: f32| rect(EDGE - 14.0, top, (EDGE - 14.0).mul_add(-2.0, area.right), ROW);
        look.clip(area);
        for index in 0..self.mods.len() {
            let row = row((index as f32).mul_add(ROW, area.top - self.scroll));
            if row.bottom > area.top && row.top < area.bottom {
                let seen = Rect { top: row.top.max(area.top), bottom: row.bottom.min(area.bottom), ..row };
                self.draw_row(look, index, row, seen);
            }
        }
        look.unclip();
        let last = row(area.top + all.min(height));
        self.draw_row(look, self.mods.len(), last, last);
        if all > height {
            let part = height / all;
            look.fill(rect(area.right - 9.0, self.scroll.mul_add(part, area.top), 3.0, height * part), 1.5, HAIR, 1.0);
        }
    }

    fn draw_row(&mut self, look: &Look, index: usize, row: Rect, seen: Rect) {
        let (adds, left, right) = (index == self.mods.len(), EDGE + 26.0, row.right - 14.0);
        let hover = self.hover == Some(Action::Select(index)) || self.hover == Some(Action::Switch(index)) || adds && self.hover == Some(Action::Add);
        if self.chosen == index {
            look.fade(row, 0x3A_3C_46, 0x25_27_30);
            look.fill(Rect { right: row.left + 4.0, ..row }, 0.0, WHITE, 1.0);
        } else if hover {
            look.fill(row, 0.0, 0x22_25_2D, 1.0);
        }
        if index > 0 && self.chosen != index && self.chosen + 1 != index {
            look.fill(rect(EDGE, row.top, right - EDGE, 1.0), 0.0, HAIR, 0.7);
        }
        let line = |left: f32, right: f32| Rect { left, right, ..row };
        let Some(one) = self.mods.get(index) else {
            look.text("+", Font::Body, Side::Middle, line(EDGE - 2.0, EDGE + 14.0), ACCENT);
            look.text("Add mods", Font::Body, Side::Left, line(left, right), WHITE);
            look.text("Drop .zip, .dll, .asi or .luau files here", Font::Body, Side::Right, line(left + 90.0, right), DIM);
            self.spots.push((seen, Action::Add));
            return;
        };
        let (rgb, text, words) = told(one);
        let (name, belongs) = (shown(one), if matches!(one.place, Place::Packages | Place::Plugins | Place::Scripts) { 22.0 } else { 0.0 });
        look.dot(EDGE + 6.0 + belongs, (row.top + row.bottom) / 2.0, 5.0, rgb);
        let (left, used) = (left + belongs, look.width(&name, Font::Body).min(280.0));
        look.text(&name, Font::Body, Side::Left, line(left, left + used + 2.0), if one.on { WHITE } else { DIM });
        let mut end = left + used;
        if let Some(version) = &one.version {
            look.text(version, Font::Small, Side::Left, Rect { top: row.top + 2.0, ..line(end + 10.0, end + 110.0) }, DIM);
            end += 12.0 + look.width(version, Font::Small);
        }
        let at = self.switches.get(&one.name).copied().unwrap_or(0.0);
        let switch = rect(right - 38.0, f32::midpoint(row.top, row.bottom) - 10.0, 38.0, 20.0);
        look.text(&text, Font::Body, Side::Right, line(end + 16.0, switch.left - 18.0), words);
        look.fill(switch, 10.0, between(HAIR, ACCENT, at), 1.0);
        look.dot(at.mul_add(18.0, switch.left + 10.0), switch.top + 10.0, 7.0, between(DIM, WHITE, at));
        self.spots.push((seen, Action::Select(index)));
        self.spots.push((Rect { left: switch.left - 12.0, right: row.right, ..seen }, Action::Switch(index)));
    }

    fn draw_foot(&mut self, look: &Look, folder: &Folder, width: f32, height: f32) {
        let top = height - FOOT;
        look.fill(rect(0.0, top, width, 1.0), 0.0, HAIR, 0.7);
        let one = self.mods.get(self.chosen);
        let mut keys = vec![match one {
            Some(one) => ("Space", if one.on { "Turn off" } else { "Turn on" }, Action::Switch(self.chosen)),
            None => ("Space", "Add", Action::Add),
        }];
        if one.is_some_and(|one| folder.beside(one, "ini").is_some()) {
            keys.push(("S", "Settings", Action::Settings));
        }
        keys.extend([("L", "Log", Action::Log), ("R", "Report", Action::Report), ("F", "Folder", Action::Files)]);
        if one.is_some() {
            keys.push(("Del", "Remove", Action::Remove));
        }
        let (mut x, middle) = (EDGE, top + FOOT / 2.0);
        for (key, word, action) in keys {
            let cap = rect(x, middle - 11.0, (look.width(key, Font::Key) + 14.0).max(24.0), 22.0);
            let word_width = look.width(word, Font::Small);
            let spot = rect(x, middle - 16.0, cap.right - x + 8.0 + word_width, 32.0);
            let hover = self.hover == Some(action) && !matches!(action, Action::Switch(_)) && action != Action::Add;
            look.fill(cap, 4.0, if hover { ACCENT } else { WHITE }, 1.0);
            look.text(key, Font::Key, Side::Middle, cap, BAND);
            look.text(word, Font::Small, Side::Left, rect(cap.right + 8.0, middle - 16.0, word_width + 2.0, 32.0), WHITE);
            self.spots.push((spot, action));
            x = spot.right + 20.0;
        }
        self.button(look, "Start cnf", width - EDGE - 120.0, middle - 18.0, 120.0, Action::Start);
    }

    fn button(&mut self, look: &Look, text: &str, x: f32, y: f32, width: f32, action: Action) {
        let area = rect(x, y, width, if action == Action::Start || action == Action::Change { 36.0 } else { 32.0 });
        let hover = self.hover == Some(action);
        look.fill(area, 0.0, if hover { ACCENT } else { WHITE }, 1.0);
        look.text(text, Font::Body, Side::Middle, area, if hover { WHITE } else { BAND });
        self.spots.push((area, action));
    }
}

/// Where the folder chosen last is kept.
fn memory() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("cnf-loader").join("folder.txt"))
}

fn remembered() -> Option<PathBuf> {
    Some(std::fs::read_to_string(memory()?).ok()?.trim().into())
}

fn remember(folder: &Path) {
    if let Some(file) = memory() {
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(file, folder.to_string_lossy().as_bytes());
    }
}
