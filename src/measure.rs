use std::{
    env, fs,
    io::Write,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::Mutex,
    thread,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE, SYSTEMTIME},
    Storage::FileSystem::FileTimeToLocalFileTime,
    System::{
        Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
        EventLog::{EvtClose, EvtNext, EvtQuery, EvtRender, EvtQueryChannelPath, EvtQueryReverseDirection, EvtRenderEventXml, EVT_HANDLE},
        RemoteDesktop::{WTSFreeMemory, WTSQuerySessionInformationW, WTSINFOEXW, WTSSessionInfoEx, WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION},
        SystemInformation::{GetTickCount, GetTickCount64},
        Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        Time::{FileTimeToSystemTime, SystemTimeToFileTime},
    },
    UI::{
        Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
        WindowsAndMessaging::{FindWindowW, IsWindowVisible, MessageBoxW, MB_ICONERROR, MB_ICONINFORMATION, MB_OK},
    },
};

const WATCH_FOR: Duration = Duration::from_secs(180);
const EXTRA_GRACE: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(200);
const TASK_NAME: &str = "WindowsStartMeasurer";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004_u32 as i32;
const SYSTEM_PROCESS_INFORMATION: u32 = 5;
static AUTOSTART_ERROR: Mutex<String> = Mutex::new(String::new());

const CORE_PROCS: &[&str] = &["logonui.exe", "winlogon.exe", "userinit.exe", "explorer.exe"];

const OPTIONAL_PROCS: &[(&str, &str)] = &[
    ("rs-shell.exe", "winrust"),
    ("topbar.exe", "winrust"),
    ("rust-explorer.exe", "winrust"),
    ("reshell.exe", "winrust"),
    ("rs-launcher.exe", "winrust"),
    ("qhsafetray.exe", "360"),
    ("qhsafemain.exe", "360"),
    ("qhactivedefense.exe", "360"),
    ("qhwatchdog.exe", "360"),
    ("360tray.exe", "360"),
    ("360sd.exe", "360"),
    ("360rp.exe", "360"),
    ("360rps.exe", "360"),
    ("zhudongfangyu.exe", "360"),
    ("360win10shield.exe", "360"),
];

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(class: u32, info: *mut u8, len: u32, ret: *mut u32) -> i32;
}

pub fn measure() {
    let tool_start = now();
    let last_input = last_input_stamp().or_else(|| session_times().last_input);
    let boot = boot_time();
    let session = session_times();
    let watch = watch_list();
    let mut seen: Vec<(String, Option<Stamp>)> = Vec::new();
    let mut progman = None;
    let mut tray = None;
    let mut rs_desktop = None;
    let mut topbar = None;
    let mut desktop_at = None;
    let already_up = desktop_visible();

    let started = std::time::Instant::now();
    loop {
        note_procs(&mut seen, &watch);
        if progman.is_none() && window_up("Progman", None) {
            progman = Some(now());
        }
        if tray.is_none() && window_up("Shell_TrayWnd", None) {
            tray = Some(now());
        }
        if rs_desktop.is_none() && window_up("Progman", Some("rs-desktop")) {
            rs_desktop = Some(now());
        }
        if topbar.is_none() && window_up("topbar", None) {
            topbar = Some(now());
        }
        if desktop_at.is_none() && (progman.is_some() || tray.is_some()) {
            desktop_at = Some(std::time::Instant::now());
        }
        let winrust = winrust_seen(&seen);
        let extras_ready = extras_ready(&seen, &watch, winrust, rs_desktop.is_some(), topbar.is_some(), desktop_at);
        let done = already_up || extras_ready || started.elapsed() >= WATCH_FOR;
        if done {
            break;
        }
        thread::sleep(POLL);
    }
    note_procs(&mut seen, &watch);

    let logon_ui = stamp(&seen, "logonui.exe").cloned().or_else(|| event_after_boot("Microsoft-Windows-Winlogon/Diagnostic", 103, &boot));
    let auth_start = event_after_boot("Microsoft-Windows-Winlogon/Operational", 1, &boot);
    let mut report = report(
        &boot,
        &session,
        last_input.as_ref(),
        logon_ui.as_ref(),
        auth_start.as_ref(),
        &tool_start,
        &seen,
        &watch,
        progman.as_ref(),
        tray.as_ref(),
        rs_desktop.as_ref(),
        topbar.as_ref(),
        started.elapsed(),
        already_up,
    );
    report.push_str("события загрузки: %LOCALAPPDATA%\\WindowsStartMeasurer\\boot-events.txt\n");
    report.push_str("свои процессы: %LOCALAPPDATA%\\WindowsStartMeasurer\\watch.txt\n");
    write_report(&report);
    crate::events::write_boot_events(&boot, auth_start.as_ref(), session.logon.as_ref());
}

