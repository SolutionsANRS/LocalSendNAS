//! Signed updates from the GitHub Releases of the configured repository.
//!
//! Each release carries `manifest.json` and `manifest.json.sig` (Ed25519
//! signature, base64, over the exact manifest bytes). The public key is
//! embedded at build time; the private key only lives in the release
//! environment (GitHub Actions secret).
//!
//! DSM does not allow a package running under its own unprivileged account
//! to install packages. LocalSendNAS therefore downloads and verifies the SPK,
//! then exposes it through a local *Package Center source* (`/pkgsrc`): DSM's
//! Package Center installs it with its own privileges (manually or with its
//! automatic update setting). DSM protections are never bypassed.

use crate::config::{UpdateChannel, UpdateMode, VERSION};
use crate::state::App;
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};
use futures_util::StreamExt;
use md5::Md5;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub schema: u32,
    pub name: String,
    pub version: String,
    pub channel: String,
    pub published_at: String,
    /// Installed versions older than this must first install an intermediate release.
    #[serde(default)]
    pub min_upgrade_from: Option<String>,
    #[serde(default)]
    pub notes: String,
    pub packages: Vec<PackageEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageEntry {
    /// armv7, aarch64, x86_64
    pub arch: String,
    /// dsm7 or dsm6
    pub dsm: String,
    pub os_min_ver: String,
    #[serde(default)]
    pub os_max_ver: Option<String>,
    pub file: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
    pub md5: String,
    pub build: u64,
    #[serde(default)]
    pub platforms: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Available {
    pub version: String,
    pub channel: String,
    pub published_at: String,
    pub notes: String,
    pub release_url: String,
    pub package: Option<PackageEntry>,
    pub compatible: bool,
    pub incompatibility: Option<String>,
    #[serde(skip)]
    pub asset_api_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Staged {
    pub version: String,
    pub file: String,
    pub size: u64,
    pub sha256: String,
    pub md5: String,
    pub build: u64,
    pub notes: String,
    #[serde(skip)]
    pub path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct UpdateStatus {
    pub checking: bool,
    pub last_check: Option<String>,
    pub error: Option<String>,
    pub available: Option<Available>,
    pub up_to_date: bool,
    pub downloading: bool,
    pub download_total: u64,
    pub download_done: u64,
    pub staged: Option<Staged>,
    pub result: Option<String>,
}

#[derive(Default)]
pub struct Updater {
    pub status: Mutex<UpdateStatus>,
    lock: tokio::sync::Mutex<()>,
}

// ---------------------------------------------------------------- versions

/// Synology build number derived from a semantic version. Monotonic:
/// 1.1.0-beta.1 < 1.1.0-rc.1 < 1.1.0 < 1.1.1.
pub fn build_number(v: &semver::Version) -> u64 {
    let pre_rank = if v.pre.is_empty() {
        99
    } else {
        let s = v.pre.as_str();
        let n: u64 = s
            .rsplit('.')
            .next()
            .and_then(|x| x.parse().ok())
            .unwrap_or(0)
            .min(19);
        if s.starts_with("alpha") {
            n
        } else if s.starts_with("beta") {
            20 + n
        } else if s.starts_with("rc") {
            60 + n
        } else {
            40 + n
        }
    };
    v.major * 1_000_000 + v.minor.min(99) * 10_000 + v.patch.min(99) * 100 + pre_rank
}

/// "7.1.1-42962" or "7.0-40000" -> (major, minor, build)
pub fn parse_dsm(v: &str) -> (u32, u32, u32) {
    let (ver, build) = v.split_once('-').unwrap_or((v, "0"));
    let mut it = ver.split('.');
    let major = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    let minor = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    (major, minor, build.parse().unwrap_or(0))
}

fn dsm_ge(a: (u32, u32, u32), b: (u32, u32, u32)) -> bool {
    (a.0, a.1, a.2) >= (b.0, b.1, b.2)
}

pub fn verify_manifest(manifest: &[u8], sig_b64: &str, pubkey_b64: &str) -> Result<Manifest> {
    let pk = base64::engine::general_purpose::STANDARD
        .decode(pubkey_b64.trim())
        .context("clÃ© publique de mise Ã  jour absente ou invalide")?;
    let pk: [u8; 32] = pk
        .try_into()
        .map_err(|_| anyhow!("clÃ© publique invalide"))?;
    let key = VerifyingKey::from_bytes(&pk)?;
    let sig = base64::engine::general_purpose::STANDARD
        .decode(sig_b64.trim())
        .context("signature illisible")?;
    let sig = Signature::from_slice(&sig).map_err(|_| anyhow!("signature invalide"))?;
    key.verify_strict(manifest, &sig)
        .map_err(|_| anyhow!("signature du manifeste invalide"))?;
    let m: Manifest = serde_json::from_slice(manifest).context("manifeste illisible")?;
    if m.schema != 1 || m.name != "LocalSendNAS" {
        bail!("manifeste non reconnu");
    }
    semver::Version::parse(&m.version).context("version du manifeste invalide")?;
    Ok(m)
}

pub struct Target<'a> {
    pub arch: &'a str,
    pub dsm_major: u32,
    pub dsm_version: &'a str,
}

/// Select the package for this NAS, or explain why none is compatible.
pub fn select_package(m: &Manifest, t: &Target) -> Result<PackageEntry, String> {
    let dsm = if t.dsm_major >= 7 { "dsm7" } else { "dsm6" };
    let dv = parse_dsm(t.dsm_version);
    let candidates: Vec<&PackageEntry> = m
        .packages
        .iter()
        .filter(|p| p.arch == t.arch && p.dsm == dsm)
        .collect();
    if candidates.is_empty() {
        return Err(format!(
            "aucun paquet pour l'architecture {} / {}",
            t.arch,
            dsm.to_uppercase()
        ));
    }
    for p in candidates {
        if !t.dsm_version.is_empty() {
            if !dsm_ge(dv, parse_dsm(&p.os_min_ver)) {
                continue;
            }
            if let Some(max) = &p.os_max_ver
                && dsm_ge(dv, parse_dsm(max))
            {
                continue;
            }
        }
        return Ok(p.clone());
    }
    Err(format!(
        "version de DSM {} non prise en charge par ce paquet",
        t.dsm_version
    ))
}

/// Decide whether `m` may replace the installed version.
pub fn check_upgrade(
    installed: &str,
    m: &Manifest,
    channel: UpdateChannel,
    allow_downgrade: bool,
) -> Result<std::cmp::Ordering, String> {
    let cur = semver::Version::parse(installed).map_err(|e| e.to_string())?;
    let new = semver::Version::parse(&m.version).map_err(|e| e.to_string())?;
    if channel == UpdateChannel::Stable && (!new.pre.is_empty() || m.channel != "stable") {
        return Err("prÃ©version refusÃ©e sur le canal Stable".into());
    }
    if let Some(min) = &m.min_upgrade_from
        && let Ok(min) = semver::Version::parse(min)
        && cur < min
    {
        return Err(format!(
            "la version installÃ©e est trop ancienne : installez d'abord la version {min}"
        ));
    }
    let ord = new.cmp(&cur);
    if ord == std::cmp::Ordering::Less && !allow_downgrade {
        return Err("rÃ©trogradation non autorisÃ©e".into());
    }
    Ok(ord)
}

// ---------------------------------------------------------------- GitHub

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    html_url: String,
    published_at: Option<String>,
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    url: String,
    size: u64,
}

fn http_client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .use_rustls_tls()
        .user_agent(format!("LocalSendNAS/{VERSION}"))
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(60 * 30))
        .build()?)
}

