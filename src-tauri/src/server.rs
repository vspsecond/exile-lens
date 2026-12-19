//! Port of `main/src/server.ts` (+ `/proxy` from `proxy.ts`).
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
//! While no client is connected (the page is still loading, or restarting
//! after a crash), a price check, the focus state and notices are held for
//! the next client instead of being dropped ([`hold_time`]).
//!
//! Security: the trust check (`is_trusted`) runs as a middleware in front of
//! every route, before routing, so untrusted requests (incl. WebSocket
//! upgrades) get a bare 403 and never reach a handler. Every response carries
//! `X-Content-Type-Options: nosniff`, `X-Frame-Options: SAMEORIGIN`,
//! `Cross-Origin-Resource-Policy: same-origin` and a strict
//! `Content-Security-Policy` ([`CONTENT_SECURITY_POLICY`]). The listen address must be
//! `127.0.0.1`. Malformed WebSocket messages are ignored; messages are limited
//! to [`MAX_WS_MESSAGE`] bytes.

use crate::config_store::ConfigStore;
use crate::logger::Logger;
use crate::notice::Notice;
use crate::proxy::Proxy;
use crate::types::{Game, IpcEvent, Target};
use axum::body::Body;
use axum::extract::ws::{Message, Utf8Bytes, WebSocket, WebSocketUpgrade};
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use axum::Router;
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use percent_encoding::percent_decode_str;
use serde::Deserialize;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, mpsc};
use tokio::time::Instant;

/// Largest WebSocket message accepted from a client (configs are well below).
pub const MAX_WS_MESSAGE: usize = 8 * 1024 * 1024;

pub const EV_USED_RECENTLY: &str = "CLIENT->MAIN::used-recently";
pub const EV_SAVE_CONFIG: &str = "CLIENT->MAIN::save-config";
pub const EV_CONFIG_CHANGED: &str = "MAIN->CLIENT::config-changed";
pub const EV_LOG_ENTRY: &str = "MAIN->CLIENT::log-entry";
pub const EV_NOTICE: &str = "MAIN->CLIENT::notice";
pub const EV_ITEM_TEXT: &str = "MAIN->CLIENT::item-text";
pub const EV_OCR_TEXT: &str = "MAIN->CLIENT::ocr-text";
pub const EV_FOCUS_CHANGE: &str = "MAIN->OVERLAY::focus-change";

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

impl ServerOptions {
    /// `127.0.0.1:0` (random free port, loopback only).
    pub fn default_listen() -> SocketAddr {
        SocketAddr::from((Ipv4Addr::LOCALHOST, 0))
    }
}

pub struct ServerHandle {
    pub game: Game,
    pub port: u16,
    bus: Arc<Bus>,
}

impl ServerHandle {
    /// Send an event to the last-active client or to all clients.
    pub fn send_event(&self, target: Target, event: IpcEvent) {
        self.bus.send(target, &event);
    }

    /// Tell the player that something did not work (`detail`: the hotkey).
    pub fn notice(&self, notice: Notice, detail: Option<&str>) {
        self.bus.notice(notice, detail);
    }

    /// Every event received from any client (`onEventAnyClient`).
    pub fn subscribe(&self) -> broadcast::Receiver<IpcEvent> {
        self.bus.events.subscribe()
    }

    /// `http://127.0.0.1:<port>/index.html`
    pub fn app_url(&self) -> String {
        format!("http://127.0.0.1:{}/index.html", self.port)
    }

    /// `http://127.0.0.1:<port>` (for `hardening::harden_window`).
    pub fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Number of connected WebSocket clients.
    pub fn client_count(&self) -> usize {
        self.bus.inner.lock().clients.len()
    }

    /// A handle without a server (port 0): `send_event` goes nowhere,
    /// `subscribe` only sees events passed to `emit_client_event`. For tests of
    /// modules that need a `ServerHandle`.
    pub fn detached(game: Game) -> Arc<Self> {
        Arc::new(Self {
            game,
            port: 0,
            bus: Arc::new(Bus::new()),
        })
    }