fn report(
    boot: &Stamp,
    session: &SessionTimes,
    last_input: Option<&Stamp>,
    logon_ui: Option<&Stamp>,
    auth_start: Option<&Stamp>,
    tool: &Stamp,
    seen: &[(String, Option<Stamp>)],
    watch: &[String],
    progman: Option<&Stamp>,
    tray: Option<&Stamp>,
    rs_desktop: Option<&Stamp>,
    topbar: Option<&Stamp>,
    watched: Duration,
    already_up: bool,
) -> String {
    let mut out = format!("=== {} ===\n", tool.text);
    row(&mut out, "загрузка Windows", Some(boot));
    row(&mut out, "экран входа LogonUI", logon_ui);
    row(&mut out, "начало входа", auth_start);
    row(&mut out, "последний ввод", last_input);
    row(&mut out, "сессия Windows", session.logon.as_ref());
    row(&mut out, "старт тулзы", Some(tool));
    for exe in CORE_PROCS {
        if *exe == "logonui.exe" {
            continue;
        }
        write_proc_row(&mut out, seen, exe);
    }
    for exe in watch {
        if CORE_PROCS.iter().any(|core| core == exe) {
            continue;
        }
        if seen.iter().any(|(n, _)| n == exe) || custom_watch().iter().any(|n| n == exe) {
            write_proc_row(&mut out, seen, exe);
        }
    }
    row(&mut out, "окно Progman", progman);
    row(&mut out, "окно панели задач", tray);
    if rs_desktop.is_some() || winrust_seen(seen) {
        row(&mut out, "окно rs-desktop", rs_desktop);
    }
    if topbar.is_some() || winrust_seen(seen) {
        row(&mut out, "окно topbar", topbar);
    }
    out.push('\n');
    gap(&mut out, "загрузка -> LogonUI", Some(boot), logon_ui);
    gap(&mut out, "LogonUI -> вход", logon_ui, auth_start);
    gap(&mut out, "начало входа -> сессия", auth_start, session.logon.as_ref());
    gap(&mut out, "загрузка -> сессия", Some(boot), session.logon.as_ref());
    gap(&mut out, "последний ввод -> сессия", last_input, session.logon.as_ref());
    gap(&mut out, "сессия -> explorer", session.logon.as_ref(), stamp(seen, "explorer.exe"));
    gap(&mut out, "сессия -> Progman", session.logon.as_ref(), progman);
    gap(&mut out, "сессия -> панель задач", session.logon.as_ref(), tray);
    if winrust_seen(seen) {
        gap(&mut out, "сессия -> rs-shell", session.logon.as_ref(), stamp(seen, "rs-shell.exe"));
        gap(&mut out, "сессия -> rs-desktop", session.logon.as_ref(), rs_desktop);
        gap(&mut out, "сессия -> topbar", session.logon.as_ref(), topbar);
        gap(&mut out, "rs-shell -> rs-desktop", stamp(seen, "rs-shell.exe"), rs_desktop);
    }
    for exe in custom_watch() {
        gap(&mut out, &format!("сессия -> {exe}"), session.logon.as_ref(), stamp(seen, &exe));
    }
    let av: Vec<&str> = OPTIONAL_PROCS.iter().filter(|(exe, kind)| *kind == "360" && seen.iter().any(|(n, _)| n == exe)).map(|(exe, _)| *exe).collect();
    if !av.is_empty() {
        out.push_str(&format!("360: {}\n", av.join(", ")));
    }
    if winrust_seen(seen) {
        out.push_str("режим: найден WinRust, жду его окна\n");
    } else {
        out.push_str("режим: обычная Windows, жду рабочий стол и панель задач\n");
    }
    out.push_str("последний ввод — ближайшая метка пароля, если после него не трогали мышь и клавиатуру\n");
    if logon_ui.is_none() {
        out.push_str("LogonUI уже закрыт к старту тулзы; метка берётся из журнала, если он доступен\n");
    }
    if already_up {
        out.push_str("рабочий стол уже был открыт, это снимок текущего входа\n");
    }
    out.push_str(&format!("наблюдение: {:.1} с\n", watched.as_secs_f32()));
    out
}

