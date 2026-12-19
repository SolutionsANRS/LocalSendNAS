//! Thumbnail generation with a bounded worker pool and a size-limited disk
//! cache. Designed for low-memory NAS: JPEG files are decoded at a reduced
//! scale (DCT scaling), at most `workers` images are decoded at once, and
//! Synology's own thumbnails (@eaDir) are reused when they exist.
//! Original files are never modified.

use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};
use tokio::sync::Semaphore;

pub struct Thumbs {
    dir: PathBuf,
    sem: Arc<Semaphore>,
    ffmpeg: Option<PathBuf>,
}

pub const SIZE_SMALL: u32 = 320;
pub const SIZE_LARGE: u32 = 1280;
const MAX_PIXELS: u64 = 60_000_000;

impl Thumbs {
    pub fn new(dir: PathBuf, workers: usize) -> Self {
        Self {
            dir,
            sem: Arc::new(Semaphore::new(workers.max(1))),
            ffmpeg: find_ffmpeg(),
        }
    }

    pub fn ffmpeg(&self) -> Option<&Path> {
        self.ffmpeg.as_deref()
    }

    fn cache_path(&self, src: &Path, size: u32) -> Option<PathBuf> {
        let meta = std::fs::metadata(src).ok()?;
        let mtime = meta
            .modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_secs();
        let mut h = Sha256::new();
        h.update(src.to_string_lossy().as_bytes());
        h.update(mtime.to_le_bytes());
        h.update(meta.len().to_le_bytes());
        h.update(size.to_le_bytes());
        let k = hex::encode(h.finalize());
        Some(self.dir.join(&k[..2]).join(format!("{}.jpg", &k[2..])))
    }

    /// Return a JPEG thumbnail path for `src`, generating it if needed.
    pub async fn get(&self, src: &Path, size: u32) -> Option<PathBuf> {
        if let Some(syno) = synology_thumb(src, size) {
            return Some(syno);
        }
        let cache = self.cache_path(src, size)?;
        if cache.exists() {
            return Some(cache);
        }
        let _permit = self.sem.acquire().await.ok()?;
        if cache.exists() {
            return Some(cache);
        }
        let kind = crate::fsx::category(&src.to_string_lossy(), None);
        let ext = src
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let src2 = src.to_path_buf();
        let cache2 = cache.clone();
        let native = matches!(
            ext.as_str(),
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp"
        );
        if native {
            let ok =
                tokio::task::spawn_blocking(move || generate_image(&src2, &cache2, size).is_ok())
                    .await
                    .unwrap_or(false);
            if ok {
                return Some(cache);
            }
        }
        // Videos and HEIC/HEIF/RAW: use ffmpeg when it exists on the NAS.
        if let Some(ff) = &self.ffmpeg
            && (kind == "video"
                || matches!(ext.as_str(), "heic" | "heif" | "avif" | "tif" | "tiff"))
            && ffmpeg_thumb(ff, src, &cache, size, kind == "video").await
        {
            return Some(cache);
        }
        None
    }

    /// Delete the oldest thumbnails until the cache fits in `max_bytes`.
    pub fn enforce_limit(&self, max_bytes: u64) -> (u64, usize) {
        let mut files = Vec::new();
        let mut total = 0u64;
        for sub in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            for f in std::fs::read_dir(sub.path())
                .into_iter()
                .flatten()
                .flatten()
            {
                if let Ok(m) = f.metadata() {
                    total += m.len();
                    files.push((m.modified().unwrap_or(UNIX_EPOCH), m.len(), f.path()));
                }
            }
        }
        let mut removed = 0;
        if total > max_bytes {
            files.sort_by_key(|f| f.0);
            for (_, len, p) in files {
                if total <= max_bytes * 9 / 10 {
                    break;
                }
                if std::fs::remove_file(&p).is_ok() {
                    total -= len;
                    removed += 1;
                }
            }
        }
        (total, removed)
    }

    pub fn clear(&self) -> std::io::Result<()> {
        if self.dir.exists() {
            std::fs::remove_dir_all(&self.dir)?;
        }
        std::fs::create_dir_all(&self.dir)
    }

    pub fn cache_size(&self) -> u64 {
        let mut total = 0;
        for sub in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            for f in std::fs::read_dir(sub.path())
                .into_iter()
                .flatten()
                .flatten()
            {
                total += f.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
        total
    }
}

