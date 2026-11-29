//! Port of `RemoteLogger.ts`: keeps a text history (sent to each client when it
//! connects) and forwards new lines to connected clients as `MAIN->CLIENT::log-entry`.

use parking_lot::Mutex;
use std::sync::Arc;
use tokio::sync::broadcast;

pub struct Logger {
    history: Mutex<String>,
    tx: broadcast::Sender<String>,
}

impl Logger {
    pub fn new() -> Arc<Self> {
        let (tx, _) = broadcast::channel(64);
        Arc::new(Self {
            history: Mutex::new(String::new()),
            tx,
        })
    }

    /// `message` like `"error [Shortcuts] ..."`; a newline is appended.
    pub fn write(&self, message: &str) {
        let line = format!("{message}\n");
        self.history.lock().push_str(&line);
        log::info!("{message}");
        #[cfg(debug_assertions)]
        eprintln!("[log] {message}");
        let _ = self.tx.send(line);
    }

    pub fn history(&self) -> String {
        self.history.lock().clone()
    }

    /// New lines written after subscribing.
    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.tx.subscribe()
    }
}
