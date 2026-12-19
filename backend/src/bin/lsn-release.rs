//! Release tooling: signing key generation, manifest generation and signing,
//! verification. Used by the GitHub Actions release workflow.
//!
//!   lsn-release keygen <private-key-file> <public-key-file>
//!   lsn-release manifest --version V --repo OWNER/REPO --dir DIST [--notes FILE] [--min-upgrade-from V] > manifest.json
//!   lsn-release sign <manifest.json> [--key-env LSN_UPDATE_SIGNING_KEY | --key-file F] > manifest.json.sig
//!   lsn-release verify <manifest.json> <manifest.json.sig> <public-key-file>
//!   lsn-release build-number <version>
//!   lsn-release platforms <arch> <dsm6|dsm7>

use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use localsendnas::updates::{Manifest, PackageEntry, build_number, verify_manifest};
use md5::Md5;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::STANDARD
}

fn die(msg: &str) -> ! {
    eprintln!("lsn-release: {msg}");
    std::process::exit(1)
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn hash_file(p: &Path) -> (String, String, u64) {
    use std::io::Read;
    let mut f = std::fs::File::open(p).unwrap_or_else(|e| die(&format!("{}: {e}", p.display())));
    let (mut s, mut m, mut n) = (Sha256::new(), Md5::new(), 0u64);
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let k = f.read(&mut buf).unwrap_or(0);
        if k == 0 {
            break;
        }
        s.update(&buf[..k]);
        m.update(&buf[..k]);
        n += k as u64;
    }
    (hex::encode(s.finalize()), hex::encode(m.finalize()), n)
}

/// SPK file names: LocalSendNAS-<arch>-<version>-<dsm>.spk
fn parse_spk_name(name: &str, version: &str) -> Option<(String, String)> {
    let rest = name.strip_prefix("LocalSendNAS-")?.strip_suffix(".spk")?;
    let (arch, rest) = rest.split_once('-')?;
    let dsm = rest.strip_prefix(version)?.strip_prefix('-')?;
    Some((arch.to_string(), dsm.to_string()))
}