/// Synology Photos / File Station thumbnails: `<dir>/@eaDir/<name>/SYNOPHOTO_THUMB_*.jpg`.
fn synology_thumb(src: &Path, size: u32) -> Option<PathBuf> {
    let dir = src.parent()?.join("@eaDir").join(src.file_name()?);
    let names: &[&str] = if size <= SIZE_SMALL {
        &[
            "SYNOPHOTO_THUMB_M.jpg",
            "SYNOPHOTO_THUMB_SM.jpg",
            "SYNOPHOTO_THUMB_L.jpg",
        ]
    } else {
        &[
            "SYNOPHOTO_THUMB_XL.jpg",
            "SYNOPHOTO_THUMB_L.jpg",
            "SYNOPHOTO_THUMB_M.jpg",
        ]
    };
    names.iter().map(|n| dir.join(n)).find(|p| p.is_file())
}

fn apply_orientation(img: DynamicImage, o: u32) -> DynamicImage {
    match o {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

fn decode_jpeg_scaled(src: &Path, size: u32) -> anyhow::Result<DynamicImage> {
    let f = std::fs::File::open(src)?;
    let mut dec = jpeg_decoder::Decoder::new(std::io::BufReader::new(f));
    dec.read_info()?;
    let info = dec.info().ok_or_else(|| anyhow::anyhow!("no jpeg info"))?;
    if info.width as u64 * info.height as u64 > 200_000_000 {
        anyhow::bail!("image too large");
    }
    // Decode directly at 1/2, 1/4 or 1/8 of the size when possible.
    let target = (size * 2).min(u16::MAX as u32) as u16;
    let (w, h) = dec.scale(target, target)?;
    let pixels = dec.decode()?;
    let info = dec.info().ok_or_else(|| anyhow::anyhow!("no jpeg info"))?;
    let img = match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => {
            image::RgbImage::from_raw(w as u32, h as u32, pixels).map(DynamicImage::ImageRgb8)
        }
        jpeg_decoder::PixelFormat::L8 => {
            image::GrayImage::from_raw(w as u32, h as u32, pixels).map(DynamicImage::ImageLuma8)
        }
        jpeg_decoder::PixelFormat::CMYK32 => {
            let rgb: Vec<u8> = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| {
                    let k = p[3] as u32;
                    [
                        (p[0] as u32 * k / 255) as u8,
                        (p[1] as u32 * k / 255) as u8,
                        (p[2] as u32 * k / 255) as u8,
                    ]
                })
                .collect();
            image::RgbImage::from_raw(w as u32, h as u32, rgb).map(DynamicImage::ImageRgb8)
        }
        _ => None,
    };
    img.ok_or_else(|| anyhow::anyhow!("unsupported jpeg pixel format"))
}

pub fn generate_image(src: &Path, dst: &Path, size: u32) -> anyhow::Result<()> {
    let ext = src
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let img = if ext == "jpg" || ext == "jpeg" {
        decode_jpeg_scaled(src, size)?
    } else {
        let reader = image::ImageReader::open(src)?.with_guessed_format()?;
        let (w, h) = reader.into_dimensions()?;
        if w as u64 * h as u64 > MAX_PIXELS {
            anyhow::bail!("image too large for thumbnail");
        }
        let mut reader = image::ImageReader::open(src)?.with_guessed_format()?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(256 * 1024 * 1024);
        reader.limits(limits);
        reader.decode()?
    };
    let img = apply_orientation(img, crate::media::orientation(src));
    let thumb = if img.width() > size || img.height() > size {
        img.resize(size, size, FilterType::Triangle)
    } else {
        img
    };
    if let Some(p) = dst.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = dst.with_extension("tmp");
    {
        let mut out = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        let rgb = DynamicImage::ImageRgb8(thumb.to_rgb8());
        let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80);
        rgb.write_with_encoder(enc)?;
    }
    std::fs::rename(&tmp, dst)?;
    let _ = ImageFormat::Jpeg;
    Ok(())
}

