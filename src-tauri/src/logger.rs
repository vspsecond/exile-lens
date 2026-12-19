//! Port of `RemoteLogger.ts`: keeps the last lines (sent to each client when it
//! connects) and forwards new lines to connected clients as `MAIN->CLIENT::log-entry`.

use parking_lot::Mutex;
use std::collections::VecDeque;
use std::sync::Arc;
use tokio::sync::broadcast;

/// Lines kept for clients that connect later.
const HISTORY_LINES: usize = 200;

pub struct Logger {
    history: Mutex<VecDeque<String>>,
    tx: broadcast::Sender<String>,
}

impl Logger {
    pub fn new() -> Arc<Self> {
        let (tx, _) = broadcast::channel(64);
        Arc::new(Self {
            history: Mutex::new(VecDeque::new()),
            tx,
        })
    }

    /// `message` like `"error [Shortcuts] ..."`; a newline is appended.
    pub fn write(&self, message: &str) {
        let line = format!("{message}\n");
        {
            let mut history = self.history.lock();
            if history.len() == HISTORY_LINES {
                history.pop_front();
            }
            history.push_back(line.clone());
        }
        log::info!("{message}");
        let _ = self.tx.send(line);
    }

    pub fn history(&self) -> String {
        self.history.lock().iter().map(String::as_str).collect()
    }

    /// New lines written after subscribing.
    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.tx.subscribe()
    }
}