fn write_proc_row(out: &mut String, seen: &[(String, Option<Stamp>)], exe: &str) {
    match seen.iter().find(|(n, _)| n == exe) {
        Some((_, Some(s))) => row(out, exe, Some(s)),
        Some((_, None)) => out.push_str(&format!("{exe:<22} запущен, время старта недоступно\n")),
        None => row(out, exe, None),
    }
}

fn row(out: &mut String, name: &str, stamp: Option<&Stamp>) {
    match stamp {
        Some(s) => out.push_str(&format!("{name:<22} {}\n", s.text)),
        None => out.push_str(&format!("{name:<22} -\n")),
    }
}

fn gap(out: &mut String, name: &str, from: Option<&Stamp>, to: Option<&Stamp>) {
    if let (Some(from), Some(to)) = (from, to) {
        out.push_str(&format!("{name:<22} {:.1} с\n", (to.ms - from.ms) as f64 / 1000.0));
    }
}

fn stamp<'a>(seen: &'a [(String, Option<Stamp>)], name: &str) -> Option<&'a Stamp> {
    seen.iter().find(|(n, _)| n == name).and_then(|(_, s)| s.as_ref())
}

fn note_procs(seen: &mut Vec<(String, Option<Stamp>)>, watch: &[String]) {
    for (name, stamp) in running() {
        if !watch.iter().any(|exe| exe == &name) {
            continue;
        }
        if let Some((_, old)) = seen.iter_mut().find(|(n, _)| n == &name) {
            match (old.as_ref(), stamp) {
                (Some(prev), Some(next)) if next.ms < prev.ms => *old = Some(next),
                (None, Some(next)) => *old = Some(next),
                _ => {}
            }
        } else {
            seen.push((name, stamp));
        }
    }
}

fn running() -> Vec<(String, Option<Stamp>)> {
    nt_running().unwrap_or_else(toolhelp_running)
}

fn nt_running() -> Option<Vec<(String, Option<Stamp>)>> {
    let mut size = 1 << 20;
    loop {
        let mut buf = vec![0u8; size];
        let mut needed = 0u32;
        let status = unsafe { NtQuerySystemInformation(SYSTEM_PROCESS_INFORMATION, buf.as_mut_ptr(), size as u32, &mut needed) };
        if status == STATUS_INFO_LENGTH_MISMATCH {
            size = (needed as usize).max(size.saturating_mul(2)).min(64 << 20);
            continue;
        }
        if status < 0 {
            return None;
        }
        return Some(parse_nt_processes(&buf));
    }
}

fn parse_nt_processes(buf: &[u8]) -> Vec<(String, Option<Stamp>)> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    loop {
        if offset + 88 > buf.len() {
            break;
        }
        let next = read_u32(buf, offset) as usize;
        let created = read_i64(buf, offset + 32);
        let (name_len_off, name_ptr_off) = if cfg!(target_pointer_width = "64") { (56, 64) } else { (56, 60) };
        let pid_off = if cfg!(target_pointer_width = "64") { 80 } else { 68 };
        if offset + pid_off + std::mem::size_of::<usize>() > buf.len() {
            break;
        }
        let name_len = read_u16(buf, offset + name_len_off) as usize;
        let name_ptr = read_ptr(buf, offset + name_ptr_off);
        let pid = read_usize(buf, offset + pid_off) as u32;
        if let Some(name) = process_name(name_ptr, name_len) {
            let stamp = stamp_from_create_time(created).or_else(|| process_start(pid));
            out.push((name, stamp));
        }
        if next == 0 {
            break;
        }
        offset = offset.saturating_add(next);
    }
    out
}

fn process_name(ptr: *const u16, bytes: usize) -> Option<String> {
    if ptr.is_null() || bytes < 2 {
        return None;
    }
    let chars = bytes / 2;
    let slice = unsafe { std::slice::from_raw_parts(ptr, chars) };
    let text = String::from_utf16_lossy(slice);
    let file = text.rsplit(['\\', '/']).next().unwrap_or(&text).to_lowercase();
    (!file.is_empty()).then_some(file)
}