    /// Deliver an event to subscribers as if a client had sent it.
    pub fn emit_client_event(&self, event: IpcEvent) {
        let _ = self.bus.events.send(event);
    }
}

// ---------------------------------------------------------------------------
// event bus / clients

type ClientId = u64;

struct Bus {
    inner: Mutex<BusInner>,
    events: broadcast::Sender<IpcEvent>,
}

#[derive(Default)]
struct BusInner {
    next_id: ClientId,
    clients: Vec<(ClientId, mpsc::UnboundedSender<Utf8Bytes>)>,
    last_active: Option<ClientId>,
    /// Events sent while no client was connected, in order.
    held: Vec<Held>,
}

struct Held {
    event: IpcEvent,
    until: Option<Instant>,
}

/// How long an event waits for a client when none is connected: `None` = it
/// is dropped, `Some(None)` = until then (a state, always the latest one).
fn hold_time(event: &str) -> Option<Option<Duration>> {
    match event {
        // later, a price check would open long after the hotkey
        EV_ITEM_TEXT | EV_OCR_TEXT => Some(Some(Duration::from_secs(5))),
        EV_NOTICE => Some(Some(Duration::from_secs(60))),
        EV_FOCUS_CHANGE => Some(None),
        _ => None,
    }
}

const MAX_HELD: usize = 16;

impl BusInner {
    fn hold(&mut self, event: &IpcEvent) {
        let Some(time) = hold_time(&event.name) else {
            return;
        };
        self.held.retain(|h| {
            // only the last price check and the last state count
            let same = h.event.name == event.name
                && (event.name != EV_NOTICE || h.event.payload == event.payload);
            !same
        });
        if self.held.len() == MAX_HELD {
            self.held.remove(0);
        }
        self.held.push(Held {
            event: event.clone(),
            until: time.map(|t| Instant::now() + t),
        });
    }
}

impl Bus {
    fn new() -> Self {
        let (events, _) = broadcast::channel(256);
        Self {
            inner: Mutex::new(BusInner::default()),
            events,
        }
    }

    /// Registers a client and makes it last-active (like `connection` in TS).
    fn add_client(&self, tx: mpsc::UnboundedSender<Utf8Bytes>) -> ClientId {
        let mut inner = self.inner.lock();
        inner.next_id += 1;
        let id = inner.next_id;
        inner.clients.push((id, tx));
        inner.last_active = Some(id);
        id
    }

    fn set_last_active(&self, id: ClientId) {
        self.inner.lock().last_active = Some(id);
    }

    /// `close` in TS: if exactly one client remains it becomes last-active and
    /// a synthetic `used-recently {isOverlay:true}` is emitted.
    fn remove_client(&self, id: ClientId) {
        let only_one_left = {
            let mut inner = self.inner.lock();
            inner.clients.retain(|(cid, _)| *cid != id);
            if inner.last_active == Some(id) {
                inner.last_active = None;
            }
            if inner.clients.len() == 1 {
                inner.last_active = Some(inner.clients[0].0);
                true
            } else {
                false
            }
        };
        if only_one_left {
            let _ = self.events.send(IpcEvent::new(
                EV_USED_RECENTLY,
                serde_json::json!({ "isOverlay": true }),
            ));
        }
    }

    /// What was sent while no client was connected.
    fn take_held(&self) -> Vec<IpcEvent> {
        let now = Instant::now();
        std::mem::take(&mut self.inner.lock().held)
            .into_iter()
            .filter(|h| h.until.is_none_or(|until| now < until))
            .map(|h| h.event)
            .collect()
    }

    fn notice(&self, notice: Notice, detail: Option<&str>) {
        self.send(
            Target::Broadcast,
            &IpcEvent::new(
                EV_NOTICE,
                serde_json::json!({ "code": notice.code(), "detail": detail }),
            ),
        );
    }

