//! Lightweight media metadata: EXIF (JPEG/HEIF/PNG/WebP/TIFF) and the
//! creation date of MP4/MOV videos. Files are read partially, never fully.

use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use serde_json::{Map, Value, json};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

fn ext(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn is_exif_container(path: &Path) -> bool {
    matches!(
        ext(path).as_str(),
        "jpg" | "jpeg" | "heic" | "heif" | "png" | "webp" | "tif" | "tiff" | "avif" | "dng"
    )
}

pub fn is_quicktime(path: &Path) -> bool {
    matches!(ext(path).as_str(), "mp4" | "mov" | "m4v" | "3gp")
}

fn read_exif(path: &Path) -> Option<exif::Exif> {
    let f = File::open(path).ok()?;
    let mut r = BufReader::with_capacity(64 * 1024, f);
    exif::Reader::new().read_from_container(&mut r).ok()
}

fn exif_datetime(e: &exif::Exif) -> Option<NaiveDateTime> {
    for tag in [
        exif::Tag::DateTimeOriginal,
        exif::Tag::DateTimeDigitized,
        exif::Tag::DateTime,
    ] {
        if let Some(f) = e.get_field(tag, exif::In::PRIMARY)
            && let exif::Value::Ascii(ref v) = f.value
            && let Some(first) = v.first()
            && let Ok(dt) = exif::DateTime::from_ascii(first)
            && let Some(d) =
                chrono::NaiveDate::from_ymd_opt(dt.year as i32, dt.month as u32, dt.day as u32)
            && let Some(t) = d.and_hms_opt(dt.hour as u32, dt.minute as u32, dt.second as u32)
        {
            return Some(t);
        }
    }
    None
}

/// Date the picture/video was taken, when available.
pub fn taken_date(path: &Path) -> Option<NaiveDateTime> {
    if is_exif_container(path) {
        return read_exif(path).and_then(|e| exif_datetime(&e));
    }
    if is_quicktime(path) {
        return quicktime_creation(path).map(|d| d.naive_utc());
    }
    None
}

/// EXIF orientation (1..=8), 1 when unknown.
pub fn orientation(path: &Path) -> u32 {
    read_exif(path)
        .and_then(|e| {
            e.get_field(exif::Tag::Orientation, exif::In::PRIMARY)
                .and_then(|f| f.value.get_uint(0))
        })
        .unwrap_or(1)
}

fn rational_to_f64(v: &exif::Value, i: usize) -> Option<f64> {
    match v {
        exif::Value::Rational(r) => r.get(i).map(|x| x.to_f64()),
        exif::Value::SRational(r) => r.get(i).map(|x| x.to_f64()),
        _ => None,
    }
}

fn gps_coord(e: &exif::Exif, tag: exif::Tag, ref_tag: exif::Tag) -> Option<f64> {
    let f = e.get_field(tag, exif::In::PRIMARY)?;
    let d = rational_to_f64(&f.value, 0)?;
    let m = rational_to_f64(&f.value, 1).unwrap_or(0.0);
    let s = rational_to_f64(&f.value, 2).unwrap_or(0.0);
    let mut v = d + m / 60.0 + s / 3600.0;
    if let Some(r) = e.get_field(ref_tag, exif::In::PRIMARY) {
        let txt = r.display_value().to_string();
        if txt.contains('S') || txt.contains('W') {
            v = -v;
        }
    }
    Some((v * 1e6).round() / 1e6)
}

/// Human readable metadata for the properties panel.
pub fn summary(path: &Path) -> Value {
    let mut out = Map::new();
    if is_exif_container(path) {
        if let Some(e) = read_exif(path) {
            if let Some(dt) = exif_datetime(&e) {
                out.insert(
                    "taken_at".into(),
                    json!(dt.format("%Y-%m-%dT%H:%M:%S").to_string()),
                );
            }
            let fields = [
                ("make", exif::Tag::Make),
                ("model", exif::Tag::Model),
                ("lens", exif::Tag::LensModel),
                ("exposure", exif::Tag::ExposureTime),
                ("aperture", exif::Tag::FNumber),
                ("iso", exif::Tag::PhotographicSensitivity),
                ("focal_length", exif::Tag::FocalLength),
                ("width", exif::Tag::PixelXDimension),
                ("height", exif::Tag::PixelYDimension),
                ("software", exif::Tag::Software),
            ];
            for (k, t) in fields {
                if let Some(f) = e.get_field(t, exif::In::PRIMARY) {
                    let s = f
                        .display_value()
                        .with_unit(&e)
                        .to_string()
                        .trim_matches('"')
                        .trim()
                        .to_string();
                    if !s.is_empty() {
                        out.insert(k.into(), json!(s));
                    }
                }
            }
            if let (Some(lat), Some(lon)) = (
                gps_coord(&e, exif::Tag::GPSLatitude, exif::Tag::GPSLatitudeRef),
                gps_coord(&e, exif::Tag::GPSLongitude, exif::Tag::GPSLongitudeRef),
            ) {
                out.insert("gps".into(), json!({"lat": lat, "lon": lon}));
            }
        }
    } else if is_quicktime(path)
        && let Some(d) = quicktime_creation(path)
    {
        out.insert(
            "taken_at".into(),
            json!(d.format("%Y-%m-%dT%H:%M:%SZ").to_string()),
        );
    }
    Value::Object(out)
}

/// Parse the `moov/mvhd` creation time of an ISO-BMFF (MP4/MOV) file.
pub fn quicktime_creation(path: &Path) -> Option<DateTime<Utc>> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let moov = find_box(&mut f, 0, len, b"moov")?;
    let mvhd = find_box(&mut f, moov.0, moov.1, b"mvhd")?;
    f.seek(SeekFrom::Start(mvhd.0)).ok()?;
    let mut hdr = [0u8; 4];
    f.read_exact(&mut hdr).ok()?;
    let secs = if hdr[0] == 1 {
        let mut b = [0u8; 8];
        f.read_exact(&mut b).ok()?;
        u64::from_be_bytes(b)
    } else {
        let mut b = [0u8; 4];
        f.read_exact(&mut b).ok()?;
        u32::from_be_bytes(b) as u64
    };
    // QuickTime epoch: 1904-01-01. 0 means "unknown".
    const OFFSET: i64 = 2_082_844_800;
    let unix = secs as i64 - OFFSET;
    if secs == 0 || unix < 0 {
        return None;
    }
    Utc.timestamp_opt(unix, 0).single()
}