fn stamp_from_create_time(ticks: i64) -> Option<Stamp> {
    (ticks > 0).then(|| {
        let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks as u64 >> 32) as u32 };
        stamp_from_filetime(ft)
    }).flatten()
}

fn toolhelp_running() -> Vec<(String, Option<Stamp>)> {
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let name = utf16(&entry.szExeFile).to_lowercase();
                out.push((name, process_start(entry.th32ProcessID)));
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    out
}

fn process_start(pid: u32) -> Option<Stamp> {
    unsafe {
        let handle: HANDLE = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut created = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let mut dummy = created;
        let ok = GetProcessTimes(handle, &mut created, &mut dummy, &mut dummy, &mut dummy);
        CloseHandle(handle);
        (ok != 0).then(|| stamp_from_filetime(created)).flatten()
    }
}

fn desktop_visible() -> bool {
    window_up("Progman", None) || window_up("Shell_TrayWnd", None)
}

fn winrust_seen(seen: &[(String, Option<Stamp>)]) -> bool {
    OPTIONAL_PROCS.iter().any(|(exe, kind)| *kind == "winrust" && seen.iter().any(|(n, _)| n == exe))
}

fn extras_ready(seen: &[(String, Option<Stamp>)], watch: &[String], winrust: bool, rs_desktop: bool, topbar: bool, desktop_at: Option<std::time::Instant>) -> bool {
    let Some(desktop_at) = desktop_at else {
        return false;
    };
    if winrust && !(rs_desktop && topbar) {
        return false;
    }
    let custom = custom_watch();
    let pending = custom.iter().any(|exe| watch.iter().any(|w| w == exe) && !seen.iter().any(|(n, _)| n == exe));
    !pending || desktop_at.elapsed() >= EXTRA_GRACE
}

fn watch_list() -> Vec<String> {
    ensure_watch_file();
    let mut names: Vec<String> = CORE_PROCS.iter().map(|s| (*s).to_string()).collect();
    for (exe, _) in OPTIONAL_PROCS {
        names.push((*exe).to_string());
    }
    for exe in custom_watch() {
        if !names.iter().any(|n| n == &exe) {
            names.push(exe);
        }
    }
    names
}

fn custom_watch() -> Vec<String> {
    let mut names = Vec::new();
    for path in watch_paths() {
        if let Ok(text) = fs::read_to_string(&path) {
            for line in text.lines() {
                let line = line.trim().trim_start_matches('\u{feff}');
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let name = line.to_lowercase();
                let name = if name.ends_with(".exe") { name } else { format!("{name}.exe") };
                if !names.iter().any(|n| n == &name) {
                    names.push(name);
                }
            }
        }
    }
    names
}

fn watch_paths() -> Vec<PathBuf> {
    let mut paths = vec![watch_path()];
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            paths.push(dir.join("watch.txt"));
        }
    }
    paths
}

pub fn watch_path() -> PathBuf {
    log_dir().join("watch.txt")
}

fn ensure_watch_file() {
    let path = watch_path();
    if path.exists() {
        return;
    }
    let _ = fs::create_dir_all(log_dir());
    let _ = fs::write(
        path,
        "# Дополнительные процессы для любой Windows, по одному exe в строке.\n# Пример:\n# discord.exe\n# steam.exe\n",
    );
}

fn window_up(class: &str, title: Option<&str>) -> bool {
    let class = wide(class);
    let title = title.map(wide);
    unsafe {
        let hwnd = FindWindowW(class.as_ptr(), title.as_ref().map(|t| t.as_ptr()).unwrap_or(std::ptr::null()));
        !hwnd.is_null() && IsWindowVisible(hwnd) != 0
    }
}

fn boot_time() -> Stamp {
    let up = unsafe { GetTickCount64() } as i64;
    stamp_from_unix_ms(now().ms.saturating_sub(up))
}

pub fn now() -> Stamp {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    stamp_from_unix_ms(ms)
}

