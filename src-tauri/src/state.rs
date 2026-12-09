use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::Connection;
use tokio::sync::Notify;

/// Everything the commands and the background poller share. No Tauri types in here, so the
/// logic behind it can be tested on its own.
pub struct AppState {
    db: Mutex<Connection>,
    pub http: reqwest::Client,
    /// Wakes the scheduler for a poll the user asked for.
    pub wake: Notify,
    /// The poll the user asked for: None = nothing pending, Some(None) = all profiles, Some(Some(id)) = one.
    pub manual: Mutex<Option<Option<i64>>>,
    pub running: AtomicBool,
    /// Whether a sign-in is stored. Cached, and remembered in the database, so neither the status
    /// check nor startup has to touch the keychain (which makes macOS ask for a password).
    pub connected: AtomicBool,
    pub next_poll_at: Mutex<Option<String>>,
}

impl AppState {
    pub fn new(conn: Connection) -> AppState {
        let http = reqwest::Client::builder()
            .user_agent(concat!("larajobs-client/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(30))
            .build()
            .expect("the HTTP client's settings are fixed and valid");
        AppState {
            db: Mutex::new(conn),
            http,
            wake: Notify::new(),
            manual: Mutex::new(None),
            running: AtomicBool::new(false),
            connected: AtomicBool::new(false),
            next_poll_at: Mutex::new(None),
        }
    }

    /// The database. A panic while the lock was held can't leave SQLite half-written (writes
    /// are single statements or transactions), so it's safe to keep going after one.
    pub fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Records whether a sign-in is stored. Set it whenever that changes.
    pub fn set_connected(&self, connected: bool) {
        self.connected.store(connected, Ordering::SeqCst);
        let _ = crate::db::meta_set(&self.db(), "signed_in", if connected { "1" } else { "0" });
    }

    /// Asks the scheduler for a poll now. `only` = one profile; None = all of them.
    pub fn request_poll(&self, only: Option<i64>) {
        *self.manual.lock().unwrap_or_else(|e| e.into_inner()) = Some(only);
        self.wake.notify_one();
    }
}
