//! The window.

use std::cell::{Cell, RefCell};
use std::ffi::{OsStr, c_void};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{COLOR_BTNFACE, CreateFontIndirectW, DeleteObject, HFONT, InvalidateRect};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::{SS_CENTERIMAGE, SS_ENDELLIPSIS, SS_PATHELLIPSIS};
use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OPENFILENAMEW};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, SystemParametersInfoForDpi};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus, VK_DELETE, VK_F5};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::mods::{Folder, Loader, Mod};

const TITLE: &str = "cnf mods";

const PLACE: usize = 0;
const CHANGE: usize = 1;
const LOADER: usize = 2;
const INSTALL: usize = 3;
const LIST: usize = 4;
const ADD: usize = 5;
const REMOVE: usize = 6;
const SETTINGS: usize = 7;
const LOG: usize = 8;
const OPEN: usize = 9;
const START: usize = 10;
const HINT: usize = 11;
/// Class, text and style of each control, in the order of the numbers above, which are also their ids less 100.
const CONTROLS: [(&str, &str, u32); 12] = [
    ("STATIC", "", SS_PATHELLIPSIS | SS_CENTERIMAGE),
    ("BUTTON", "Change...", WS_TABSTOP),
    ("STATIC", "", SS_ENDELLIPSIS | SS_CENTERIMAGE),
    ("BUTTON", "Install", WS_TABSTOP),
    ("SysListView32", "", WS_TABSTOP | WS_BORDER | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_NOSORTHEADER),
    ("BUTTON", "Add...", WS_TABSTOP),
    ("BUTTON", "Remove", WS_TABSTOP),
    ("BUTTON", "Settings", WS_TABSTOP),
    ("BUTTON", "Log", WS_TABSTOP),
    ("BUTTON", "Open folder", WS_TABSTOP),
    ("BUTTON", "Start cnf", WS_TABSTOP),
    ("STATIC", "Drop mods or .zip files here. Changes apply the next time cnf starts.", SS_ENDELLIPSIS | SS_CENTERIMAGE),
];
const FIRST_ID: usize = 100;

/// The bits of a list item's state that say whether its box is ticked.
const BOX: u32 = LVIS_STATEIMAGEMASK;
const TICKED: u32 = 0x2000;
const EMPTY: u32 = 0x1000;

#[derive(Default)]
struct App {
    controls: RefCell<Vec<HWND>>,
    font: Cell<HFONT>,
    folder: RefCell<Option<Folder>>,
    mods: RefCell<Vec<Mod>>,
    /// The list is being filled: what it reports is not the user's doing.
    filling: Cell<bool>,
}

thread_local! {
    static APP: App = App::default();
}

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