/// Find a child box inside [start, end); returns (payload_start, payload_end).
fn find_box(f: &mut File, start: u64, end: u64, kind: &[u8; 4]) -> Option<(u64, u64)> {
    let mut pos = start;
    let mut guard = 0;
    while pos + 8 <= end && guard < 10_000 {
        guard += 1;
        f.seek(SeekFrom::Start(pos)).ok()?;
        let mut h = [0u8; 8];
        f.read_exact(&mut h).ok()?;
        let mut size = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        let mut header = 8;
        if size == 1 {
            let mut b = [0u8; 8];
            f.read_exact(&mut b).ok()?;
            size = u64::from_be_bytes(b);
            header = 16;
        } else if size == 0 {
            size = end - pos;
        }
        if size < header {
            return None;
        }
        if &h[4..8] == kind {
            return Some((pos + header, (pos + size).min(end)));
        }
        pos = pos.checked_add(size)?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parses_mvhd() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("v.mp4");
        let mut f = File::create(&p).unwrap();
        // ftyp
        f.write_all(&[0, 0, 0, 16]).unwrap();
        f.write_all(b"ftypisom\0\0\0\0").unwrap();
        // moov { mvhd v0 }
        let secs: u32 = (2_082_844_800u64 + 1_700_000_000u64) as u32;
        let mut mvhd = vec![0u8, 0, 0, 0];
        mvhd.extend_from_slice(&secs.to_be_bytes());
        mvhd.extend_from_slice(&[0u8; 8]);
        let mvhd_box_len = 8 + mvhd.len() as u32;
        f.write_all(&(8 + mvhd_box_len).to_be_bytes()).unwrap();
        f.write_all(b"moov").unwrap();
        f.write_all(&mvhd_box_len.to_be_bytes()).unwrap();
        f.write_all(b"mvhd").unwrap();
        f.write_all(&mvhd).unwrap();
        drop(f);
        let dt = quicktime_creation(&p).unwrap();
        assert_eq!(dt.timestamp(), 1_700_000_000);
        assert!(taken_date(&p).is_some());
    }

    #[test]
    fn garbage_is_ignored() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("x.jpg");
        std::fs::write(&p, b"not a jpeg").unwrap();
        assert!(taken_date(&p).is_none());
        assert_eq!(orientation(&p), 1);
        let p = d.path().join("x.mov");
        std::fs::write(&p, [0u8, 0, 0, 3, 1, 2]).unwrap();
        assert!(taken_date(&p).is_none());
    }
}
