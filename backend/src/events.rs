//! In-process event bus feeding the web interface (Server-Sent Events) and
//! a ring buffer of recent warnings/errors for diagnostics.

use parking_lot::Mutex;
use serde::Serialize;
use serde_json::Value;
use std::collections::VecDeque;
use tokio::sync::broadcast;

#[derive(Debug, Clone, Serialize)]
pub struct Event {
    pub kind: String,
    pub data: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub time: String,
    pub level: String,
    pub message: String,
}

pub struct Events {
    tx: broadcast::Sender<Event>,
    recent: Mutex<VecDeque<LogEntry>>,
}

impl Default for Events {
    fn default() -> Self {
        Self::new()
    }
}

impl Events {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(256);
        Self {
            tx,
            recent: Mutex::new(VecDeque::with_capacity(200)),
        }
    }

    pub fn emit(&self, kind: &str, data: Value) {
        let _ = self.tx.send(Event {
            kind: kind.to_string(),
            data,
        });
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.tx.subscribe()
    }

    /// Record a problem visible in the diagnostics page (and in the log file).
    pub fn problem(&self, level: &str, message: impl Into<String>) {
        let message = message.into();
        match level {
            "error" => tracing::error!("{message}"),
            _ => tracing::warn!("{message}"),
        }
        let mut r = self.recent.lock();
        if r.len() >= 200 {
            r.pop_front();
        }
        r.push_back(LogEntry {
            time: crate::db::now_iso(),
            level: level.into(),
            message,
        });
    }

    pub fn recent(&self) -> Vec<LogEntry> {
        self.recent.lock().iter().rev().cloned().collect()
    }
}