pub fn run(start: Option<PathBuf>) {
    let beside = std::env::current_exe().ok();
    let folder = [start, beside, remembered()].into_iter().flatten().find_map(|path| Folder::of(&path));
    APP.with(|app| *app.folder.borrow_mut() = folder);
    let class = wide("cnf-mods");
    // SAFETY: plain use of the window functions; every text ends with a zero and lives as long as the call.
    unsafe {
        let instance = GetModuleHandleW(null());
        InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES | ICC_STANDARD_CLASSES });
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(on_message),
            hInstance: instance,
            hIcon: LoadIconW(null_mut(), IDI_APPLICATION),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as usize as *mut c_void,
            lpszClassName: class.as_ptr(),
            ..Default::default()
        });
        let size = |units: i32| units * GetDpiForSystem() as i32 / 96;
        let (title, style) = (wide(TITLE), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN);
        let window = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class.as_ptr(),
            title.as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            size(680),
            size(460),
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            return;
        }
        ShowWindow(window, SW_SHOWDEFAULT);
        let mut message = MSG::default();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(window, &message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

unsafe extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: the window's own messages, with the arguments Windows gives them.
    unsafe {
        match message {
            WM_CREATE => create(window),
            WM_SIZE => arrange(window),
            WM_DPICHANGED => {
                let place = &*(l as *const RECT);
                SetWindowPos(window, null_mut(), place.left, place.top, place.right - place.left, place.bottom - place.top, SWP_NOZORDER | SWP_NOACTIVATE);
                set_font(window);
                arrange(window);
            }
            WM_GETMINMAXINFO => {
                let limits = &mut *(l as *mut MINMAXINFO);
                limits.ptMinTrackSize.x = scaled(window, 600);
                limits.ptMinTrackSize.y = scaled(window, 300);
            }
            // The game may have run meanwhile, or files may have changed.
            WM_ACTIVATE if w & 0xFFFF != 0 => {
                show(window);
                return DefWindowProcW(window, message, w, l);
            }
            WM_COMMAND if (w >> 16) as u32 == BN_CLICKED => command(window, (w & 0xFFFF).wrapping_sub(FIRST_ID)),
            WM_NOTIFY => on_list(window, l),
            WM_DROPFILES => {
                let drop = w as HDROP;
                let mut paths = Vec::new();
                for i in 0..DragQueryFileW(drop, u32::MAX, null_mut(), 0) {
                    let mut text = vec![0; DragQueryFileW(drop, i, null_mut(), 0) as usize + 1];
                    let length = DragQueryFileW(drop, i, text.as_mut_ptr(), text.len() as u32);
                    paths.push(PathBuf::from(std::ffi::OsString::from_wide(&text[..length as usize])));
                }
                DragFinish(drop);
                add(window, &paths);
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(window, message, w, l),
        }
    }
    0
}

fn control(index: usize) -> HWND {
    APP.with(|app| app.controls.borrow().get(index).copied().unwrap_or(null_mut()))
}

fn folder() -> Option<Folder> {
    APP.with(|app| app.folder.borrow().clone())
}

fn set_text(index: usize, text: &str) {
    // SAFETY: a text that ends with a zero.
    unsafe { SetWindowTextW(control(index), wide(text).as_ptr()) };
}

fn enable(index: usize, on: bool) {
    // SAFETY: a control of this window.
    unsafe { EnableWindow(control(index), i32::from(on)) };
}

fn scaled(window: HWND, units: i32) -> i32 {
    // SAFETY: plain call.
    units * unsafe { GetDpiForWindow(window) }.max(96) as i32 / 96
}

unsafe fn create(window: HWND) {
    // SAFETY: the window is there; texts end with a zero.
    unsafe {
        let instance = GetModuleHandleW(null());
        let controls = CONTROLS.iter().enumerate().map(|(i, (class, text, style))| {
            let (class, text) = (wide(class), wide(text));
            let id = (FIRST_ID + i) as *mut c_void;
            CreateWindowExW(0, class.as_ptr(), text.as_ptr(), WS_CHILD | WS_VISIBLE | style, 0, 0, 0, 0, window, id, instance, null())
        });
        let controls = controls.collect();
        APP.with(|app| *app.controls.borrow_mut() = controls);
        let list = control(LIST);
        let style = LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
        SendMessageW(list, LVM_SETEXTENDEDLISTVIEWSTYLE, style as usize, style as isize);
        SetWindowTheme(list, wide("Explorer").as_ptr(), null());
        for (i, name) in ["Mod", "Status"].into_iter().enumerate() {
            let mut text = wide(name);
            let column = LVCOLUMNW { mask: LVCF_TEXT | LVCF_WIDTH, cx: 100, pszText: text.as_mut_ptr(), ..Default::default() };
            SendMessageW(list, LVM_INSERTCOLUMNW, i, &raw const column as isize);
        }
        set_font(window);
        DragAcceptFiles(window, 1);
        show(window);
        SetFocus(list);
    }
}

unsafe fn set_font(window: HWND) {
    // SAFETY: a record of the size given; the font in use before is deleted after all controls have the new one.
    unsafe {
        let mut metrics = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
        SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS, metrics.cbSize, (&raw mut metrics).cast(), 0, GetDpiForWindow(window));
        let font = CreateFontIndirectW(&metrics.lfMessageFont);
        for i in 0..CONTROLS.len() {
            SendMessageW(control(i), WM_SETFONT, font as usize, 1);
        }
        let old = APP.with(|app| app.font.replace(font));
        if !old.is_null() {
            DeleteObject(old);
        }
    }
}

/// Puts the controls into their places for the window's size.
unsafe fn arrange(window: HWND) {
    let s = |units: i32| scaled(window, units);
    let mut area = RECT::default();
    // SAFETY: the window and its controls.
    unsafe {
        GetClientRect(window, &mut area);
        let (width, height, edge, gap, row) = (area.right, area.bottom, s(12), s(8), s(28));
        let button = s(96);
        let right = width - edge - button;
        let put = |index: usize, x: i32, y: i32, w: i32, h: i32| MoveWindow(control(index), x, y, w, h, 1);
        put(PLACE, edge, edge, right - edge - gap, row);
        put(CHANGE, right, edge, button, row);
        let second = edge + row + gap;
        put(LOADER, edge, second, right - edge - gap, row);
        put(INSTALL, right, second, button, row);
        let (hint, buttons) = (height - gap - s(20), height - gap - s(20) - gap - row);
        let top = second + row + gap;
        put(LIST, edge, top, width - 2 * edge, buttons - gap - top);
        for (i, index) in [ADD, REMOVE, SETTINGS, LOG, OPEN].into_iter().enumerate() {
            put(index, edge + i as i32 * (s(88) + s(6)), buttons, s(88), row);
        }
        put(START, right, buttons, button, row);
        put(HINT, edge, hint, width - 2 * edge, s(20));
        let inside = width - 2 * edge - s(24);
        SendMessageW(control(LIST), LVM_SETCOLUMNWIDTH, 0, (inside * 45 / 100) as isize);
        SendMessageW(control(LIST), LVM_SETCOLUMNWIDTH, 1, (inside - inside * 45 / 100) as isize);
        InvalidateRect(window, null(), 1);
    }
}