    fn send(&self, target: Target, event: &IpcEvent) {
        let Ok(json) = serde_json::to_string(event) else {
            return;
        };
        let msg = Utf8Bytes::from(json);
        let mut inner = self.inner.lock();
        if inner.clients.is_empty() {
            inner.hold(event);
            return;
        }
        match target {
            Target::Broadcast => {
                for (_, tx) in &inner.clients {
                    let _ = tx.send(msg.clone());
                }
            }
            Target::LastActive => {
                if let Some(id) = inner.last_active {
                    if let Some((_, tx)) = inner.clients.iter().find(|(cid, _)| *cid == id) {
                        let _ = tx.send(msg);
                    }
                }
            }
        }
    }

    fn send_to(&self, id: ClientId, event: &IpcEvent) {
        let Ok(json) = serde_json::to_string(event) else {
            return;
        };
        let inner = self.inner.lock();
        if let Some((_, tx)) = inner.clients.iter().find(|(cid, _)| *cid == id) {
            let _ = tx.send(Utf8Bytes::from(json));
        }
    }
}

// ---------------------------------------------------------------------------
// server

struct AppState {
    port: u16,
    version: String,
    static_dir: PathBuf,
    config: Arc<ConfigStore>,
    logger: Arc<Logger>,
    proxy: Proxy,
    bus: Arc<Bus>,
}

