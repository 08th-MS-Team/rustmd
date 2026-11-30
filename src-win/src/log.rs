//! Optional diagnostic log (design doc 11): mdview.log in the data folder when [General] Log=1.

use std::cell::RefCell;
use std::collections::HashSet;
use std::io::Write;

use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTimePreciseAsFileTime};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

const MAX_BYTES: u64 = 1024 * 1024;

#[derive(Default)]
struct State {
    path: String,
    enabled: bool,
    seen: HashSet<String>,
}

thread_local! {
    // The UI thread is the only writer (the C++ version used globals for the same reason).
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Sets the file and whether lines are written. A log above 1 MB is moved to mdview.log.old first.
pub fn open(path: &str, enabled: bool) {
    let starting = STATE.with_borrow_mut(|s| {
        let starting = enabled && (!s.enabled || s.path != path);
        s.path = path.to_owned();
        s.enabled = enabled;
        starting
    });
    if starting && std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_BYTES) {
        let _ = std::fs::rename(path, format!("{path}.old"));
    }
}

/// Appends "YYYY-MM-DD hh:mm:ss.mmm text". Does nothing while disabled; never fails loudly.
pub fn write(text: &str) {
    let Some(path) =
        STATE.with_borrow(|s| (s.enabled && !s.path.is_empty()).then(|| s.path.clone()))
    else {
        return;
    };
    let t = unsafe { GetLocalTime() };
    let mut line = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03} ",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    );
    // One line per entry.
    line.extend(
        text.chars()
            .map(|c| if c == '\r' || c == '\n' { ' ' } else { c }),
    );
    line.push_str("\r\n");
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
    {
        let _ = file.write_all(line.as_bytes());
    }
}

/// Writes "perf: <name> <ms> ms" (milliseconds since the process was created) the first time it is
/// called for <name>. tools/perf-probe.ps1 reads these lines to measure startup in CI.
pub fn mark(name: &str) {
    let first = STATE.with_borrow_mut(|s| s.enabled && s.seen.insert(name.to_owned()));
    if !first {
        return;
    }
    let ticks = |f: &FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    let (mut created, mut exited, mut kernel, mut user) = Default::default();
    unsafe {
        if GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
        .is_err()
        {
            return;
        }
        let now = GetSystemTimePreciseAsFileTime();
        let ms = ticks(&now).saturating_sub(ticks(&created)) / 10000; // FILETIME is in 100 ns units
        write(&format!("perf: {name} {ms} ms"));
    }
}
