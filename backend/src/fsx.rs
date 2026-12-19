//! Filesystem safety helpers: confinement to allowed roots, name sanitizing,
//! duplicate naming and file categories.

use std::path::{Component, Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum PathError {
    #[error("chemin invalide")]
    Invalid,
    #[error("chemin hors des dossiers autorisés")]
    OutsideRoot,
    #[error("dossier système protégé")]
    Protected,
    #[error("introuvable")]
    NotFound,
}

/// Names that must never be exposed or written through the web interface.
pub fn is_protected_name(name: &str) -> bool {
    name.starts_with('@')          // Synology system folders (@appstore, @eaDir, @database ...)
        || name == "#snapshot"
        || name.starts_with(".lsn-")   // our temporary files
        || name == ".localsendnas"
}

/// Normalise a path string without touching the filesystem.
/// Rejects `..`, NUL bytes and relative paths.
pub fn normalize_abs(p: &str) -> Result<PathBuf, PathError> {
    if p.is_empty() || p.contains('\0') {
        return Err(PathError::Invalid);
    }
    let path = Path::new(p);
    if !path.is_absolute() {
        return Err(PathError::Invalid);
    }
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::Prefix(_) | Component::RootDir => out.push(c.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => return Err(PathError::Invalid),
            Component::Normal(n) => out.push(n),
        }
    }
    Ok(out)
}

/// Canonicalize the deepest existing ancestor of `p`, then re-append the rest.
fn canonical_lenient(p: &Path) -> std::io::Result<PathBuf> {
    let mut existing = p.to_path_buf();
    let mut rest = Vec::new();
    loop {
        match std::fs::canonicalize(&existing) {
            Ok(c) => {
                let mut c = c;
                for r in rest.iter().rev() {
                    c.push(r);
                }
                return Ok(strip_verbatim(c));
            }
            Err(e) => {
                let name = existing.file_name().map(|n| n.to_os_string());
                match (name, existing.parent()) {
                    (Some(n), Some(parent)) => {
                        rest.push(n);
                        existing = parent.to_path_buf();
                    }
                    _ => return Err(e),
                }
            }
        }
    }
}

/// On Windows canonicalize returns `\\?\C:\...`; keep paths comparable.
fn strip_verbatim(p: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let s = p.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\")
            && !rest.starts_with("UNC\\")
        {
            return PathBuf::from(rest.to_string());
        }
    }
    p
}

/// Resolve `p` (absolute) and verify that, after resolving symbolic links,
/// it stays inside one of `roots`. Returns the canonical path.
pub fn confine(p: &str, roots: &[String]) -> Result<PathBuf, PathError> {
    let norm = normalize_abs(p)?;
    for comp in norm.components() {
        if let Component::Normal(n) = comp
            && is_protected_name(&n.to_string_lossy())
        {
            return Err(PathError::Protected);
        }
    }
    let canon = canonical_lenient(&norm).map_err(|_| PathError::NotFound)?;
    for r in roots {
        if let Ok(rc) = canonical_lenient(Path::new(r))
            && canon.starts_with(&rc)
        {
            return Ok(canon);
        }
    }
    Err(PathError::OutsideRoot)
}

/// Verify that `child` (possibly not existing yet) resolves inside `base`.
pub fn ensure_inside(base: &Path, child: &Path) -> Result<PathBuf, PathError> {
    let b = canonical_lenient(base).map_err(|_| PathError::NotFound)?;
    let c = canonical_lenient(child).map_err(|_| PathError::Invalid)?;
    if c.starts_with(&b) {
        Ok(c)
    } else {
        Err(PathError::OutsideRoot)
    }
}

/// Sanitize a single file or folder name coming from a client.
pub fn sanitize_name(name: &str) -> Option<String> {
    let mut s: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    s = s.trim().trim_end_matches('.').trim().to_string();
    if s.is_empty() || s == "." || s == ".." {
        return None;
    }
    if is_protected_name(&s) {
        s = format!("_{s}");
    }
    // Windows reserved names (keeps files portable to SMB clients).
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "LPT1"
            | "LPT2"
            | "LPT3"
    ) {
        s = format!("_{s}");
    }
    // Limit to 255 bytes (ext4/btrfs limit) keeping the extension.
    if s.len() > 240 {
        let (stem, ext) = split_ext(&s);
        let ext = ext.chars().take(16).collect::<String>();
        let mut stem: String = stem.to_string();
        while stem.len() + ext.len() + 1 > 240 {
            stem.pop();
        }
        s = if ext.is_empty() {
            stem
        } else {
            format!("{stem}.{ext}")
        };
    }
    Some(s)
}

/// Turn a LocalSend `fileName` (which may contain a relative folder path when
/// a folder is sent) into safe relative components.
pub fn sanitize_relative(file_name: &str) -> Option<PathBuf> {
    let parts: Vec<String> = file_name
        .split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != "." && *p != "..")
        .filter_map(sanitize_name)
        .collect();
    if parts.is_empty() || parts.len() > 32 {
        return None;
    }
    Some(parts.iter().collect())
}

pub fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 && i < name.len() - 1 => (&name[..i], &name[i + 1..]),
        _ => (name, ""),
    }
}

/// `IMG.jpg` -> `IMG (1).jpg`, `IMG (2).jpg`, ... first name that does not exist.
pub fn unique_path(p: &Path) -> PathBuf {
    if !p.exists() && p.symlink_metadata().is_err() {
        return p.to_path_buf();
    }
    let parent = p.parent().unwrap_or(Path::new(""));
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let (stem, ext) = split_ext(&name);
    for i in 1..100_000 {
        let candidate = if ext.is_empty() {
            format!("{stem} ({i})")
        } else {
            format!("{stem} ({i}).{ext}")
        };
        let c = parent.join(candidate);
        if c.symlink_metadata().is_err() {
            return c;
        }
    }
    parent.join(format!("{stem}-{}.{ext}", uuid::Uuid::new_v4()))
}