async fn fetch_asset(
    client: &reqwest::Client,
    url: &str,
    token: &str,
    max: u64,
) -> Result<Vec<u8>> {
    let mut req = client.get(url).header("Accept", "application/octet-stream");
    if !token.is_empty() {
        req = req.bearer_auth(token);
    }
    let resp = req.send().await?.error_for_status()?;
    let mut out = Vec::new();
    let mut s = resp.bytes_stream();
    while let Some(c) = s.next().await {
        let c = c?;
        out.extend_from_slice(&c);
        if out.len() as u64 > max {
            bail!("fichier trop volumineux");
        }
    }
    Ok(out)
}

impl Updater {
    pub fn snapshot(&self) -> UpdateStatus {
        self.status.lock().clone()
    }

    pub async fn check(&self, app: &App) -> Result<UpdateStatus> {
        let _g = self
            .lock
            .try_lock()
            .map_err(|_| anyhow!("une opÃ©ration de mise Ã  jour est dÃ©jÃ  en cours"))?;
        self.status.lock().checking = true;
        let r = self.check_inner(app).await;
        let mut st = self.status.lock();
        st.checking = false;
        st.last_check = Some(crate::db::now_iso());
        match &r {
            Ok(_) => st.error = None,
            Err(e) => st.error = Some(e.to_string()),
        }
        let snap = st.clone();
        drop(st);
        app.events.emit("update", json!(snap));
        r.map(|_| snap)
    }