fn platforms_for(arch: &str, dsm: &str) -> Vec<String> {
    let list: &[&str] = match (arch, dsm) {
        ("armv7", "dsm7") => &["alpine", "alpine4k", "armada375", "armada38x", "monaco"],
        ("armv7", _) => &[
            "alpine",
            "alpine4k",
            "armada370",
            "armada375",
            "armada38x",
            "armadaxp",
            "comcerto2k",
            "monaco",
        ],
        ("aarch64", _) => &["armada37xx", "rtd1296", "rtd1619", "rtd1619b"],
        _ => &["x86_64"],
    };
    list.iter().map(|s| s.to_string()).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("keygen") => {
            let (Some(priv_f), Some(pub_f)) = (args.get(1), args.get(2)) else {
                die("keygen <private> <public>")
            };
            if Path::new(priv_f).exists() {
                die("le fichier de clé privée existe déjà : refus d'écraser");
            }
            let sk = SigningKey::generate(&mut rand::rngs::OsRng);
            std::fs::write(priv_f, b64().encode(sk.to_bytes()))
                .unwrap_or_else(|e| die(&e.to_string()));
            std::fs::write(pub_f, b64().encode(sk.verifying_key().to_bytes()) + "\n")
                .unwrap_or_else(|e| die(&e.to_string()));
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(priv_f, std::fs::Permissions::from_mode(0o600));
            }
            eprintln!(
                "Clé privée : {priv_f} (à stocker dans le secret GitHub LSN_UPDATE_SIGNING_KEY, jamais dans le dépôt)"
            );
            eprintln!("Clé publique : {pub_f}");
        }
        Some("manifest") => {
            let version = arg(&args, "--version").unwrap_or_else(|| die("--version requis"));
            let v = semver::Version::parse(version.trim_start_matches('v'))
                .unwrap_or_else(|_| die("version semver invalide"));
            let version = v.to_string();
            let repo = arg(&args, "--repo").unwrap_or_else(|| die("--repo requis"));
            let dir = PathBuf::from(arg(&args, "--dir").unwrap_or_else(|| die("--dir requis")));
            let notes = arg(&args, "--notes")
                .map(|f| std::fs::read_to_string(f).unwrap_or_default())
                .unwrap_or_default();
            let build = build_number(&v);
            let mut packages = Vec::new();
            let mut entries: Vec<_> = std::fs::read_dir(&dir)
                .unwrap_or_else(|e| die(&e.to_string()))
                .flatten()
                .collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let name = e.file_name().to_string_lossy().to_string();
                let Some((arch, dsm)) = parse_spk_name(&name, &version) else {
                    continue;
                };
                let (sha256, md5, size) = hash_file(&e.path());
                let (os_min, os_max) = if dsm == "dsm7" {
                    ("7.0-40000".to_string(), None)
                } else {
                    ("6.2-23739".to_string(), Some("7.0-40000".to_string()))
                };
                packages.push(PackageEntry {
                    platforms: platforms_for(&arch, &dsm),
                    arch,
                    dsm,
                    os_min_ver: os_min,
                    os_max_ver: os_max,
                    url: format!("https://github.com/{repo}/releases/download/v{version}/{name}"),
                    file: name,
                    size,
                    sha256,
                    md5,
                    build,
                });
            }
            if packages.is_empty() {
                die("aucun fichier SPK trouvé");
            }
            let m = Manifest {
                schema: 1,
                name: "LocalSendNAS".into(),
                channel: if v.pre.is_empty() {
                    "stable".into()
                } else {
                    "beta".into()
                },
                version,
                published_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                min_upgrade_from: arg(&args, "--min-upgrade-from"),
                notes,
                packages,
            };
            println!("{}", serde_json::to_string_pretty(&m).unwrap());
        }
        Some("sign") => {
            let file = args.get(1).unwrap_or_else(|| die("sign <manifest.json>"));
            let key = if let Some(f) = arg(&args, "--key-file") {
                std::fs::read_to_string(f).unwrap_or_else(|e| die(&e.to_string()))
            } else {
                let var =
                    arg(&args, "--key-env").unwrap_or_else(|| "LSN_UPDATE_SIGNING_KEY".into());
                std::env::var(&var).unwrap_or_else(|_| die(&format!("variable {var} absente")))
            };
            let raw = b64()
                .decode(key.trim())
                .unwrap_or_else(|_| die("clé privée illisible"));
            let raw: [u8; 32] = raw
                .try_into()
                .unwrap_or_else(|_| die("clé privée invalide"));
            let sk = SigningKey::from_bytes(&raw);
            let data = std::fs::read(file).unwrap_or_else(|e| die(&e.to_string()));
            println!("{}", b64().encode(sk.sign(&data).to_bytes()));
        }
        Some("verify") => {
            let (Some(m), Some(s), Some(k)) = (args.get(1), args.get(2), args.get(3)) else {
                die("verify <manifest> <sig> <pubkey>")
            };
            let data = std::fs::read(m).unwrap_or_else(|e| die(&e.to_string()));
            let sig = std::fs::read_to_string(s).unwrap_or_else(|e| die(&e.to_string()));
            let key = std::fs::read_to_string(k).unwrap_or_else(|e| die(&e.to_string()));
            match verify_manifest(&data, &sig, &key) {
                Ok(man) => {
                    for p in &man.packages {
                        let path = Path::new(m)
                            .parent()
                            .unwrap_or(Path::new("."))
                            .join(&p.file);
                        if path.exists() {
                            let (sha, _, size) = hash_file(&path);
                            if sha != p.sha256 || size != p.size {
                                die(&format!("empreinte invalide pour {}", p.file));
                            }
                        }
                    }
                    println!("OK {} ({} paquets)", man.version, man.packages.len());
                }
                Err(e) => die(&e.to_string()),
            }
        }
        Some("build-number") => {
            let v = args.get(1).unwrap_or_else(|| die("build-number <version>"));
            let v = semver::Version::parse(v.trim_start_matches('v'))
                .unwrap_or_else(|_| die("version invalide"));
            println!("{}", build_number(&v));
        }
        Some("platforms") => {
            let (Some(arch), Some(dsm)) = (args.get(1), args.get(2)) else {
                die("platforms <armv7|aarch64|x86_64> <dsm6|dsm7>")
            };
            println!("{}", platforms_for(arch, dsm).join(" "));
        }
        _ => {
            eprintln!("usage: lsn-release keygen|manifest|sign|verify|build-number|platforms ...");
            std::process::exit(2);
        }
    }
}