pub fn category(name: &str, mime: Option<&str>) -> &'static str {
    let ext = split_ext(name).1.to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "heic" | "heif" | "bmp" | "tif" | "tiff"
        | "avif" | "dng" | "cr2" | "cr3" | "nef" | "arw" | "orf" | "rw2" | "raf" | "svg" => {
            return "image";
        }
        "mp4" | "mov" | "mkv" | "avi" | "m4v" | "3gp" | "webm" | "wmv" | "mts" | "m2ts" | "mpg"
        | "mpeg" | "flv" => return "video",
        "mp3" | "m4a" | "aac" | "flac" | "wav" | "ogg" | "opus" | "wma" | "aiff" | "alac" => {
            return "audio";
        }
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp"
        | "txt" | "md" | "rtf" | "csv" | "pages" | "numbers" | "key" | "epub" | "json" | "xml"
        | "html" | "htm" => return "document",
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "zst" | "tgz" | "iso" | "dmg"
        | "apk" | "ipa" => return "archive",
        _ => {}
    }
    match mime.unwrap_or("") {
        m if m.starts_with("image/") => "image",
        m if m.starts_with("video/") => "video",
        m if m.starts_with("audio/") => "audio",
        m if m.starts_with("text/") || m == "application/pdf" => "document",
        _ => "other",
    }
}

pub fn mime_for(name: &str) -> String {
    let ext = split_ext(name).1.to_ascii_lowercase();
    match ext.as_str() {
        "heic" => "image/heic".into(),
        "heif" => "image/heif".into(),
        "mkv" => "video/x-matroska".into(),
        "mov" => "video/quicktime".into(),
        _ => mime_guess::from_path(name)
            .first_or_octet_stream()
            .essence_str()
            .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_names() {
        assert_eq!(sanitize_name("a/b\\c:d").unwrap(), "a_b_c_d");
        assert_eq!(sanitize_name(".."), None);
        assert_eq!(sanitize_name("   "), None);
        assert_eq!(sanitize_name("@eaDir").unwrap(), "_@eaDir");
        assert_eq!(sanitize_name("CON.txt").unwrap(), "_CON.txt");
        assert_eq!(sanitize_name("été 🎉 #1.jpg").unwrap(), "été 🎉 #1.jpg");
        assert_eq!(sanitize_name("file.").unwrap(), "file");
        let long = format!("{}.jpeg", "x".repeat(400));
        let s = sanitize_name(&long).unwrap();
        assert!(s.len() <= 240 && s.ends_with(".jpeg"));
    }

    #[test]
    fn relative_paths_cannot_escape() {
        assert_eq!(
            sanitize_relative("../../etc/passwd").unwrap(),
            PathBuf::from("etc").join("passwd")
        );
        assert_eq!(
            sanitize_relative("/abs/x.txt").unwrap(),
            PathBuf::from("abs").join("x.txt")
        );
        assert_eq!(
            sanitize_relative("dir\\sub\\..\\f.txt").unwrap(),
            PathBuf::from("dir").join("sub").join("f.txt")
        );
        assert!(sanitize_relative("../..").is_none());
        assert!(sanitize_relative("").is_none());
    }

    #[test]
    fn unique_names() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("IMG_0001.jpg");
        assert_eq!(unique_path(&p), p);
        std::fs::write(&p, b"a").unwrap();
        assert_eq!(unique_path(&p), d.path().join("IMG_0001 (1).jpg"));
        std::fs::write(d.path().join("IMG_0001 (1).jpg"), b"a").unwrap();
        assert_eq!(unique_path(&p), d.path().join("IMG_0001 (2).jpg"));
        let n = d.path().join("README");
        std::fs::write(&n, b"a").unwrap();
        assert_eq!(unique_path(&n), d.path().join("README (1)"));
    }

    #[test]
    fn confinement() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("root");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::create_dir_all(d.path().join("outside")).unwrap();
        let roots = vec![root.to_string_lossy().to_string()];
        assert!(confine(&root.join("sub").to_string_lossy(), &roots).is_ok());
        assert!(confine(&root.join("sub").join("new.txt").to_string_lossy(), &roots).is_ok());
        assert!(matches!(
            confine(&d.path().join("outside").to_string_lossy(), &roots),
            Err(PathError::OutsideRoot)
        ));
        let dotdot = format!(
            "{}{}..{}outside",
            root.display(),
            std::path::MAIN_SEPARATOR,
            std::path::MAIN_SEPARATOR
        );
        assert!(matches!(confine(&dotdot, &roots), Err(PathError::Invalid)));
        assert!(matches!(
            confine(&root.join("@eaDir").to_string_lossy(), &roots),
            Err(PathError::Protected)
        ));
        assert!(confine("relative/path", &roots).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn symlink_escape_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("root");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(d.path().join("secret")).unwrap();
        std::os::unix::fs::symlink(d.path().join("secret"), root.join("link")).unwrap();
        let roots = vec![root.to_string_lossy().to_string()];
        assert!(matches!(
            confine(&root.join("link").to_string_lossy(), &roots),
            Err(PathError::OutsideRoot)
        ));
        assert!(ensure_inside(&root, &root.join("link").join("x")).is_err());
    }

    #[test]
    fn categories() {
        assert_eq!(category("a.HEIC", None), "image");
        assert_eq!(category("a.mov", None), "video");
        assert_eq!(category("a.bin", Some("audio/mpeg")), "audio");
        assert_eq!(category("a.bin", None), "other");
    }
}