pub async fn start(opts: ServerOptions) -> anyhow::Result<Arc<ServerHandle>> {
    if opts.listen.ip() != std::net::IpAddr::V4(Ipv4Addr::LOCALHOST) {
        anyhow::bail!("the server must listen on 127.0.0.1, not {}", opts.listen);
    }
    let listener = tokio::net::TcpListener::bind(opts.listen).await?;
    let port = listener.local_addr()?.port();

    let bus = Arc::new(Bus::new());
    let proxy = Proxy::new(opts.game, &opts.version, opts.logger.clone())?;
    let state = Arc::new(AppState {
        port,
        version: opts.version,
        static_dir: opts.static_dir,
        config: opts.config,
        logger: opts.logger.clone(),
        proxy,
        bus: bus.clone(),
    });

    // forward new logger lines to all clients
    {
        let mut lines = opts.logger.subscribe();
        let bus = bus.clone();
        tokio::spawn(async move {
            loop {
                match lines.recv().await {
                    Ok(line) => bus.send(
                        Target::Broadcast,
                        &IpcEvent::new(EV_LOG_ENTRY, serde_json::json!({ "message": line })),
                    ),
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
    }

    let app = router(state);
    let logger = opts.logger;
    tokio::spawn(async move {
        if let Err(err) = axum::serve(listener, app).await {
            logger.write(&format!("error [server] {err}"));
        }
    });

    Ok(Arc::new(ServerHandle {
        game: opts.game,
        port,
        bus,
    }))
}

fn router(state: Arc<AppState>) -> Router {
    let port = state.port;
    Router::new()
        .route("/config", get(config_route))
        .route("/events", get(events_route))
        .route("/proxy/{*rest}", any(proxy_route))
        .fallback(static_route)
        .with_state(state)
        // outermost: runs before routing for every request
        .layer(middleware::from_fn_with_state(port, trust_layer))
}

/// Returns the single value of a header; `Err` when it is repeated or not
/// visible ASCII (treated as untrusted).
fn single_header(headers: &HeaderMap, name: header::HeaderName) -> Result<Option<&str>, ()> {
    let mut values = headers.get_all(name).iter();
    let Some(first) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(());
    }
    first.to_str().map(Some).map_err(|_| ())
}

fn request_is_trusted(headers: &HeaderMap, port: u16) -> bool {
    let (Ok(host), Ok(origin), Ok(site)) = (
        single_header(headers, header::HOST),
        single_header(headers, header::ORIGIN),
        single_header(headers, header::HeaderName::from_static("sec-fetch-site")),
    ) else {
        return false;
    };
    is_trusted(host, origin, site, port)
}

async fn trust_layer(State(port): State<u16>, req: Request, next: Next) -> Response {
    let mut res = if request_is_trusted(req.headers(), port) {
        next.run(req).await
    } else {
        deny()
    };
    let headers = res.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::X_FRAME_OPTIONS,
        HeaderValue::from_static("SAMEORIGIN"),
    );
    headers.insert(
        header::HeaderName::from_static("cross-origin-resource-policy"),
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_SECURITY_POLICY),
    );
    res
}

/// Defence in depth for the UIs: only their own bundled scripts run, and the
/// page can only talk to this server (`/proxy`, `/config`, the WebSocket),
/// even if trade data ever got markup into the page. Images may come from
/// any https host (item icons of every realm's image server).
const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self'; \
    style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https:; \
    font-src 'self' data:; connect-src 'self'; worker-src 'self' blob:; \
    frame-src 'none'; object-src 'none'; base-uri 'self'; form-action 'none'; \
    frame-ancestors 'self'";

fn deny() -> Response {
    StatusCode::FORBIDDEN.into_response()
}

async fn config_route(State(st): State<Arc<AppState>>) -> Response {
    let contents = st.config.load().await;
    if let Some(problem) = st.config.take_problem() {
        st.logger.write(&format!("error [config] {problem}"));
        st.bus.notice(Notice::ConfigReset, None);
    }
    let body = serde_json::json!({
        "version": st.version,
        "contents": contents,
    });
    (
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body.to_string(),
    )
        .into_response()
}

async fn proxy_route(State(st): State<Arc<AppState>>, req: Request) -> Response {
    st.proxy.forward(req).await
}

async fn events_route(State(st): State<Arc<AppState>>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(MAX_WS_MESSAGE)
        .max_frame_size(MAX_WS_MESSAGE)
        .on_upgrade(move |socket| handle_socket(socket, st))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveConfig {
    contents: String,
    #[serde(default)]
    is_temporary: bool,
}

async fn handle_socket(socket: WebSocket, st: Arc<AppState>) {
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<Utf8Bytes>();
    let id = st.bus.add_client(tx);

    let writer = tokio::spawn(async move {
        while let Some(text) = rx.recv().await {
            if sink.send(Message::Text(text)).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });

    st.bus.send_to(
        id,
        &IpcEvent::new(
            EV_LOG_ENTRY,
            serde_json::json!({ "message": st.logger.history() }),
        ),
    );
    // the page registers its handlers before it can receive a message
    for event in st.bus.take_held() {
        st.bus.send_to(id, &event);
    }

    while let Some(msg) = stream.next().await {
        let text = match msg {
            Ok(Message::Text(text)) => text,
            Ok(Message::Binary(bytes)) => match Utf8Bytes::try_from(bytes) {
                Ok(text) => text,
                Err(_) => continue,
            },
            Ok(Message::Close(_)) | Err(_) => break,
            Ok(_) => continue,
        };
        // malformed messages are ignored
        let Ok(event) = serde_json::from_str::<IpcEvent>(text.as_str()) else {
            continue;
        };
        handle_client_event(&st, id, event).await;
    }

    st.bus.remove_client(id);
    writer.abort();
}

async fn handle_client_event(st: &AppState, id: ClientId, event: IpcEvent) {
    if event.name == EV_USED_RECENTLY {
        st.bus.set_last_active(id);
    }
    let save = (event.name == EV_SAVE_CONFIG)
        .then(|| serde_json::from_value::<SaveConfig>(event.payload.clone()).ok())
        .flatten();
    let _ = st.bus.events.send(event);

    if let Some(cfg) = save {
        if let Err(err) = st.config.save(&cfg.contents, cfg.is_temporary).await {
            st.logger
                .write(&format!("error [config] failed to save the config: {err}"));
            st.bus.notice(Notice::ConfigNotSaved, None);
        }
        st.bus.send(
            Target::Broadcast,
            &IpcEvent::new(
                EV_CONFIG_CHANGED,
                serde_json::json!({ "contents": cfg.contents }),
            ),
        );
    }
}

// ---------------------------------------------------------------------------
// static files

/// Maps a raw (percent-encoded) URL path to a path relative to the static
/// folder. Rejects anything that could leave the folder or reach Windows
/// special files: `..`, backslashes, `:` (drive letters, ADS), NUL and control
/// characters, characters Windows forbids in names, trailing dots/spaces and
/// device names. `/` and empty paths map to `index.html`.
pub fn sanitize_static_path(raw_path: &str) -> Result<PathBuf, StatusCode> {
    let decoded = percent_decode_str(raw_path)
        .decode_utf8()
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    let mut out = PathBuf::new();
    for segment in decoded.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if !segment_ok(segment) {
            return Err(StatusCode::NOT_FOUND);
        }
        out.push(segment);
    }
    if out.as_os_str().is_empty() {
        out.push("index.html");
    }
    Ok(out)
}

fn segment_ok(segment: &str) -> bool {
    if segment == ".." || segment.ends_with('.') || segment.ends_with(' ') {
        return false;
    }
    if segment
        .chars()
        .any(|c| c.is_control() || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return false;
    }
    let stem = segment
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix).is_some_and(|tail| {
            let mut chars = tail.chars();
            matches!((chars.next(), chars.next()), (Some(c), None) if c.is_ascii_digit() || matches!(c, '¹' | '²' | '³'))
        })
    };
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || numbered("COM")
        || numbered("LPT");
    !device
}