/// Reads the folder again and shows what is there.
fn show(_window: HWND) {
    let folder = folder();
    let chosen = selected().map(|one| one.name);
    match &folder {
        Some(folder) => set_text(PLACE, &format!("cnf: {}", folder.path().display())),
        None => set_text(PLACE, "cnf was not found. Choose its cnf.exe."),
    }
    let (text, button) = match folder.as_ref().map(Folder::loader) {
        None => (String::new(), None),
        Some(Loader::Ready(version)) => (format!("Loader {version} is installed."), None),
        Some(Loader::Old(version)) => (format!("Loader {version} is installed. A newer one is available."), Some("Update")),
        Some(Loader::Missing) => ("The loader is not installed. Mods do nothing without it.".to_owned(), Some("Install")),
        Some(Loader::Other) => ("Another avrt.dll takes the place of the loader.".to_owned(), Some("Replace")),
    };
    set_text(LOADER, &text);
    set_text(INSTALL, button.unwrap_or("Install"));
    enable(INSTALL, button.is_some());
    for index in [ADD, OPEN, START] {
        enable(index, folder.is_some());
    }
    let mods = folder.as_ref().map(Folder::mods).unwrap_or_default();
    APP.with(|app| {
        app.filling.set(true);
        let list = control(LIST);
        // SAFETY: the list, with items whose texts live as long as the calls.
        unsafe {
            SendMessageW(list, LVM_DELETEALLITEMS, 0, 0);
            for (i, one) in mods.iter().enumerate() {
                let (mut name, mut state) = (wide(&one.name), wide(&one.state));
                let item = LVITEMW { mask: LVIF_TEXT, iItem: i as i32, pszText: name.as_mut_ptr(), ..Default::default() };
                SendMessageW(list, LVM_INSERTITEMW, 0, &raw const item as isize);
                let second = LVITEMW { iSubItem: 1, pszText: state.as_mut_ptr(), ..Default::default() };
                SendMessageW(list, LVM_SETITEMTEXTW, i, &raw const second as isize);
                let chosen = if chosen.as_ref() == Some(&one.name) { LVIS_SELECTED | LVIS_FOCUSED } else { 0 };
                let marks = LVITEMW { stateMask: BOX | chosen, state: if one.on { TICKED } else { EMPTY } | chosen, ..Default::default() };
                SendMessageW(list, LVM_SETITEMSTATE, i, &raw const marks as isize);
            }
        }
        *app.mods.borrow_mut() = mods;
        app.filling.set(false);
    });
    show_selected();
}

/// The buttons that are about one mod.
fn show_selected() {
    let (folder, one) = (folder(), selected());
    let has = |extension: &str| folder.as_ref().zip(one.as_ref()).is_some_and(|(folder, one)| folder.beside(&one.name, extension).is_some());
    enable(REMOVE, one.is_some());
    enable(SETTINGS, has("ini"));
    enable(LOG, one.is_none() && folder.as_ref().is_some_and(|folder| folder.path().join("mods.log").is_file()) || has("log"));
}

struct Selected {
    name: String,
    file: PathBuf,
}

fn selected() -> Option<Selected> {
    // SAFETY: plain message.
    let index = unsafe { SendMessageW(control(LIST), LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize) };
    let folder = folder()?;
    APP.with(|app| app.mods.borrow().get(usize::try_from(index).ok()?).map(|one| Selected { name: one.name.clone(), file: folder.file_of(one) }))
}

unsafe fn on_list(window: HWND, l: LPARAM) {
    // SAFETY: what Windows sends with this message; the record is as long as its code says.
    let (code, change) = unsafe {
        let header = &*(l as *const NMHDR);
        if header.idFrom != FIRST_ID + LIST {
            return;
        }
        if header.code == LVN_KEYDOWN {
            let key = (*(l as *const NMLVKEYDOWN)).wVKey;
            match key {
                VK_DELETE => command(window, REMOVE),
                VK_F5 => show(window),
                _ => {}
            }
            return;
        }
        if header.code != LVN_ITEMCHANGED {
            return;
        }
        (header.code, &*(l as *const NMLISTVIEW))
    };
    if code != LVN_ITEMCHANGED || APP.with(|app| app.filling.get()) {
        return;
    }
    let (old, new) = (change.uOldState & BOX, change.uNewState & BOX);
    if old != new && old != 0 && new != 0 {
        let name = APP.with(|app| app.mods.borrow().get(change.iItem as usize).map(|one| one.name.clone()));
        if let (Some(folder), Some(name)) = (folder(), name) {
            if let Err(error) = folder.switch(&name, new == TICKED) {
                tell(window, &error);
            }
            show(window);
        }
    } else {
        show_selected();
    }
}

