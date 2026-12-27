//! After logon, copies Windows event logs for this boot into boot-events.txt.
//! The slow gap is before the session starts, so the dump is taken from the logs after the fact.

use std::fs;
use windows_sys::Win32::{
    Foundation::{GetLastError, FILETIME, SYSTEMTIME},
    System::{
        EventLog::{EvtClose, EvtNext, EvtQuery, EvtQueryChannelPath, EVT_HANDLE},
        Time::FileTimeToSystemTime,
    },
};

use crate::measure::{self, Stamp};

const MAX_EVENTS: usize = 2500;
const GAP_MS: i64 = 5_000;
const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_EVT_CHANNEL_NOT_FOUND: u32 = 15007;

const CHANNELS: &[(&str, bool)] = &[
    ("Microsoft-Windows-Winlogon/Operational", false),
    ("Microsoft-Windows-Winlogon/Diagnostic", false),
    ("Microsoft-Windows-User Profile Service/Operational", false),
    ("Microsoft-Windows-GroupPolicy/Operational", false),
    ("Microsoft-Windows-Diagnostics-Performance/Operational", false),
    ("Microsoft-Windows-Shell-Core/Operational", false),
    ("System", true),
];

struct EventRow {
    ms: i64,
    time: String,
    channel: String,
    provider: String,
    id: String,
    level: String,
    detail: String,
}

pub fn write_boot_events(boot: &Stamp, auth_start: Option<&Stamp>, session: Option<&Stamp>) {
    let until = measure::now();
    let mut out = format!("=== {} ===\n", until.text);
    out.push_str(&format!("загрузка Windows       {}\n", boot.text));
    if let Some(auth) = auth_start {
        out.push_str(&format!("начало входа           {}\n", auth.text));
    }
    if let Some(session) = session {
        out.push_str(&format!("сессия Windows         {}\n", session.text));
    }
    out.push_str(&format!("снято                  {}\n\n", until.text));

    let mut rows = Vec::new();
    for (channel, system_filter) in CHANNELS {
        match read_channel(channel, boot.ms, until.ms, *system_filter) {
            Ok(mut found) => {
                out.push_str(&format!("{channel}: {} событий\n", found.len()));
                rows.append(&mut found);
            }
            Err(err) => out.push_str(&format!("{channel}: {err}\n")),
        }
    }

    rows.sort_by_key(|row| row.ms);
    out.push('\n');
    write_gaps(&mut out, boot, auth_start, session, &rows);
    out.push_str("события:\n");
    if rows.is_empty() {
        out.push_str("нет событий в этом окне\n");
    }
    for row in &rows {
        out.push_str(&format!("{}  {:<18}  id={:<5}  {:<8}  {}\n", row.time, short_channel(&row.channel), row.id, row.level, row.provider));
        if !row.detail.is_empty() {
            out.push_str(&format!("    {}\n", row.detail));
        }
    }

    let dir = measure::log_dir();
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(dir.join("boot-events.txt"), out);
}

fn write_gaps(out: &mut String, boot: &Stamp, auth_start: Option<&Stamp>, session: Option<&Stamp>, rows: &[EventRow]) {
    out.push_str("паузы больше 5 с:\n");
    let from = auth_start.map(|s| s.ms).unwrap_or(boot.ms);
    let to = session.map(|s| s.ms).unwrap_or(boot.ms);
    let mut marks: Vec<(i64, String)> = vec![(boot.ms, "загрузка Windows".into())];
    if let Some(auth) = auth_start {
        marks.push((auth.ms, "начало входа".into()));
    }
    for row in rows.iter().filter(|row| row.ms >= from.saturating_sub(2_000) && row.ms <= to.saturating_add(2_000)) {
        marks.push((row.ms, format!("{} id={}", short_channel(&row.channel), row.id)));
    }
    if let Some(session) = session {
        marks.push((session.ms, "сессия Windows".into()));
    }
    marks.sort_by_key(|m| m.0);
    marks.dedup_by_key(|m| m.0);
    let mut found = false;
    for pair in marks.windows(2) {
        let gap = pair[1].0 - pair[0].0;
        if gap >= GAP_MS {
            found = true;
            out.push_str(&format!("  {:.1} с  {}  ->  {}\n", gap as f64 / 1000.0, pair[0].1, pair[1].1));
        }
    }
    if !found {
        out.push_str("  нет\n");
    }
    out.push('\n');
}

