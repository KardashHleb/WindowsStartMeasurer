use std::fs;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Graphics::Gdi::{
        CreateFontW, GetStockObject, GetSysColorBrush, InvalidateRect, UpdateWindow, CLEARTYPE_QUALITY, COLOR_WINDOW, DEFAULT_CHARSET, DEFAULT_GUI_FONT,
        FF_MODERN, FIXED_PITCH, FW_NORMAL,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{InitCommonControlsEx, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX},
        Shell::ShellExecuteW,
        WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetDlgItem, GetMessageW, LoadCursorW, MessageBoxW, PostQuitMessage,
            RegisterClassW, SendMessageW, SetWindowTextW, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, ES_AUTOVSCROLL,
            ES_MULTILINE, ES_READONLY, HMENU, IDC_ARROW, MB_ICONERROR, MB_OK, MSG, SW_SHOW, SW_SHOWNORMAL, WM_COMMAND, WM_CREATE, WM_DESTROY, WM_SETFONT,
            WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
        },
    },
};

use crate::measure::{self, wide};

const ID_STATUS: i32 = 100;
const ID_ENABLE: i32 = 101;
const ID_DISABLE: i32 = 102;
const ID_OPEN_LAST: i32 = 103;
const ID_OPEN_LOG: i32 = 104;
const ID_OPEN_DIR: i32 = 105;
const ID_REPORT: i32 = 106;
const ID_REFRESH: i32 = 107;
const ID_HINT: i32 = 108;
const ID_OPEN_EVENTS: i32 = 109;

static mut FONT: isize = 0;
static mut LOG_FONT: isize = 0;