fn last_input_stamp() -> Option<Stamp> {
    unsafe {
        let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if GetLastInputInfo(&mut info) == 0 {
            return None;
        }
        let idle = GetTickCount().wrapping_sub(info.dwTime) as i64;
        Some(stamp_from_unix_ms(now().ms.saturating_sub(idle)))
    }
}

pub fn session_times() -> SessionTimes {
    unsafe {
        let mut buf: *mut u16 = std::ptr::null_mut();
        let mut bytes = 0u32;
        if WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut buf, &mut bytes) == 0 || buf.is_null() {
            return SessionTimes { logon: None, last_input: None };
        }
        let info = &*(buf as *const WTSINFOEXW);
        let times = if info.Level == 1 {
            let level = info.Data.WTSInfoExLevel1;
            SessionTimes {
                logon: nonzero_stamp(level.LogonTime),
                last_input: nonzero_stamp(level.LastInputTime),
            }
        } else {
            SessionTimes { logon: None, last_input: None }
        };
        WTSFreeMemory(buf as _);
        times
    }
}

fn nonzero_stamp(ticks: i64) -> Option<Stamp> {
    (ticks > 0).then(|| stamp_from_unix_ms(filetime_ms(ticks as u64)))
}

fn stamp_from_unix_ms(ms: i64) -> Stamp {
    stamp_from_filetime(unix_ms_filetime(ms)).unwrap_or(Stamp { ms, text: format!("{ms}") })
}

fn stamp_from_filetime(ft: FILETIME) -> Option<Stamp> {
    unsafe {
        let mut local = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let mut sys: SYSTEMTIME = std::mem::zeroed();
        if FileTimeToLocalFileTime(&ft, &mut local) == 0 || FileTimeToSystemTime(&local, &mut sys) == 0 {
            return None;
        }
        Some(Stamp {
            ms: filetime_ms(((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64),
            text: format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}", sys.wYear, sys.wMonth, sys.wDay, sys.wHour, sys.wMinute, sys.wSecond, sys.wMilliseconds),
        })
    }
}

fn filetime_ms(ticks: u64) -> i64 {
    (ticks / 10_000) as i64 - 11_644_473_600_000
}

fn unix_ms_filetime(ms: i64) -> FILETIME {
    let ticks = ((ms + 11_644_473_600_000) as u64).saturating_mul(10_000);
    FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 }
}

fn event_after_boot(channel: &str, event_id: u32, boot: &Stamp) -> Option<Stamp> {
    let channel = wide(channel);
    let query = wide(&format!("*[System[(EventID={event_id})]]"));
    unsafe {
        let results = EvtQuery(0, channel.as_ptr(), query.as_ptr(), EvtQueryChannelPath | EvtQueryReverseDirection);
        if results == 0 {
            return None;
        }
        let mut found = None;
        for _ in 0..32 {
            let mut event: EVT_HANDLE = 0;
            let mut returned = 0u32;
            if EvtNext(results, 1, &mut event, 1000, 0, &mut returned) == 0 || returned == 0 {
                break;
            }
            let xml = render_event(event);
            EvtClose(event);
            if let Some(stamp) = xml.as_deref().and_then(stamp_from_event_xml) {
                if stamp.ms + 2000 >= boot.ms {
                    found = Some(stamp);
                    break;
                }
                break;
            }
        }
        EvtClose(results);
        found
    }
}

pub(crate) fn render_event(event: EVT_HANDLE) -> Option<String> {
    unsafe {
        let mut used = 0u32;
        let mut props = 0u32;
        EvtRender(0, event, EvtRenderEventXml, 0, std::ptr::null_mut(), &mut used, &mut props);
        if used == 0 {
            return None;
        }
        let mut buf = vec![0u8; used as usize];
        if EvtRender(0, event, EvtRenderEventXml, used, buf.as_mut_ptr() as _, &mut used, &mut props) == 0 {
            return None;
        }
        let words = buf.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>();
        Some(utf16(&words))
    }
}

pub(crate) fn stamp_from_event_xml(xml: &str) -> Option<Stamp> {
    let key = "SystemTime='";
    let start = xml.find(key)? + key.len();
    let end = xml[start..].find('\'')? + start;
    stamp_from_utc_iso(&xml[start..end])
}