fn read_channel(channel: &str, from_ms: i64, to_ms: i64, system_filter: bool) -> Result<Vec<EventRow>, String> {
    let path = measure::wide(channel);
    let query = measure::wide(&format!(
        "*[System[TimeCreated[@SystemTime>='{}' and @SystemTime<='{}']]]",
        utc_iso(from_ms.saturating_sub(2_000)),
        utc_iso(to_ms.saturating_add(2_000))
    ));
    unsafe {
        let results = EvtQuery(0, path.as_ptr(), query.as_ptr(), EvtQueryChannelPath);
        if results == 0 {
            return Err(query_error(GetLastError()));
        }
        let mut rows = Vec::new();
        let mut scanned = 0usize;
        loop {
            if scanned >= MAX_EVENTS {
                break;
            }
            let mut event: EVT_HANDLE = 0;
            let mut returned = 0u32;
            if EvtNext(results, 1, &mut event, 2000, 0, &mut returned) == 0 || returned == 0 {
                break;
            }
            scanned += 1;
            if let Some(xml) = measure::render_event(event) {
                if let Some(row) = row_from_xml(channel, &xml) {
                    if !system_filter || keep_system(&row) {
                        rows.push(row);
                    }
                }
            }
            EvtClose(event);
        }
        EvtClose(results);
        Ok(rows)
    }
}

fn keep_system(row: &EventRow) -> bool {
    if matches!(row.level.as_str(), "крит" | "ошибка" | "предупр") {
        return true;
    }
    matches!(
        row.provider.as_str(),
        "Service Control Manager"
            | "Microsoft-Windows-Winlogon"
            | "Microsoft-Windows-User Profile Service"
            | "Microsoft-Windows-Kernel-General"
            | "Microsoft-Windows-Kernel-Power"
            | "Microsoft-Windows-GroupPolicy"
            | "EventLog"
    )
}

fn row_from_xml(channel: &str, xml: &str) -> Option<EventRow> {
    let stamp = measure::stamp_from_event_xml(xml)?;
    Some(EventRow {
        ms: stamp.ms,
        time: stamp.text,
        channel: channel.to_string(),
        provider: attr(xml, "Provider Name='").or_else(|| attr(xml, "Provider Name=\"")).unwrap_or_else(|| "-".into()),
        id: tag(xml, "EventID").unwrap_or_else(|| "-".into()),
        level: level_name(&tag(xml, "Level").unwrap_or_default()),
        detail: event_detail(xml),
    })
}

fn event_detail(xml: &str) -> String {
    let mut parts = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<Data") {
        rest = &rest[start + 5..];
        let name = attr(rest, "Name='").or_else(|| attr(rest, "Name=\"")).unwrap_or_default();
        let Some(gt) = rest.find('>') else { break };
        let after = &rest[gt + 1..];
        let Some(end) = after.find("</Data>") else { break };
        let value = decode_xml(after[..end].trim());
        rest = &after[end + 7..];
        if value.is_empty() {
            continue;
        }
        if name.is_empty() {
            parts.push(value);
        } else {
            parts.push(format!("{name}={value}"));
        }
        if parts.len() >= 8 {
            break;
        }
    }
    let text = parts.join("; ");
    if text.chars().count() > 240 {
        format!("{}…", text.chars().take(240).collect::<String>())
    } else {
        text
    }
}

fn query_error(code: u32) -> String {
    match code {
        ERROR_ACCESS_DENIED => "нет доступа, запустите тулзу от администратора".into(),
        ERROR_EVT_CHANNEL_NOT_FOUND => "канал недоступен".into(),
        other => format!("не открылся, код {other}"),
    }
}

fn utc_iso(ms: i64) -> String {
    let ticks = ((ms + 11_644_473_600_000) as u64).saturating_mul(10_000);
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    unsafe {
        let mut sys: SYSTEMTIME = std::mem::zeroed();
        if FileTimeToSystemTime(&ft, &mut sys) == 0 {
            return "1970-01-01T00:00:00.000Z".into();
        }
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
            sys.wYear, sys.wMonth, sys.wDay, sys.wHour, sys.wMinute, sys.wSecond, sys.wMilliseconds
        )
    }
}

fn short_channel(channel: &str) -> String {
    channel.rsplit('/').next().unwrap_or(channel).replace("Microsoft-Windows-", "")
}

fn level_name(level: &str) -> String {
    match level {
        "1" => "крит".into(),
        "2" => "ошибка".into(),
        "3" => "предупр".into(),
        "4" => "инфо".into(),
        "5" => "подробно".into(),
        other if other.is_empty() => "-".into(),
        other => other.into(),
    }
}

fn tag(xml: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(xml[start..end].trim().to_string())
}

fn attr(xml: &str, key: &str) -> Option<String> {
    let start = xml.find(key)? + key.len();
    let quote = key.chars().last()?;
    let end = xml[start..].find(quote)? + start;
    Some(xml[start..end].to_string())
}

fn decode_xml(text: &str) -> String {
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&").replace("&quot;", "\"").replace("&apos;", "'")
}

pub fn boot_events_path() -> std::path::PathBuf {
    measure::log_dir().join("boot-events.txt")
}