    async fn check_inner(&self, app: &App) -> Result<()> {
        let s = app.settings.read().clone();
        if s.update_repo.is_empty() {
            bail!("aucun dÃ©pÃ´t GitHub configurÃ© (ParamÃ¨tres > Mises Ã  jour)");
        }
        if crate::config::update_public_key().is_empty() {
            bail!(
                "cette version n'intÃ¨gre pas de clÃ© publique de mise Ã  jour (compilation locale) : la vÃ©rification des signatures est impossible"
            );
        }
        let client = http_client()?;
        let url = format!(
            "https://api.github.com/repos/{}/releases?per_page=30",
            s.update_repo
        );
        let mut req = client
            .get(&url)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if !s.github_token.is_empty() {
            req = req.bearer_auth(&s.github_token);
        }
        let resp = req.send().await.context("GitHub injoignable")?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            bail!(
                "dÃ©pÃ´t {} introuvable (dÃ©pÃ´t privÃ© : configurez un jeton en lecture seule)",
                s.update_repo
            );
        }
        let releases: Vec<GhRelease> = resp.error_for_status()?.json().await?;
        let mut best: Option<(semver::Version, GhRelease)> = None;
        for r in releases {
            if r.draft {
                continue;
            }
            let Ok(v) = semver::Version::parse(r.tag_name.trim_start_matches('v')) else {
                continue;
            };
            if s.update_channel == UpdateChannel::Stable && (r.prerelease || !v.pre.is_empty()) {
                continue;
            }
            if !r.assets.iter().any(|a| a.name == "manifest.json") {
                continue;
            }
            if best.as_ref().is_none_or(|(bv, _)| v > *bv) {
                best = Some((v, r));
            }
        }
        let Some((tag_version, rel)) = best else {
            let mut st = self.status.lock();
            st.available = None;
            st.up_to_date = true;
            return Ok(());
        };
        let man_asset = rel
            .assets
            .iter()
            .find(|a| a.name == "manifest.json")
            .ok_or_else(|| anyhow!("manifeste absent"))?;
        let sig_asset = rel
            .assets
            .iter()
            .find(|a| a.name == "manifest.json.sig")
            .ok_or_else(|| anyhow!("version {} non signÃ©e : refusÃ©e", tag_version))?;
        let man = fetch_asset(&client, &man_asset.url, &s.github_token, 1024 * 1024).await?;
        let sig = fetch_asset(&client, &sig_asset.url, &s.github_token, 4096).await?;
        let manifest = verify_manifest(
            &man,
            &String::from_utf8_lossy(&sig),
            crate::config::update_public_key(),
        )?;
        if semver::Version::parse(&manifest.version)? != tag_version {
            bail!("le manifeste ne correspond pas Ã  la version publiÃ©e");
        }
        // Anti-replay: never accept a manifest older than one already seen.
        if let Ok(Some(seen)) = app.db.get_setting("highest_manifest_version")
            && let (Ok(seen), Ok(cur)) = (
                semver::Version::parse(&seen),
                semver::Version::parse(&manifest.version),
            )
            && cur < seen
            && !s.allow_downgrade
        {
            bail!("manifeste plus ancien ({cur}) que le dernier vÃ©rifiÃ© ({seen}) : refusÃ©");
        }
        let _ = app
            .db
            .set_setting("highest_manifest_version", &manifest.version);