pub fn content_type(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "ndjson" => "application/x-ndjson",
        "txt" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
}

async fn static_route(State(st): State<Arc<AppState>>, req: Request) -> Response {
    if req.method() != Method::GET && req.method() != Method::HEAD {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let rel = match sanitize_static_path(req.uri().path()) {
        Ok(rel) => rel,
        Err(status) => return status.into_response(),
    };
    let Some(file) = resolve_in_root(&st.static_dir, &rel).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match tokio::fs::read(&file).await {
        Ok(bytes) => {
            let mut res = Response::new(Body::from(bytes));
            res.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static(content_type(&file)),
            );
            if rel == Path::new("index.html") {
                res.headers_mut()
                    .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
            }
            res
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Canonicalizes `root/rel` and returns it only if it is a regular file inside
/// the canonical root (so symlinks / junctions cannot point outside).
async fn resolve_in_root(root: &Path, rel: &Path) -> Option<PathBuf> {
    if rel.is_absolute() || rel.has_root() {
        return None;
    }
    let root = tokio::fs::canonicalize(root).await.ok()?;
    let full = tokio::fs::canonicalize(root.join(rel)).await.ok()?;
    if full == root || !full.starts_with(&root) {
        return None;
    }
    let meta = tokio::fs::metadata(&full).await.ok()?;
    meta.is_file().then_some(full)
}

/// Port of `isTrustedRequest`. `host`, `origin`, `sec_fetch_site` are the raw
/// header values; `port` is the port we listen on.
pub fn is_trusted(
    host: Option<&str>,
    origin: Option<&str>,
    sec_fetch_site: Option<&str>,
    port: u16,
) -> bool {
    let Some(host) = host else { return false };
    if host != format!("127.0.0.1:{port}") && host != format!("localhost:{port}") {
        return false;
    }
    if let Some(origin) = origin {
        if origin != format!("http://{host}") {
            return false;
        }
    }
    if let Some(site) = sec_fetch_site {
        if site != "same-origin" && site != "none" {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_table() {
        let p = 4321;
        type Case<'a> = (Option<&'a str>, Option<&'a str>, Option<&'a str>, bool);
        let cases: &[Case] = &[
            // normal page loads / fetches / WS from our own page
            (Some("127.0.0.1:4321"), None, None, true),
            (Some("127.0.0.1:4321"), None, Some("none"), true),
            (
                Some("127.0.0.1:4321"),
                Some("http://127.0.0.1:4321"),
                Some("same-origin"),
                true,
            ),
            (
                Some("localhost:4321"),
                Some("http://localhost:4321"),
                Some("same-origin"),
                true,
            ),
            // missing / rebinding / wrong port Host
            (None, None, None, false),
            (Some(""), None, None, false),
            (Some("evil.com:4321"), None, None, false),
            (Some("evil.com"), None, None, false),
            (Some("127.0.0.1"), None, None, false),
            (Some("127.0.0.1:1234"), None, None, false),
            (Some("localhost:43210"), None, None, false),
            (Some("127.0.0.1:4321.evil.com"), None, None, false),
            (Some("[::1]:4321"), None, None, false),
            (Some("LOCALHOST:4321"), None, None, false),
            // hostile Origin
            (
                Some("127.0.0.1:4321"),
                Some("https://evil.com"),
                None,
                false,
            ),
            (Some("127.0.0.1:4321"), Some("null"), None, false),
            (
                Some("127.0.0.1:4321"),
                Some("http://localhost:4321"),
                None,
                false,
            ),
            (
                Some("127.0.0.1:4321"),
                Some("https://127.0.0.1:4321"),
                None,
                false,
            ),
            (
                Some("127.0.0.1:4321"),
                Some("http://127.0.0.1:1234"),
                None,
                false,
            ),
            (Some("127.0.0.1:4321"), Some(""), None, false),
            // cross-site / same-site fetch metadata
            (Some("127.0.0.1:4321"), None, Some("cross-site"), false),
            (Some("127.0.0.1:4321"), None, Some("same-site"), false),
            (
                Some("127.0.0.1:4321"),
                Some("http://127.0.0.1:4321"),
                Some("cross-site"),
                false,
            ),
            (Some("127.0.0.1:4321"), None, Some(""), false),
        ];
        for (host, origin, site, expected) in cases {
            assert_eq!(
                is_trusted(*host, *origin, *site, p),
                *expected,
                "{host:?} {origin:?} {site:?}"
            );
        }
    }

    #[test]
    fn repeated_headers_are_untrusted() {
        let mut h = HeaderMap::new();
        h.append(header::HOST, HeaderValue::from_static("127.0.0.1:5"));
        assert!(request_is_trusted(&h, 5));
        h.append(
            header::ORIGIN,
            HeaderValue::from_static("http://127.0.0.1:5"),
        );
        h.append(
            header::ORIGIN,
            HeaderValue::from_static("http://127.0.0.1:5"),
        );
        assert!(!request_is_trusted(&h, 5));
    }

    #[test]
    fn static_paths() {
        assert_eq!(
            sanitize_static_path("/").unwrap(),
            PathBuf::from("index.html")
        );
        assert_eq!(
            sanitize_static_path("").unwrap(),
            PathBuf::from("index.html")
        );
        assert_eq!(
            sanitize_static_path("/assets/a%20b.js").unwrap(),
            PathBuf::from("assets").join("a b.js")
        );
        assert_eq!(
            sanitize_static_path("/./x//y.png").unwrap(),
            PathBuf::from("x").join("y.png")
        );
        for bad in [
            "/../x",
            "/a/../../x",
            "/%2e%2e/x",
            "/%2E%2E%2Fx",
            "/..%5cx",
            "/..%5C..%5Cwindows%5Cwin.ini",
            "/C:/Windows/win.ini",
            "/C%3A/Windows/win.ini",
            "/index.html::$DATA",
            "/index.html%00.png",
            "/x%0a",
            "/index.html.",
            "/index.html%20",
            "/CON",
            "/nul.txt",
            "/assets/com1.js",
            "/LPT9",
            "/CONOUT$",
            "/a*b",
            "/a%3Fb",
        ] {
            let res = sanitize_static_path(bad);
            assert!(res.is_err(), "{bad} -> {res:?}");
        }
        assert_eq!(
            sanitize_static_path("/%ff").unwrap_err(),
            StatusCode::BAD_REQUEST
        );
        // legit names that look a bit like device names
        assert!(sanitize_static_path("/console.js").is_ok());
        assert!(sanitize_static_path("/com10.js").is_ok());
    }
}