fn stamp_from_utc_iso(text: &str) -> Option<Stamp> {
    let text = text.trim_end_matches('Z');
    let (date, time) = text.split_once('T')?;
    let mut date = date.split('-');
    let year = date.next()?.parse().ok()?;
    let month = date.next()?.parse().ok()?;
    let day = date.next()?.parse().ok()?;
    let (hms, frac) = time.split_once('.').unwrap_or((time, "0"));
    let mut hms = hms.split(':');
    let hour = hms.next()?.parse().ok()?;
    let minute = hms.next()?.parse().ok()?;
    let second = hms.next()?.parse().ok()?;
    let millis = frac.chars().take(3).collect::<String>();
    let millis = format!("{millis:0<3}").parse().ok()?;
    let sys = SYSTEMTIME {
        wYear: year,
        wMonth: month,
        wDay: day,
        wDayOfWeek: 0,
        wHour: hour,
        wMinute: minute,
        wSecond: second,
        wMilliseconds: millis,
    };
    unsafe {
        let mut ft = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        if SystemTimeToFileTime(&sys, &mut ft) == 0 {
            return None;
        }
        stamp_from_filetime(ft)
    }
}

fn write_report(report: &str) {
    let dir = log_dir();
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(dir.join("last.txt"), report);
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(dir.join("log.txt")) {
        let _ = file.write_all(report.as_bytes());
        let _ = file.write_all(b"\n");
    }
}

pub fn log_dir() -> PathBuf {
    PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into())).join("WindowsStartMeasurer")
}

pub fn last_log_path() -> PathBuf {
    log_dir().join("last.txt")
}

pub fn full_log_path() -> PathBuf {
    log_dir().join("log.txt")
}

pub fn install(show_ui: bool) -> bool {
    let _ = fs::create_dir_all(log_dir());
    let flag_ok = fs::remove_file(disabled_flag()).is_ok() || !disabled_flag().exists();
    let startup_ok = write_startup();
    let exe = env::current_exe().expect("current exe");
    let tr = format!("\"{}\" --measure", exe.display());
    let _ = schtasks_ok(&["/Create", "/TN", TASK_NAME, "/SC", "ONLOGON", "/RL", "LIMITED", "/F", "/TR", &tr]);
    let ok = flag_ok && startup_ok && autostart_enabled();
    set_autostart_error(if ok { "" } else { "Не удалось включить автозапуск." });
    if show_ui {
        if ok {
            message("Автозапуск включён. После следующего входа в Windows появится новый лог.", false);
        } else {
            message("Не удалось включить автозапуск. Запустите программу от своего пользователя ещё раз.", true);
        }
    }
    ok
}

pub fn uninstall(show_ui: bool) -> bool {
    let _ = fs::create_dir_all(log_dir());
    let flag_ok = fs::write(disabled_flag(), b"off").is_ok();
    let _ = fs::remove_file(startup_file());
    let _ = schtasks_ok(&["/Delete", "/TN", TASK_NAME, "/F"]);
    if task_present() {
        let _ = schtasks_ok(&["/Change", "/TN", TASK_NAME, "/DISABLE"]);
    }
    let ok = flag_ok && !autostart_enabled();
    set_autostart_error(if ok { "" } else { "Не удалось выключить автозапуск." });
    if show_ui {
        if ok {
            message("Автозапуск выключен.", false);
        } else {
            message("Не удалось выключить автозапуск.", true);
        }
    }
    ok
}

pub fn autostart_enabled() -> bool {
    !disabled_flag().exists() && (startup_file().exists() || task_enabled())
}

pub fn task_installed() -> bool {
    autostart_enabled()
}

fn task_enabled() -> bool {
    match read_task_xml() {
        Some(xml) => task_xml_enabled(&xml),
        None => schtasks_ok(&["/Query", "/TN", TASK_NAME]),
    }
}

fn disabled_flag() -> PathBuf {
    log_dir().join("autostart.off")
}

fn startup_file() -> PathBuf {
    PathBuf::from(env::var_os("APPDATA").unwrap_or_else(|| ".".into()))
        .join(r"Microsoft\Windows\Start Menu\Programs\Startup")
        .join("WindowsStartMeasurer.vbs")
}