fn command(window: HWND, index: usize) {
    let one = selected();
    if index == CHANGE {
        if let Some(path) = choose(window, "Choose cnf.exe", "cnf.exe\0cnf.exe\0") {
            let found = Folder::of(&path);
            if let Some(folder) = &found {
                remember(folder.path());
                APP.with(|app| *app.folder.borrow_mut() = found.clone());
            }
            show(window);
        }
        return;
    }
    let Some(folder) = folder() else {
        return;
    };
    match index {
        INSTALL => {
            let question = "The avrt.dll next to cnf.exe is not the loader. Replace it?\n\nThe old file is kept as avrt.dll.old.";
            if folder.loader() != Loader::Other || ask(window, question) {
                report(window, folder.install_loader());
            }
        }
        ADD => {
            if let Some(path) = choose(window, "Add a mod", "Mods (*.dll, *.asi, *.zip)\0*.dll;*.asi;*.zip;*.7z;*.rar\0All files\0*.*\0") {
                add(window, &[path]);
            }
        }
        REMOVE => {
            if let Some(one) = one
                && ask(window, &format!("Move {} to the recycle bin?", one.name))
            {
                recycle(window, &one.file);
            }
        }
        SETTINGS | LOG => {
            let extension = if index == SETTINGS { "ini" } else { "log" };
            let file = match one {
                Some(one) => folder.beside(&one.name, extension),
                None => Some(folder.path().join("mods.log")),
            };
            if let Some(file) = file {
                open(window, &file, folder.path());
            }
            return;
        }
        OPEN => {
            let _ = std::fs::create_dir_all(folder.mods_folder());
            open(window, &folder.mods_folder(), folder.path());
            return;
        }
        START => {
            let script = folder.path().parent().map(|above| above.join("launch.cmd")).filter(|path| path.is_file());
            open(window, &script.unwrap_or_else(|| folder.path().join("cnf.exe")), folder.path());
            return;
        }
        _ => return,
    }
    show(window);
}

fn add(window: HWND, paths: &[PathBuf]) {
    if let Some(folder) = folder() {
        for path in paths {
            report(window, folder.add(path, &mut |name| ask(window, &format!("{name} is already there. Replace it?"))));
        }
        show(window);
    }
}

fn report(window: HWND, result: Result<(), String>) {
    if let Err(error) = result {
        tell(window, &error);
    }
}

fn tell(window: HWND, text: &str) {
    // SAFETY: texts that end with a zero.
    unsafe { MessageBoxW(window, wide(text).as_ptr(), wide(TITLE).as_ptr(), MB_OK | MB_ICONWARNING) };
}

fn ask(window: HWND, text: &str) -> bool {
    // SAFETY: texts that end with a zero.
    unsafe { MessageBoxW(window, wide(text).as_ptr(), wide(TITLE).as_ptr(), MB_YESNO | MB_ICONQUESTION) == IDYES }
}

/// Opens a file or folder as a double click does.
fn open(window: HWND, path: &Path, folder: &Path) {
    // SAFETY: texts that end with a zero.
    let result = unsafe { ShellExecuteW(window, null(), wide(path).as_ptr(), null(), wide(folder).as_ptr(), SW_SHOWNORMAL) };
    if result as usize <= 32 {
        tell(window, &format!("{} could not be opened.", path.display()));
    }
}

fn recycle(window: HWND, path: &Path) {
    let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let flags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI) as u16;
    let mut action = SHFILEOPSTRUCTW { hwnd: window, wFunc: FO_DELETE, pFrom: from.as_ptr(), fFlags: flags, ..Default::default() };
    // SAFETY: a list of one path that ends with two zeros.
    if unsafe { SHFileOperationW(&mut action) } != 0 || path.exists() {
        tell(window, "The file could not be removed. Close the game first.");
    }
}

/// `kinds` is a list of names and patterns, each of them followed by a zero.
fn choose(window: HWND, title: &str, kinds: &str) -> Option<PathBuf> {
    let (title, kinds, mut file) = (wide(title), wide(kinds), vec![0u16; 32_768]);
    let mut request = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: window,
        lpstrFilter: kinds.as_ptr(),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrTitle: title.as_ptr(),
        Flags: OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    // SAFETY: a record of the size given, with buffers that live as long as the call.
    let chosen = unsafe { GetOpenFileNameW(&mut request) } != 0;
    let length = file.iter().position(|&c| c == 0).unwrap_or(0);
    chosen.then(|| std::ffi::OsString::from_wide(&file[..length]).into())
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
