//! What is left when the shell stops: what it writes to stderr goes to
//! `$XDG_STATE_HOME/shoji-bar-4/shell.log` (the one of the run before is `shell.log.old`), and a
//! panic, on any thread, with its backtrace, is added to `crash.log` there too.
//!
//! A crash by a signal (a segmentation fault, an abort) is kept by systemd-coredump:
//! `coredumpctl info shoji-bar-4`.

use std::backtrace::Backtrace;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// At most this much of `crash.log` is kept from before, so that it never grows without end.
const KEEP: u64 = 1 << 20;

pub fn dir() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(std::env::temp_dir)
        .join("shoji-bar-4")
}

/// Sends stderr to the log and keeps panics. Called first, before anything can panic.
pub fn install() {
    let dir = dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let log = dir.join("shell.log");
    let _ = std::fs::rename(&log, dir.join("shell.log.old"));
    if let Ok(file) = File::create(&log) {
        // SAFETY: both are open descriptors; stderr is now the file, which stays open with it.
        unsafe { libc::dup2(file.as_raw_fd(), libc::STDERR_FILENO) };
    }
    eprintln!(
        "shoji-bar-4 {} started at {} (pid {})",
        env!("CARGO_PKG_VERSION"),
        timestamp(),
        std::process::id()
    );
    trim(&dir.join("crash.log"));

    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(not a string)".into());
        let at = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_default();
        let report = format!(
            "==== {} pid {} thread {:?}\npanicked at {at}:\n{message}\n\nbacktrace:\n{}\n",
            timestamp(),
            std::process::id(),
            thread.name().unwrap_or("(unnamed)"),
            Backtrace::force_capture(),
        );
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("crash.log"))
        {
            let _ = f.write_all(report.as_bytes());
        }
        let _ = std::io::stderr().write_all(report.as_bytes());
        default(info);
    }));
}

/// Keeps the end of a log that has grown past [`KEEP`].
fn trim(path: &std::path::Path) {
    let Ok(meta) = std::fs::metadata(path) else {
        return;
    };
    if meta.len() <= KEEP {
        return;
    }
    if let Ok(all) = std::fs::read(path) {
        let tail = &all[all.len() - KEEP as usize..];
        // From the start of a report.
        let from = tail
            .windows(5)
            .position(|w| w == b"\n====")
            .map_or(0, |p| p + 1);
        let _ = std::fs::write(path, &tail[from..]);
    }
}

/// Now, in UTC: `2026-12-08 11:30:07Z`.
fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}
