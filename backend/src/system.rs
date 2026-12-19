//! Host detection: DSM version, platform/architecture, volumes, memory.
//! In demonstration mode (`--demo`, development only) NAS information is
//! simulated and volumes are mapped to a local folder.

use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct Volume {
    pub path: String,
    pub name: String,
    pub total: u64,
    pub available: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemInfo {
    pub is_synology: bool,
    pub demo: bool,
    pub model: String,
    /// Synology platform name (armada38x, rtd1296, geminilake ...).
    pub platform: String,
    /// CPU architecture reported by the kernel (armv7l, aarch64, x86_64).
    pub machine: String,
    /// Package architecture family (armv7, aarch64, x86_64).
    pub arch: String,
    pub dsm_version: String,
    pub dsm_major: u32,
    pub dsm_minor: u32,
    pub dsm_build: u32,
    pub os: String,
    pub hostname: String,
    #[serde(skip)]
    demo_root: Option<PathBuf>,
}

fn read(p: &str) -> Option<String> {
    std::fs::read_to_string(p).ok()
}

/// Parse `key="value"` files (/etc.defaults/VERSION, synoinfo.conf).
pub fn parse_kv(content: &str, key: &str) -> Option<String> {
    content.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == key).then(|| v.trim().trim_matches('"').to_string())
    })
}

impl SystemInfo {
    pub fn detect(demo_root: Option<PathBuf>) -> Self {
        if let Some(root) = demo_root {
            return Self {
                is_synology: true,
                demo: true,
                model: "DS216 (démo)".into(),
                platform: "armada38x".into(),
                machine: "armv7l".into(),
                arch: "armv7".into(),
                dsm_version: "7.1.1-42962".into(),
                dsm_major: 7,
                dsm_minor: 1,
                dsm_build: 42962,
                os: std::env::consts::OS.into(),
                hostname: "DiskStation-demo".into(),
                demo_root: Some(root),
            };
        }
        let version = read("/etc.defaults/VERSION").or_else(|| read("/etc/VERSION"));
        let synoinfo = read("/etc.defaults/synoinfo.conf").unwrap_or_default();
        let is_synology = version.is_some();
        let (mut ver, mut major, mut minor, mut build) = (String::new(), 0, 0, 0);
        if let Some(v) = &version {
            major = parse_kv(v, "majorversion")
                .and_then(|x| x.parse().ok())
                .unwrap_or(0);
            minor = parse_kv(v, "minorversion")
                .and_then(|x| x.parse().ok())
                .unwrap_or(0);
            build = parse_kv(v, "buildnumber")
                .and_then(|x| x.parse().ok())
                .unwrap_or(0);
            let pv = parse_kv(v, "productversion").unwrap_or_else(|| format!("{major}.{minor}"));
            ver = format!("{pv}-{build}");
        }
        // unique="synology_armada38x_ds216"
        let platform = parse_kv(&synoinfo, "unique")
            .and_then(|u| u.split('_').nth(1).map(str::to_string))
            .or_else(|| std::env::var("SYNOPKG_DSM_ARCH").ok())
            .unwrap_or_default();
        let model = read("/proc/sys/kernel/syno_hw_version")
            .map(|s| s.trim().to_string())
            .or_else(|| parse_kv(&synoinfo, "upnpmodelname"))
            .unwrap_or_else(|| {
                if is_synology {
                    "Synology".into()
                } else {
                    "PC".into()
                }
            });
        let machine = machine();
        let hostname = read("/proc/sys/kernel/hostname")
            .map(|s| s.trim().to_string())
            .or_else(|| std::env::var("COMPUTERNAME").ok())
            .unwrap_or_default();
        Self {
            is_synology,
            demo: false,
            model,
            platform,
            arch: crate::config::build_arch().to_string(),
            machine,
            dsm_version: ver,
            dsm_major: major,
            dsm_minor: minor,
            dsm_build: build,
            os: std::env::consts::OS.into(),
            hostname,
            demo_root: None,
        }
    }

