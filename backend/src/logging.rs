//! Logging to stderr and to daily log files with retention.

use parking_lot::Mutex;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;

#[derive(Clone)]
pub struct DailyFile {
    inner: Arc<Mutex<(String, Option<File>)>>,
    dir: PathBuf,
}

impl DailyFile {
    fn new(dir: &Path) -> Self {
        Self {
            inner: Arc::new(Mutex::new((String::new(), None))),
            dir: dir.to_path_buf(),
        }
    }
}

/// The Synology service script sets LSN_LOG_STDERR=0: the daily files already
/// hold everything, and a redirected stderr would grow without limit.
fn echo_stderr() -> bool {
    static ECHO: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ECHO.get_or_init(|| {
        std::env::var("LSN_LOG_STDERR")
            .map(|v| v != "0")
            .unwrap_or(true)
    })
}

pub struct Guard(Arc<Mutex<(String, Option<File>)>>, PathBuf);

impl Write for Guard {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let day = chrono::Local::now().format("%Y-%m-%d").to_string();
        let mut g = self.0.lock();
        if g.0 != day || g.1.is_none() {
            let p = self.1.join(format!("localsendnas-{day}.log"));
            g.1 = OpenOptions::new().create(true).append(true).open(p).ok();
            g.0 = day;
        }
        if let Some(f) = g.1.as_mut() {
            let _ = f.write_all(buf);
        }
        if echo_stderr() {
            let _ = std::io::stderr().write_all(buf);
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for DailyFile {
    type Writer = Guard;
    fn make_writer(&'a self) -> Self::Writer {
        Guard(self.inner.clone(), self.dir.clone())
    }
}

pub fn init(dir: Option<&Path>, verbose: bool) {
    let filter = EnvFilter::try_from_env("LSN_LOG").unwrap_or_else(|_| {
        EnvFilter::new(if verbose {
            "localsendnas=debug,info"
        } else {
            "localsendnas=info,warn"
        })
    });
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_target(false);
    match dir {
        Some(d) => {
            let _ = std::fs::create_dir_all(d);
            let _ = builder.with_writer(DailyFile::new(d)).try_init();
        }
        None => {
            let _ = builder.try_init();
        }
    }
}

/// Remove log files older than `days`.
pub fn cleanup(dir: &Path, days: u32) {
    let cutoff = std::time::SystemTime::now() - std::time::Duration::from_secs(days as u64 * 86400);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n.starts_with("localsendnas-")
            && n.ends_with(".log")
            && let Ok(m) = e.metadata().and_then(|m| m.modified())
            && m < cutoff
        {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn log_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "log"))
        .collect();
    v.sort();
    v
}

/// Last `n` lines across the most recent log files.
pub fn tail(dir: &Path, n: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for f in log_files(dir).iter().rev() {
        let Ok(content) = read_tail(f, 2 * 1024 * 1024) else {
            continue;
        };
        let mut file_lines: Vec<String> = content.lines().map(redact).collect();
        file_lines.append(&mut lines);
        lines = file_lines;
        if lines.len() >= n {
            break;
        }
    }
    let start = lines.len().saturating_sub(n);
    lines.split_off(start)
}

fn read_tail(p: &Path, max: u64) -> std::io::Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = File::open(p)?;
    let len = f.metadata()?.len();
    if len > max {
        f.seek(SeekFrom::Start(len - max))?;
    }
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).to_string())
}

/// Remove anything that looks like a secret from a log line.
pub fn redact(line: &str) -> String {
    let mut out = line.to_string();
    for key in ["token=", "pin=", "password", "Authorization:", "Bearer "] {
        if let Some(i) = out.find(key) {
            let start = i + key.len();
            let end = out[start..]
                .find([' ', '&', '"', ','])
                .map(|e| start + e)
                .unwrap_or(out.len());
            out.replace_range(start..end, "***");
        }
    }
    out
}

/// Recent log files for the diagnostic archive (already redacted).
pub fn recent_logs(dir: &Path, files: usize) -> Vec<(String, String)> {
    log_files(dir)
        .into_iter()
        .rev()
        .take(files)
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().to_string();
            let c = read_tail(&p, 4 * 1024 * 1024).ok()?;
            Some((name, c.lines().map(redact).collect::<Vec<_>>().join("\n")))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redaction() {
        assert_eq!(
            redact("POST /upload?sessionId=a&token=secret&x=1"),
            "POST /upload?sessionId=a&token=***&x=1"
        );
        assert_eq!(redact("prepare?pin=1234"), "prepare?pin=***");
        assert!(!redact("Authorization: Bearer abc").contains("abc"));
    }

    #[test]
    fn tail_reads_last_lines() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("localsendnas-2026-01-01.log"), "a\nb\n").unwrap();
        std::fs::write(d.path().join("localsendnas-2026-01-02.log"), "c\nd\n").unwrap();
        assert_eq!(tail(d.path(), 3), vec!["b", "c", "d"]);
    }
}