pub fn run() {
    unsafe {
        let icc = INITCOMMONCONTROLSEX { dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_STANDARD_CLASSES };
        InitCommonControlsEx(&icc);
        let instance = GetModuleHandleW(std::ptr::null());
        let class = wide("WindowsStartMeasurerGui");
        let wnd = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: GetSysColorBrush(COLOR_WINDOW),
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&wnd);
        let title = wide("Windows Start Measurer");
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            760,
            680,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            let text = wide("Не удалось открыть окно Windows Start Measurer.");
            let caption = wide("Windows Start Measurer");
            MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), MB_OK | MB_ICONERROR);
            return;
        }
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        measure::repair_autostart();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            create_controls(hwnd);
            refresh(hwnd);
            0
        }
        WM_COMMAND => {
            match (wparam & 0xFFFF) as i32 {
                ID_ENABLE => {
                    set_text(hwnd, ID_STATUS, "Автозапуск: включаю…");
                    let ok = measure::install(false);
                    refresh(hwnd);
                    if !ok {
                        show_error(hwnd, &measure::autostart_error());
                    }
                }
                ID_DISABLE => {
                    set_text(hwnd, ID_STATUS, "Автозапуск: выключаю…");
                    let ok = measure::uninstall(false);
                    refresh(hwnd);
                    if !ok {
                        show_error(hwnd, &measure::autostart_error());
                    }
                }
                ID_OPEN_LAST => open_path(hwnd, &measure::last_log_path(), true),
                ID_OPEN_LOG => open_path(hwnd, &measure::full_log_path(), true),
                ID_OPEN_DIR => open_path(hwnd, &measure::log_dir(), false),
                ID_OPEN_EVENTS => open_path(hwnd, &crate::events::boot_events_path(), true),
                ID_REFRESH => refresh(hwnd),
                _ => {}
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn create_controls(hwnd: HWND) {
    let ui_font = wide("Segoe UI");
    let log_font = wide("Consolas");
    FONT = CreateFontW(18, 0, 0, 0, FW_NORMAL as i32, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, ui_font.as_ptr()) as isize;
    LOG_FONT = CreateFontW(16, 0, 0, 0, FW_NORMAL as i32, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, (FIXED_PITCH | FF_MODERN) as u32, log_font.as_ptr()) as isize;
    if FONT == 0 {
        FONT = GetStockObject(DEFAULT_GUI_FONT) as isize;
    }
    if LOG_FONT == 0 {
        LOG_FONT = FONT;
    }
    child(hwnd, "STATIC", "Автозапуск: …", 16, 16, 710, 24, ID_STATUS, 0);
    child(hwnd, "BUTTON", "Включить", 16, 52, 120, 32, ID_ENABLE, WS_TABSTOP);
    child(hwnd, "BUTTON", "Выключить", 144, 52, 120, 32, ID_DISABLE, WS_TABSTOP);
    child(hwnd, "BUTTON", "Обновить", 272, 52, 120, 32, ID_REFRESH, WS_TABSTOP);
    child(hwnd, "BUTTON", "Открыть last.txt", 16, 96, 160, 32, ID_OPEN_LAST, WS_TABSTOP);
    child(hwnd, "BUTTON", "Открыть log.txt", 184, 96, 160, 32, ID_OPEN_LOG, WS_TABSTOP);
    child(hwnd, "BUTTON", "Папка логов", 352, 96, 140, 32, ID_OPEN_DIR, WS_TABSTOP);
    child(hwnd, "BUTTON", "События загрузки", 500, 96, 160, 32, ID_OPEN_EVENTS, WS_TABSTOP);
    child(hwnd, "STATIC", "После включения перезагрузитесь и войдите как обычно. Лог появится здесь сам.", 16, 140, 710, 24, ID_HINT, 0);
    child_font(hwnd, "EDIT", "", 16, 172, 712, 450, ID_REPORT, WS_BORDER | WS_VSCROLL | WS_TABSTOP | ES_MULTILINE as u32 | ES_READONLY as u32 | ES_AUTOVSCROLL as u32, LOG_FONT);
}

unsafe fn child(parent: HWND, class: &str, text: &str, x: i32, y: i32, w: i32, h: i32, id: i32, extra: u32) {
    child_font(parent, class, text, x, y, w, h, id, extra, FONT);
}

unsafe fn child_font(parent: HWND, class: &str, text: &str, x: i32, y: i32, w: i32, h: i32, id: i32, extra: u32, font: isize) {
    let class = wide(class);
    let text = wide(text);
    let hwnd = CreateWindowExW(
        0,
        class.as_ptr(),
        text.as_ptr(),
        WS_CHILD | WS_VISIBLE | extra,
        x,
        y,
        w,
        h,
        parent,
        id as usize as HMENU,
        GetModuleHandleW(std::ptr::null()),
        std::ptr::null(),
    );
    if !hwnd.is_null() {
        SendMessageW(hwnd, WM_SETFONT, font as usize, 1);
    }
}

unsafe fn refresh(hwnd: HWND) {
    let status = if measure::task_installed() { "Автозапуск: включён" } else { "Автозапуск: выключен" };
    set_text(hwnd, ID_STATUS, status);
    let report = fs::read_to_string(measure::last_log_path()).unwrap_or_else(|_| "Лога ещё нет. Включите автозапуск и перезайдите в Windows.".into());
    set_text(hwnd, ID_REPORT, &report.replace('\n', "\r\n"));
    InvalidateRect(hwnd, std::ptr::null(), 1);
    UpdateWindow(hwnd);
}

unsafe fn set_text(parent: HWND, id: i32, text: &str) {
    let hwnd = GetDlgItem(parent, id);
    if !hwnd.is_null() {
        let text = wide(text);
        SetWindowTextW(hwnd, text.as_ptr());
        InvalidateRect(hwnd, std::ptr::null(), 1);
        UpdateWindow(hwnd);
    }
}

unsafe fn show_error(owner: HWND, text: &str) {
    let text = wide(if text.is_empty() { "Не удалось изменить автозапуск." } else { text });
    let caption = wide("Windows Start Measurer");
    MessageBoxW(owner, text.as_ptr(), caption.as_ptr(), MB_OK | MB_ICONERROR);
}

unsafe fn open_path(owner: HWND, path: &std::path::Path, create_dir: bool) {
    if create_dir {
        let _ = fs::create_dir_all(measure::log_dir());
    }
    if !path.exists() {
        let text = wide("Файл ещё не создан. Сначала должен пройти хотя бы один замер.");
        let caption = wide("Windows Start Measurer");
        MessageBoxW(owner, text.as_ptr(), caption.as_ptr(), MB_OK | MB_ICONERROR);
        return;
    }
    let op = wide("open");
    let file = wide(&path.display().to_string());
    ShellExecuteW(owner, op.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
}