        let order = check_upgrade(VERSION, &manifest, s.update_channel, s.allow_downgrade);
        let target = Target {
            arch: crate::config::build_arch(),
            dsm_major: app.system.dsm_major,
            dsm_version: &app.system.dsm_version,
        };
        let selected = select_package(&manifest, &target);
        let (package, compatible, incompat) = match (&order, selected) {
            (Err(e), sel) => (sel.ok(), false, Some(e.clone())),
            (Ok(_), Ok(p)) => (Some(p), true, None),
            (Ok(_), Err(e)) => (None, false, Some(e)),
        };
        let asset_api_url = package
            .as_ref()
            .and_then(|p| rel.assets.iter().find(|a| a.name == p.file))
            .map(|a| {
                let _ = a.size;
                a.url.clone()
            });
        let newer = matches!(order, Ok(std::cmp::Ordering::Greater));
        let mut st = self.status.lock();
        st.up_to_date = matches!(order, Ok(std::cmp::Ordering::Equal));
        st.available = if newer
            || (!st.up_to_date && order.is_err())
            || matches!(order, Ok(std::cmp::Ordering::Less))
        {
            Some(Available {
                version: manifest.version.clone(),
                channel: manifest.channel.clone(),
                published_at: manifest.published_at.clone(),
                notes: manifest.notes.clone(),
                release_url: rel.html_url.clone(),
                package,
                compatible,
                incompatibility: incompat,
                asset_api_url,
            })
        } else {
            None
        };
        if let Some(p) = &rel.published_at {
            tracing::debug!("latest release published {p}");
        }
        Ok(())
    }

    pub async fn download(&self, app: &App) -> Result<Staged> {
        let _g = self
            .lock
            .try_lock()
            .map_err(|_| anyhow!("une opÃ©ration de mise Ã  jour est dÃ©jÃ  en cours"))?;
        let avail = self
            .status
            .lock()
            .available
            .clone()
            .ok_or_else(|| anyhow!("aucune mise Ã  jour disponible"))?;
        if !avail.compatible {
            bail!(
                avail
                    .incompatibility
                    .unwrap_or_else(|| "mise Ã  jour incompatible".into())
            );
        }
        let pkg = avail
            .package
            .clone()
            .ok_or_else(|| anyhow!("aucun paquet compatible"))?;
        if pkg.file.contains(['/', '\\']) || !pkg.file.ends_with(".spk") {
            bail!("nom de paquet invalide");
        }
        let dir = app.paths.updates.clone();
        tokio::fs::create_dir_all(&dir).await?;
        let free = fs4::available_space(&dir).unwrap_or(u64::MAX);
        if pkg.size.saturating_mul(2) + 64 * 1024 * 1024 > free {
            bail!("espace disque insuffisant pour tÃ©lÃ©charger la mise Ã  jour");
        }
        let token = app.settings.read().github_token.clone();
        let client = http_client()?;
        let url = avail
            .asset_api_url
            .clone()
            .unwrap_or_else(|| pkg.url.clone());
        let mut req = client
            .get(&url)
            .header("Accept", "application/octet-stream");
        if !token.is_empty() && url.starts_with("https://api.github.com/") {
            req = req.bearer_auth(&token);
        }
        {
            let mut st = self.status.lock();
            st.downloading = true;
            st.download_done = 0;
            st.download_total = pkg.size;
            st.result = None;
        }
        let part = dir.join(format!("{}.part", pkg.file));
        let res: Result<(String, String, u64)> = async {
            let resp = req.send().await?.error_for_status()?;
            let mut f = tokio::fs::File::create(&part).await?;
            let mut sha = Sha256::new();
            let mut md5 = Md5::new();
            let mut n: u64 = 0;
            let mut s = resp.bytes_stream();
            let mut last = std::time::Instant::now();
            while let Some(c) = s.next().await {
                let c = c?;
                n += c.len() as u64;
                if n > pkg.size {
                    bail!("taille du paquet incorrecte");
                }
                sha.update(&c);
                md5.update(&c);
                f.write_all(&c).await?;
                if last.elapsed() > Duration::from_millis(400) {
                    last = std::time::Instant::now();
                    self.status.lock().download_done = n;
                    app.events
                        .emit("update_progress", json!({"done": n, "total": pkg.size}));
                }
            }
            f.flush().await?;
            f.sync_all().await?;
            Ok((hex::encode(sha.finalize()), hex::encode(md5.finalize()), n))
        }
        .await;
        self.status.lock().downloading = false;
        let (sha, md5, n) = match res {
            Ok(v) => v,
            Err(e) => {
                let _ = tokio::fs::remove_file(&part).await;
                self.status.lock().error = Some(e.to_string());
                return Err(e);
            }
        };
        if n != pkg.size || !sha.eq_ignore_ascii_case(&pkg.sha256) {
            let _ = tokio::fs::remove_file(&part).await;
            let msg =
                "paquet corrompu : empreinte SHA-256 invalide, mise Ã  jour refusÃ©e".to_string();
            self.status.lock().error = Some(msg.clone());
            bail!(msg);
        }
        // Keep only this package.
        if let Ok(mut rd) = tokio::fs::read_dir(&dir).await {
            while let Ok(Some(e)) = rd.next_entry().await {
                let p = e.path();
                if p != part && p.extension().is_some_and(|x| x == "spk") {
                    let _ = tokio::fs::remove_file(p).await;
                }
            }
        }
        let final_path = dir.join(&pkg.file);
        tokio::fs::rename(&part, &final_path).await?;
        let staged = Staged {
            version: avail.version.clone(),
            file: pkg.file.clone(),
            size: n,
            sha256: sha,
            md5,
            build: pkg.build,
            notes: avail.notes.clone(),
            path: final_path,
        };
        {
            let mut st = self.status.lock();
            st.staged = Some(staged.clone());
            st.download_done = n;
            st.error = None;
        }
        app.events.emit("update", json!(self.snapshot()));
        Ok(staged)
    }

    /// Restore the staged package after a restart (file still present and valid).
    pub fn restore_staged(&self, app: &App) {
        let Ok(Some(raw)) = app.db.get_setting("staged_update") else {
            return;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
            return;
        };
        let file = v["file"].as_str().unwrap_or("").to_string();
        let path = app.paths.updates.join(&file);
        let version = v["version"].as_str().unwrap_or("").to_string();
        let newer = matches!((semver::Version::parse(&version), semver::Version::parse(VERSION)), (Ok(a), Ok(b)) if a > b);
        if !newer || !path.is_file() || file.contains(['/', '\\']) {
            let _ = std::fs::remove_file(&path);
            return;
        }
        let Ok(sha) = crate::transfers::sha256_file(&path) else {
            return;
        };
        if !sha.eq_ignore_ascii_case(v["sha256"].as_str().unwrap_or("")) {
            return;
        }
        self.status.lock().staged = Some(Staged {
            version,
            file,
            size: v["size"].as_u64().unwrap_or(0),
            sha256: sha,
            md5: v["md5"].as_str().unwrap_or("").to_string(),
            build: v["build"].as_u64().unwrap_or(0),
            notes: v["notes"].as_str().unwrap_or("").to_string(),
            path,
        });
    }

    /// Prepare installation: pre-checks, backups, maintenance mode, then hand
    /// over to DSM Package Center through the local package source.
    pub async fn prepare_install(&self, app: &App) -> Result<serde_json::Value> {
        let staged = self
            .status
            .lock()
            .staged
            .clone()
            .ok_or_else(|| anyhow!("aucun paquet tÃ©lÃ©chargÃ© et vÃ©rifiÃ©"))?;
        // Re-verify integrity right before installation.
        let p = staged.path.clone();
        let sha = tokio::task::spawn_blocking(move || crate::transfers::sha256_file(&p)).await??;
        if !sha.eq_ignore_ascii_case(&staged.sha256) {
            self.status.lock().staged = None;
            bail!(
                "le paquet tÃ©lÃ©chargÃ© a Ã©tÃ© modifiÃ© : supprimÃ©, tÃ©lÃ©chargez-le Ã  nouveau"
            );
        }
        if app.transfers.active_count() > 0 || app.transfers.pending_count() > 0 {
            bail!("des transferts sont en cours : rÃ©essayez lorsqu'ils seront terminÃ©s");
        }
        let free = fs4::available_space(&app.paths.data).unwrap_or(u64::MAX);
        if free < staged.size * 3 + 100 * 1024 * 1024 {
            bail!("espace disque insuffisant pour installer la mise Ã  jour");
        }
        app.set_maintenance(true);
        let backup =
            match crate::backup::create(app, &format!("avant-mise-a-jour-{}", staged.version)) {
                Ok(b) => b,
                Err(e) => {
                    app.set_maintenance(false);
                    bail!("sauvegarde impossible, mise Ã  jour annulÃ©e : {e}");
                }
            };
        let _ = app.db.set_setting(
            "staged_update",
            &json!({"file": staged.file, "version": staged.version, "sha256": staged.sha256, "md5": staged.md5, "size": staged.size, "build": staged.build, "notes": staged.notes}).to_string(),
        );
        let msg = format!(
            "Paquet {} vÃ©rifiÃ©. Sauvegarde : {}. Installez-le depuis le Centre de paquets DSM (source LocalSendNAS) ; les nouveaux transferts sont suspendus pendant 30 minutes au maximum.",
            staged.version,
            backup
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        );
        self.status.lock().result = Some(msg.clone());
        app.events.emit("update", json!(self.snapshot()));
        Ok(json!({
            "message": msg,
            "backup": backup.file_name().map(|n| n.to_string_lossy().to_string()),
            "package_source_path": "/pkgsrc",
            "download_path": "/api/updates/package",
        }))
    }
}