fn write_startup() -> bool {
    let exe = match env::current_exe() {
        Ok(path) => path,
        Err(_) => return false,
    };
    let script = format!(
        "CreateObject(\"Wscript.Shell\").Run \"\"\"{}\"\" --measure\", 0, False\r\n",
        exe.display()
    );
    fs::write(startup_file(), script).is_ok()
}

fn task_present() -> bool {
    task_file().exists() || schtasks_ok(&["/Query", "/TN", TASK_NAME])
}

fn task_has_measure_flag() -> bool {
    if let Some(xml) = read_task_xml() {
        return xml.contains("--measure");
    }
    match schtasks_output(&["/Query", "/TN", TASK_NAME, "/XML"]) {
        Some(out) if out.status.success() => decode_output(&out.stdout).contains("--measure"),
        _ => false,
    }
}

fn task_xml_enabled(xml: &str) -> bool {
    if let Some(settings) = xml.split("<Settings>").nth(1) {
        let settings = settings.split("</Settings>").next().unwrap_or(settings);
        return !settings.contains("<Enabled>false</Enabled>");
    }
    true
}

fn task_file() -> PathBuf {
    PathBuf::from(r"C:\Windows\System32\Tasks").join(TASK_NAME)
}

fn read_task_xml() -> Option<String> {
    let bytes = fs::read(task_file()).ok()?;
    Some(decode_output(&bytes))
}

fn schtasks_ok(args: &[&str]) -> bool {
    schtasks_output(args).map(|out| out.status.success()).unwrap_or(false)
}

fn schtasks_output(args: &[&str]) -> Option<std::process::Output> {
    Command::new("schtasks")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .ok()
}

fn set_autostart_error(text: &str) {
    if let Ok(mut slot) = AUTOSTART_ERROR.lock() {
        *slot = text.to_string();
    }
}

pub fn autostart_error() -> String {
    AUTOSTART_ERROR.lock().map(|s| s.clone()).unwrap_or_default()
}

pub fn launched_by_scheduler() -> bool {
    matches!(parent_exe_name().as_deref(), Some("svchost.exe" | "taskeng.exe" | "taskhostw.exe"))
}

fn parent_exe_name() -> Option<String> {
    let pid = std::process::id();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut parent = 0u32;
        let mut names = Vec::new();
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                if entry.th32ProcessID == pid {
                    parent = entry.th32ParentProcessID;
                }
                names.push((entry.th32ProcessID, utf16(&entry.szExeFile).to_lowercase()));
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        names.into_iter().find(|(id, _)| *id == parent).map(|(_, name)| name)
    }
}

pub fn repair_autostart() {
    if autostart_enabled() && (!startup_file().exists() || (task_present() && !task_has_measure_flag())) {
        let _ = install(false);
    }
}

fn decode_output(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && (bytes.starts_with(&[0xFF, 0xFE]) || bytes.get(1) == Some(&0)) {
        let start = if bytes.starts_with(&[0xFF, 0xFE]) { 2 } else { 0 };
        let words = bytes[start..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>();
        String::from_utf16_lossy(&words)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn message(text: &str, error: bool) {
    let text = wide(text);
    let caption = wide("Windows Start Measurer");
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), MB_OK | if error { MB_ICONERROR } else { MB_ICONINFORMATION });
    }
}

fn read_u16(buf: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(buf[offset..offset + 2].try_into().unwrap_or([0, 0]))
}

fn read_u32(buf: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(buf[offset..offset + 4].try_into().unwrap_or([0; 4]))
}

fn read_i64(buf: &[u8], offset: usize) -> i64 {
    i64::from_le_bytes(buf[offset..offset + 8].try_into().unwrap_or([0; 8]))
}

fn read_usize(buf: &[u8], offset: usize) -> usize {
    if cfg!(target_pointer_width = "64") {
        u64::from_le_bytes(buf[offset..offset + 8].try_into().unwrap_or([0; 8])) as usize
    } else {
        u32::from_le_bytes(buf[offset..offset + 4].try_into().unwrap_or([0; 4])) as usize
    }
}

fn read_ptr(buf: &[u8], offset: usize) -> *const u16 {
    read_usize(buf, offset) as *const u16
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn utf16(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

#[derive(Clone)]
pub struct Stamp {
    pub ms: i64,
    pub text: String,
}

pub struct SessionTimes {
    pub logon: Option<Stamp>,
    pub last_input: Option<Stamp>,
}
