//! AGENT B. Port of `main/src/server.ts` (+ `/proxy` from `proxy.ts`).
//!
//! One server per game on 127.0.0.1:<random port>. Routes:
//!   GET  /config        -> `HostState { version, contents }` JSON (trusted only)
//!   ANY  /proxy/<host>/<path>  -> `proxy::forward` (trusted only, host allowlist)
//!   WS   /events        -> JSON `IpcEvent`s both ways (trusted only, else drop)
//!   GET  /*             -> static files from `static_dir` (trusted only,
//!                          confined to `static_dir`, missing -> 404, `/` -> index.html)
//! Incoming `CLIENT->MAIN::save-config` is handled here via `ConfigStore`
//! (save + broadcast `MAIN->CLIENT::config-changed`), like `ConfigStore.ts`.
//! On WS connect: becomes last-active and receives `MAIN->CLIENT::log-entry`
//! with the logger history; later logger lines are forwarded too.
//! On WS close, if exactly one client remains it becomes last-active and a
//! synthetic `CLIENT->MAIN::used-recently {isOverlay:true}` is emitted.

use crate::config_store::ConfigStore;
use crate::logger::Logger;
use crate::types::{Game, IpcEvent, Target};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::broadcast;

pub struct ServerOptions {
    pub game: Game,
    pub static_dir: PathBuf,
    /// Default `127.0.0.1:0`.
    pub listen: SocketAddr,
    /// Shown in the UI (`HostState.version`).
    pub version: String,
    pub config: Arc<ConfigStore>,
    pub logger: Arc<Logger>,
}

pub struct ServerHandle {
    pub game: Game,
    pub port: u16,
}

impl ServerHandle {
    /// Send an event to the last-active client or to all clients.
    pub fn send_event(&self, _target: Target, _event: IpcEvent) {
        todo!("agent B")
    }

    /// Every event received from any client (`onEventAnyClient`).
    pub fn subscribe(&self) -> broadcast::Receiver<IpcEvent> {
        todo!("agent B")
    }

    /// `http://127.0.0.1:<port>/index.html`
    pub fn app_url(&self) -> String {
        format!("http://127.0.0.1:{}/index.html", self.port)
    }
}

pub async fn start(_opts: ServerOptions) -> anyhow::Result<Arc<ServerHandle>> {
    todo!("agent B")
}

/// Port of `isTrustedRequest`. `host`, `origin`, `sec_fetch_site` are the raw
/// header values; `port` is the port we listen on.
pub fn is_trusted(
    _host: Option<&str>,
    _origin: Option<&str>,
    _sec_fetch_site: Option<&str>,
    _port: u16,
) -> bool {
    todo!("agent B")
}