/// Background scheduler for automatic checks.
pub async fn scheduler(app: App) {
    tokio::time::sleep(Duration::from_secs(90)).await;
    loop {
        let (mode, hours) = {
            let s = app.settings.read();
            (s.update_mode, s.update_check_hours)
        };
        if mode != UpdateMode::Manual && !app.settings.read().update_repo.is_empty() {
            match app.updates.check(&app).await {
                Ok(st) => {
                    if let Some(a) = st.available.as_ref().filter(|a| a.compatible) {
                        app.events
                            .emit("update_available", json!({"version": a.version}));
                        let already = st.staged.as_ref().is_some_and(|s| s.version == a.version);
                        if mode == UpdateMode::Auto && !already {
                            if let Err(e) = app.updates.download(&app).await {
                                app.events.problem(
                                    "warn",
                                    format!(
                                        "TÃ©lÃ©chargement automatique de la mise Ã  jour : {e}"
                                    ),
                                );
                            } else if let Some(s) = app.updates.snapshot().staged {
                                let _ = app.db.set_setting(
                                    "staged_update",
                                    &json!({"file": s.file, "version": s.version, "sha256": s.sha256, "md5": s.md5, "size": s.size, "build": s.build, "notes": s.notes}).to_string(),
                                );
                            }
                        }
                    }
                }
                Err(e) => tracing::warn!("update check failed: {e}"),
            }
        }
        tokio::time::sleep(Duration::from_secs(hours.max(1) * 3600)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn manifest(version: &str, channel: &str) -> Manifest {
        Manifest {
            schema: 1,
            name: "LocalSendNAS".into(),
            version: version.into(),
            channel: channel.into(),
            published_at: "2026-12-19T00:00:00Z".into(),
            min_upgrade_from: Some("0.9.0".into()),
            notes: "notes".into(),
            packages: vec![
                PackageEntry {
                    arch: "armv7".into(),
                    dsm: "dsm7".into(),
                    os_min_ver: "7.0-40000".into(),
                    os_max_ver: None,
                    file: "a.spk".into(),
                    url: "u".into(),
                    size: 1,
                    sha256: "x".into(),
                    md5: "y".into(),
                    build: 1,
                    platforms: vec![],
                },
                PackageEntry {
                    arch: "armv7".into(),
                    dsm: "dsm6".into(),
                    os_min_ver: "6.2-23739".into(),
                    os_max_ver: Some("7.0-40000".into()),
                    file: "b.spk".into(),
                    url: "u".into(),
                    size: 1,
                    sha256: "x".into(),
                    md5: "y".into(),
                    build: 1,
                    platforms: vec![],
                },
            ],
        }
    }

    #[test]
    fn signature_verification() {
        let sk = SigningKey::generate(&mut rand::rngs::OsRng);
        let pk = base64::engine::general_purpose::STANDARD.encode(sk.verifying_key().to_bytes());
        let bytes = serde_json::to_vec(&manifest("1.1.0", "stable")).unwrap();
        let sig = base64::engine::general_purpose::STANDARD.encode(sk.sign(&bytes).to_bytes());
        assert!(verify_manifest(&bytes, &sig, &pk).is_ok());
        // tampered manifest
        let mut bad = bytes.clone();
        let i = bad.iter().position(|b| *b == b'1').unwrap();
        bad[i] = b'9';
        assert!(verify_manifest(&bad, &sig, &pk).is_err());
        // other key
        let other = SigningKey::generate(&mut rand::rngs::OsRng);
        let pk2 =
            base64::engine::general_purpose::STANDARD.encode(other.verifying_key().to_bytes());
        assert!(verify_manifest(&bytes, &sig, &pk2).is_err());
        // garbage signature / missing key
        assert!(verify_manifest(&bytes, "AAAA", &pk).is_err());
        assert!(verify_manifest(&bytes, &sig, "").is_err());
    }

    #[test]
    fn upgrade_rules() {
        use std::cmp::Ordering::*;
        assert_eq!(
            check_upgrade(
                "1.0.0",
                &manifest("1.1.0", "stable"),
                UpdateChannel::Stable,
                false
            ),
            Ok(Greater)
        );
        assert!(
            check_upgrade(
                "1.0.0",
                &manifest("1.1.0-beta.1", "beta"),
                UpdateChannel::Stable,
                false
            )
            .is_err()
        );
        assert_eq!(
            check_upgrade(
                "1.0.0",
                &manifest("1.1.0-beta.1", "beta"),
                UpdateChannel::Beta,
                false
            ),
            Ok(Greater)
        );
        assert!(
            check_upgrade(
                "1.2.0",
                &manifest("1.1.0", "stable"),
                UpdateChannel::Stable,
                false
            )
            .is_err()
        );
        assert_eq!(
            check_upgrade(
                "1.2.0",
                &manifest("1.1.0", "stable"),
                UpdateChannel::Stable,
                true
            ),
            Ok(Less)
        );
        assert!(
            check_upgrade(
                "0.5.0",
                &manifest("1.1.0", "stable"),
                UpdateChannel::Stable,
                false
            )
            .is_err()
        );
        assert_eq!(
            check_upgrade(
                "1.1.0",
                &manifest("1.1.0", "stable"),
                UpdateChannel::Stable,
                false
            ),
            Ok(Equal)
        );
    }

    #[test]
    fn package_selection() {
        let m = manifest("1.1.0", "stable");
        let t = Target {
            arch: "armv7",
            dsm_major: 7,
            dsm_version: "7.1.1-42962",
        };
        assert_eq!(select_package(&m, &t).unwrap().file, "a.spk");
        let t = Target {
            arch: "armv7",
            dsm_major: 6,
            dsm_version: "6.2.4-25556",
        };
        assert_eq!(select_package(&m, &t).unwrap().file, "b.spk");
        let t = Target {
            arch: "aarch64",
            dsm_major: 7,
            dsm_version: "7.2-64570",
        };
        assert!(select_package(&m, &t).is_err());
        let t = Target {
            arch: "armv7",
            dsm_major: 6,
            dsm_version: "6.1-15047",
        };
        assert!(select_package(&m, &t).is_err());
    }

    #[test]
    fn build_numbers_are_monotonic() {
        let v = |s: &str| build_number(&semver::Version::parse(s).unwrap());
        assert!(v("1.0.0") < v("1.0.1"));
        assert!(v("1.0.1") < v("1.1.0-alpha.1"));
        assert!(v("1.1.0-alpha.1") < v("1.1.0-beta.1"));
        assert!(v("1.1.0-beta.1") < v("1.1.0-beta.2"));
        assert!(v("1.1.0-beta.2") < v("1.1.0-rc.1"));
        assert!(v("1.1.0-rc.1") < v("1.1.0"));
        assert!(v("1.1.0") < v("2.0.0"));
        assert_eq!(v("1.0.0"), 1_000_099);
    }

    #[test]
    fn dsm_versions() {
        assert_eq!(parse_dsm("7.1.1-42962"), (7, 1, 42962));
        assert_eq!(parse_dsm("7.0-40000"), (7, 0, 40000));
        assert!(dsm_ge(parse_dsm("7.1.1-42962"), parse_dsm("7.0-40000")));
    }
}