fn find_ffmpeg() -> Option<PathBuf> {
    let candidates = [
        "/var/packages/ffmpeg7/target/bin/ffmpeg",
        "/var/packages/ffmpeg6/target/bin/ffmpeg",
        "/var/packages/ffmpeg/target/bin/ffmpeg",
        "/usr/bin/ffmpeg",
        "/bin/ffmpeg",
        "/usr/local/bin/ffmpeg",
    ];
    for c in candidates {
        if Path::new(c).is_file() {
            return Some(PathBuf::from(c));
        }
    }
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for name in ["ffmpeg", "ffmpeg.exe"] {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

async fn ffmpeg_thumb(ff: &Path, src: &Path, dst: &Path, size: u32, video: bool) -> bool {
    if let Some(p) = dst.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let tmp = dst.with_extension("tmp.jpg");
    let mut cmd = tokio::process::Command::new(ff);
    cmd.arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-nostdin")
        .arg("-threads")
        .arg("1");
    if video {
        cmd.arg("-ss").arg("1");
    }
    cmd.arg("-i")
        .arg(src)
        .arg("-frames:v")
        .arg("1")
        .arg("-vf")
        .arg(format!("scale='min({size},iw)':-2"))
        .arg("-q:v")
        .arg("5")
        .arg("-y")
        .arg(&tmp)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    let ok = match cmd.spawn() {
        Ok(mut child) => {
            matches!(tokio::time::timeout(Duration::from_secs(30), child.wait()).await, Ok(Ok(s)) if s.success())
        }
        Err(_) => false,
    };
    if ok && tmp.is_file() {
        return std::fs::rename(&tmp, dst).is_ok();
    }
    // Short videos: retry on the first frame.
    let _ = std::fs::remove_file(&tmp);
    if video {
        let mut cmd = tokio::process::Command::new(ff);
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-threads",
            "1",
            "-i",
        ])
        .arg(src)
        .args(["-frames:v", "1", "-vf"])
        .arg(format!("scale='min({size},iw)':-2"))
        .args(["-q:v", "5", "-y"])
        .arg(&tmp)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
        if let Ok(mut child) = cmd.spawn()
            && matches!(tokio::time::timeout(Duration::from_secs(30), child.wait()).await, Ok(Ok(s)) if s.success())
            && tmp.is_file()
        {
            return std::fs::rename(&tmp, dst).is_ok();
        }
        let _ = std::fs::remove_file(&tmp);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn generates_and_caches_png_and_jpeg() {
        let d = tempfile::tempdir().unwrap();
        let png = d.path().join("a.png");
        image::RgbImage::from_fn(1000, 600, |x, y| {
            image::Rgb([(x % 255) as u8, (y % 255) as u8, 80])
        })
        .save(&png)
        .unwrap();
        let jpg = d.path().join("b.jpg");
        image::RgbImage::from_fn(2000, 1000, |x, _| image::Rgb([(x % 255) as u8, 10, 200]))
            .save(&jpg)
            .unwrap();
        let t = Thumbs::new(d.path().join("cache"), 1);
        for src in [&png, &jpg] {
            let p = t.get(src, SIZE_SMALL).await.expect("thumb");
            let img = image::open(&p).unwrap();
            assert!(img.width() <= SIZE_SMALL && img.height() <= SIZE_SMALL);
            assert_eq!(t.get(src, SIZE_SMALL).await.unwrap(), p);
        }
        assert!(t.cache_size() > 0);
        let (_, removed) = t.enforce_limit(1);
        assert!(removed >= 1);
        // originals untouched
        assert!(image::open(&jpg).unwrap().width() == 2000);
    }

    #[tokio::test]
    async fn unsupported_returns_none() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("x.jpg");
        std::fs::write(&f, b"garbage").unwrap();
        let t = Thumbs {
            dir: d.path().join("c"),
            sem: Arc::new(Semaphore::new(1)),
            ffmpeg: None,
        };
        assert!(t.get(&f, SIZE_SMALL).await.is_none());
    }
}