    /// Volumes (Synology `/volumeN`, USB volumes), or home/drives elsewhere.
    pub fn volumes(&self) -> Vec<Volume> {
        let mut out = Vec::new();
        if let Some(root) = &self.demo_root {
            for name in ["volume1", "volume2"] {
                let p = root.join(name);
                let _ = std::fs::create_dir_all(&p);
                out.push(volume(&p, name));
            }
            return out;
        }
        if cfg!(unix) {
            let mounts = read("/proc/mounts").unwrap_or_default();
            let mut seen = Vec::new();
            for l in mounts.lines() {
                let mp = l.split_whitespace().nth(1).unwrap_or("");
                let top = mp.trim_start_matches('/');
                if (top.starts_with("volume") || top.starts_with("volumeUSB"))
                    && !top.contains('/')
                    && !seen.contains(&mp.to_string())
                {
                    seen.push(mp.to_string());
                }
            }
            if seen.is_empty() {
                // Fallback: scan /volume*
                if let Ok(rd) = std::fs::read_dir("/") {
                    for e in rd.flatten() {
                        let n = e.file_name().to_string_lossy().to_string();
                        if n.starts_with("volume") && e.path().is_dir() {
                            seen.push(format!("/{n}"));
                        }
                    }
                }
            }
            seen.sort();
            for p in seen {
                let name = p.trim_start_matches('/').to_string();
                out.push(volume(Path::new(&p), &name));
            }
            if out.is_empty()
                && !self.is_synology
                && let Ok(h) = std::env::var("HOME")
            {
                out.push(volume(Path::new(&h), "home"));
            }
        } else {
            if let Ok(h) = std::env::var("USERPROFILE") {
                out.push(volume(Path::new(&h), "Profil"));
            }
        }
        out
    }

    /// Default suggested reception folder: the "LocalSend" shared folder that
    /// DSM created for the package (path given by the start script), else
    /// first volume + /LocalSend.
    pub fn default_receive_folder(&self) -> String {
        if !self.demo
            && let Ok(p) = std::env::var("LSN_DEFAULT_FOLDER")
            && !p.is_empty()
            && Path::new(&p).is_absolute()
        {
            return p;
        }
        self.volumes()
            .first()
            .map(|v| {
                Path::new(&v.path)
                    .join("LocalSend")
                    .to_string_lossy()
                    .to_string()
            })
            .unwrap_or_else(|| "/volume1/LocalSend".into())
    }
}

fn volume(p: &Path, name: &str) -> Volume {
    Volume {
        path: p.to_string_lossy().to_string(),
        name: name.to_string(),
        total: fs4::total_space(p).unwrap_or(0),
        available: fs4::available_space(p).unwrap_or(0),
    }
}

fn machine() -> String {
    #[cfg(unix)]
    unsafe {
        let mut u: libc::utsname = std::mem::zeroed();
        if libc::uname(&mut u) == 0 {
            let m = std::ffi::CStr::from_ptr(u.machine.as_ptr());
            return m.to_string_lossy().to_string();
        }
    }
    std::env::consts::ARCH.to_string()
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Memory {
    pub total: u64,
    pub available: u64,
    pub process_rss: u64,
}

pub fn memory() -> Memory {
    let mut m = Memory::default();
    if let Some(info) = read("/proc/meminfo") {
        for l in info.lines() {
            let mut it = l.split_whitespace();
            let k = it.next().unwrap_or("");
            let v: u64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0) * 1024;
            match k {
                "MemTotal:" => m.total = v,
                "MemAvailable:" => m.available = v,
                _ => {}
            }
        }
    }
    if let Some(st) = read("/proc/self/status") {
        for l in st.lines() {
            if let Some(v) = l.strip_prefix("VmRSS:") {
                m.process_rss = v
                    .split_whitespace()
                    .next()
                    .and_then(|x| x.parse::<u64>().ok())
                    .unwrap_or(0)
                    * 1024;
            }
        }
    }
    m
}

pub fn cpu_load() -> Option<String> {
    read("/proc/loadavg").map(|s| s.split_whitespace().take(3).collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_version_file() {
        let v = "majorversion=\"7\"\nminorversion=\"1\"\nproductversion=\"7.1.1\"\nbuildnumber=\"42962\"\n";
        assert_eq!(parse_kv(v, "majorversion").as_deref(), Some("7"));
        assert_eq!(parse_kv(v, "buildnumber").as_deref(), Some("42962"));
        assert_eq!(
            parse_kv("unique=\"synology_armada38x_ds216\"", "unique")
                .unwrap()
                .split('_')
                .nth(1),
            Some("armada38x")
        );
    }

    #[test]
    fn demo_volumes() {
        let d = tempfile::tempdir().unwrap();
        let s = SystemInfo::detect(Some(d.path().to_path_buf()));
        assert!(s.demo);
        assert_eq!(s.volumes().len(), 2);
        assert!(s.default_receive_folder().ends_with("LocalSend"));
    }
}
