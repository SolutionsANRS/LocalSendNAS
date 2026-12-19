//! Optional HEIC/HEIF to JPEG conversion of received photos.
//!
//! Decoding runs in a child process (`localsendnas convert-heic SRC DST`):
//! a damaged or hostile picture can neither stop the service nor keep its
//! memory. One picture is converted at a time, at low priority.

use crate::state::App;
use anyhow::{Context, Result, bail};
use image::ImageEncoder;
use rusqlite::params;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

const QUALITY: u8 = 92;
const MAX_FILE: u64 = 256 * 1024 * 1024;
const MAX_PIXELS: u64 = 64_000_000;
const MAX_MEMORY: u64 = 900 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(600);

/// Prefix stored in `received_files.sha256` when the picture was replaced by
/// its JPEG: the hash is that of the original, kept to recognise duplicates.
pub const HASH_PREFIX: &str = "heic:";

/// Executable used for the child process (tests set it, default: ourselves).
pub static HELPER: OnceLock<PathBuf> = OnceLock::new();

pub fn is_heic(name: &str) -> bool {
    matches!(
        crate::fsx::split_ext(name).1.to_ascii_lowercase().as_str(),
        "heic" | "heif"
    )
}

/// Decode `src` and write an upright sRGB JPEG with the EXIF data to `dst`.
pub fn convert_file(src: &Path, dst: &Path) -> Result<()> {
    let len = std::fs::metadata(src)?.len();
    if len > MAX_FILE {
        bail!("file too large ({len} bytes)");
    }
    let data = std::fs::read(src)?;
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2));
    let opts = heifer::Options::new()
        .with_max_threads(threads)
        .with_max_pixels(MAX_PIXELS)
        .with_max_memory_bytes(MAX_MEMORY);
    let exif = heifer::read_metadata(&data).ok().and_then(|m| m.exif);
    let img = heifer::decode_srgb_rgba8(&data, &opts).context("HEIC decoding")?;
    drop(data);
    let (w, h) = (img.width, img.height);
    // RGBA to RGB in place: no second copy of a large picture in memory.
    let mut px = img.data;
    let n = px.len() / 4;
    for i in 0..n {
        px.copy_within(i * 4..i * 4 + 3, i * 3);
    }
    px.truncate(n * 3);

    let file = std::fs::File::create(dst)?;
    let mut out = std::io::BufWriter::with_capacity(256 * 1024, file);
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, QUALITY);
    if let Some(e) = exif.and_then(upright_exif) {
        let _ = enc.set_exif_metadata(e);
    }
    enc.write_image(&px, w, h, image::ExtendedColorType::Rgb8)
        .context("JPEG encoding")?;
    out.flush()?;
    out.into_inner()
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .sync_all()?;
    Ok(())
}

/// The decoder already rotates the pixels: set the EXIF orientation to 1 and
/// detach the embedded thumbnail. `None` when the block cannot be used.
fn upright_exif(mut e: Vec<u8>) -> Option<Vec<u8>> {
    if e.len() > 65_000 {
        return None; // does not fit in a JPEG segment
    }
    let le = match e.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let u16_at = |e: &[u8], p: usize| -> Option<u16> {
        let b = e.get(p..p.checked_add(2)?)?.try_into().ok()?;
        Some(if le {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    };
    let b: [u8; 4] = e.get(4..8)?.try_into().ok()?;
    let ifd = if le {
        u32::from_le_bytes(b)
    } else {
        u32::from_be_bytes(b)
    } as usize;
    let count = u16_at(&e, ifd)? as usize;
    for i in 0..count {
        let p = ifd + 2 + i * 12;
        if u16_at(&e, p)? == 0x0112 {
            let one: [u8; 2] = if le { [1, 0] } else { [0, 1] };
            e.get_mut(p + 8..p + 10)?.copy_from_slice(&one);
        }
    }
    let next = ifd + 2 + count * 12;
    e.get_mut(next..next + 4)?.fill(0);
    Some(e)
}

/// Entry point of the child process.
pub fn run_child(src: &Path, dst: &Path) -> i32 {
    #[cfg(unix)]
    unsafe {
        let max = (MAX_MEMORY + 200 * 1024 * 1024) as libc::rlim_t;
        let lim = libc::rlimit {
            rlim_cur: max,
            rlim_max: max,
        };
        libc::setrlimit(libc::RLIMIT_AS, &lim);
        libc::nice(10);
    }
    match convert_file(src, dst) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e:#}");
            1
        }
    }
}

