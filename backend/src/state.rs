//! Shared application state.

use crate::config::{Paths, Settings};
use crate::db::Db;
use crate::events::Events;
use crate::transfers::TransferManager;
use parking_lot::{Mutex, RwLock};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct AppState {
    pub paths: Paths,
    pub db: Db,
    pub settings: RwLock<Settings>,
    pub events: Events,
    pub transfers: TransferManager,
    pub system: crate::system::SystemInfo,
    pub runtime: crate::runtime::Runtime,
    pub thumbs: crate::thumbs::Thumbs,
    pub updates: crate::updates::Updater,
    pub jobs: Arc<crate::jobs::Jobs>,
    pub auth: crate::web::auth::AuthState,
    /// One HEIC conversion at a time.
    pub heic: tokio::sync::Semaphore,
    pub started: Instant,
    pub demo: bool,
    maintenance: Mutex<Option<Instant>>,
}

pub type App = Arc<AppState>;

const MAINTENANCE_MAX: Duration = Duration::from_secs(30 * 60);

impl AppState {
    pub fn new(
        paths: Paths,
        db: Db,
        settings: Settings,
        system: crate::system::SystemInfo,
        demo: bool,
    ) -> App {
        let thumbs = crate::thumbs::Thumbs::new(paths.thumbs.clone(), settings.thumb_workers);
        Arc::new(Self {
            paths,
            db,
            settings: RwLock::new(settings),
            events: Events::new(),
            transfers: TransferManager::default(),
            system,
            runtime: crate::runtime::Runtime::default(),
            thumbs,
            updates: crate::updates::Updater::default(),
            jobs: Arc::new(crate::jobs::Jobs::default()),
            auth: crate::web::auth::AuthState::default(),
            heic: tokio::sync::Semaphore::new(1),
            started: Instant::now(),
            demo,
            maintenance: Mutex::new(None),
        })
    }

    pub fn save_settings(&self, s: Settings) -> anyhow::Result<()> {
        self.db.set_setting("app", &serde_json::to_string(&s)?)?;
        *self.settings.write() = s;
        Ok(())
    }

    /// Maintenance mode (update in progress): new transfers are refused.
    /// It expires automatically so the service never stays blocked.
    pub fn in_maintenance(&self) -> bool {
        let mut m = self.maintenance.lock();
        match *m {
            Some(t) if t.elapsed() < MAINTENANCE_MAX => true,
            Some(_) => {
                *m = None;
                false
            }
            None => false,
        }
    }

    pub fn set_maintenance(&self, on: bool) {
        *self.maintenance.lock() = if on { Some(Instant::now()) } else { None };
        self.events
            .emit("service", serde_json::json!({"maintenance": on}));
    }

    /// Folders accessible through the web interface: configured roots, or by
    /// default the detected volumes.
    pub fn allowed_roots(&self) -> Vec<String> {
        let s = self.settings.read();
        if !s.allowed_roots.is_empty() {
            return s.allowed_roots.clone();
        }
        self.system.volumes().into_iter().map(|v| v.path).collect()
    }
}

pub fn load_settings(db: &Db) -> Settings {
    db.get_setting("app")
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
        .unwrap_or_default()
}