async fn convert_in_child(src: &Path, dst: &Path) -> Result<()> {
    let exe = match HELPER.get() {
        Some(p) => p.clone(),
        None => std::env::current_exe()?,
    };
    let child = tokio::process::Command::new(exe)
        .arg("convert-heic")
        .arg(src)
        .arg(dst)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let out = tokio::time::timeout(TIMEOUT, child.wait_with_output())
        .await
        .context("timeout")??;
    if !out.status.success() {
        let msg = String::from_utf8_lossy(&out.stderr);
        bail!("{}", msg.lines().next().unwrap_or("converter stopped"));
    }
    // Never trust an incomplete output: the header must be readable.
    let (w, h) = image::ImageReader::open(dst)?
        .with_guessed_format()?
        .into_dimensions()?;
    if w == 0 || h == 0 {
        bail!("empty picture");
    }
    Ok(())
}

/// Convert a picture that was just received. On any error the original file
/// is left untouched.
pub async fn convert_received(app: App, root: PathBuf, src: PathBuf) {
    let Ok(_permit) = app.heic.acquire().await else {
        return;
    };
    let (enabled, keep) = {
        let s = app.settings.read();
        (s.convert_heic, s.heic_keep_original)
    };
    if !enabled || !src.is_file() {
        return;
    }
    // At the root of the destination: removed at the next start if interrupted.
    let tmp = root.join(format!(".lsn-{}.part", uuid::Uuid::new_v4()));
    let r = convert_and_place(&app, &src, &tmp, keep).await;
    let _ = std::fs::remove_file(&tmp);
    match r {
        Ok(p) => tracing::info!("converted {} -> {}", src.display(), p.display()),
        Err(e) => app.events.problem(
            "warn",
            format!(
                "Conversion en JPG impossible pour {} : {e:#}. Le fichier original est conservé.",
                src.file_name().unwrap_or_default().to_string_lossy()
            ),
        ),
    }
}

async fn convert_and_place(app: &App, src: &Path, tmp: &Path, keep: bool) -> Result<PathBuf> {
    let before = std::fs::metadata(src)?;
    convert_in_child(src, tmp).await?;
    let after = std::fs::metadata(src).context("the original was moved or deleted")?;
    if after.len() != before.len() || after.modified().ok() != before.modified().ok() {
        bail!("the original changed during the conversion");
    }
    let size = std::fs::metadata(tmp)?.len() as i64;
    if let Ok(m) = before.modified() {
        let _ = std::fs::File::options()
            .write(true)
            .open(tmp)
            .and_then(|f| f.set_modified(m));
    }
    let dst = crate::fsx::unique_path(&src.with_extension("jpg"));
    std::fs::rename(tmp, &dst)?;

    let (old, new) = (
        src.to_string_lossy().to_string(),
        dst.to_string_lossy().to_string(),
    );
    app.db
        .call(move |c| {
            let tx = c.transaction()?;
            if keep {
                tx.execute(
                    "INSERT INTO received_files(destination_id,transfer_id,path,size,mime,sha256,received_at,taken_at,sender_fingerprint,sender_alias)
                     SELECT destination_id,transfer_id,?2,?3,'image/jpeg',NULL,received_at,taken_at,sender_fingerprint,sender_alias
                     FROM received_files WHERE path=?1 ORDER BY id DESC LIMIT 1",
                    params![old, new, size],
                )?;
            } else {
                tx.execute(
                    "UPDATE received_files SET path=?2, size=?3, mime='image/jpeg', sha256=?4||sha256 WHERE path=?1",
                    params![old, new, size, HASH_PREFIX],
                )?;
                tx.execute(
                    "UPDATE transfer_files SET final_path=?2 WHERE final_path=?1",
                    params![old, new],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
        .await?;
    if !keep {
        std::fs::remove_file(src)?;
    }
    Ok(dst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exif_orientation_is_reset() {
        for le in [true, false] {
            let w16 = |v: u16| if le { v.to_le_bytes() } else { v.to_be_bytes() };
            let w32 = |v: u32| if le { v.to_le_bytes() } else { v.to_be_bytes() };
            let mut e = if le {
                b"II*\0".to_vec()
            } else {
                b"MM\0*".to_vec()
            };
            e.extend(w32(8));
            e.extend(w16(1));
            e.extend(w16(0x0112));
            e.extend(w16(3));
            e.extend(w32(1));
            e.extend(w16(6));
            e.extend([0, 0]);
            e.extend(w32(1234)); // IFD1 (thumbnail)
            let r = upright_exif(e).unwrap();
            assert_eq!(r[18..20], w16(1));
            assert_eq!(r[22..26], [0; 4]);
        }
        assert!(upright_exif(b"II*\0\xff\xff\xff\xff".to_vec()).is_none());
        assert!(upright_exif(vec![]).is_none());
    }

    #[test]
    fn damaged_files_are_errors() {
        let d = tempfile::tempdir().unwrap();
        let (s, o) = (d.path().join("a.heic"), d.path().join("a.jpg"));
        let sample = include_bytes!("../tests/fixtures/sample.heic");
        for data in [&b"not a picture"[..], &sample[..sample.len() / 2]] {
            std::fs::write(&s, data).unwrap();
            assert!(convert_file(&s, &o).is_err());
        }
    }
}
