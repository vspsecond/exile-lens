//! Integration tests for the per-game server (no internet access needed).
//! Raw HTTP over TcpStream so every header is under the test's control.

use exile_lens_lib::config_store::ConfigStore;
use exile_lens_lib::logger::Logger;
use exile_lens_lib::server::{self, ServerHandle, ServerOptions};
use exile_lens_lib::types::{Game, IpcEvent, Target};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

const SECRET: &str = "TOP-SECRET-OUTSIDE-STATIC";
const INDEX: &str = "<!doctype html><title>exile lens test</title>";

struct Env {
    _dir: TempDir,
    data_dir: PathBuf,
    handle: Arc<ServerHandle>,
    logger: Arc<Logger>,
}

struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn temp_dir() -> TempDir {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "exile-lens-srv-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    TempDir(dir)
}

async fn start(game: Game) -> Env {
    let dir = temp_dir();
    let root = dir.0.clone();
    let static_dir = root.join("static");
    std::fs::create_dir_all(static_dir.join("assets")).unwrap();
    std::fs::write(static_dir.join("index.html"), INDEX).unwrap();
    std::fs::write(static_dir.join("assets").join("app.js"), "console.log(1)").unwrap();
    std::fs::write(root.join("secret.txt"), SECRET).unwrap();
    std::fs::write(root.join("static-evil.txt"), SECRET).unwrap();
    let data_dir = root.join("data").join(game.id());
    let import = root.join("old-app-config.json");
    std::fs::write(&import, r#"{"imported":true}"#).unwrap();

    let logger = Logger::new();
    logger.write("info [test] before connect");
    let handle = server::start(ServerOptions {
        game,
        static_dir,
        listen: ServerOptions::default_listen(),
        version: "9.8.7".into(),
        config: Arc::new(ConfigStore::new(data_dir.clone(), vec![import])),
        logger: logger.clone(),
    })
    .await
    .unwrap();
    Env {
        _dir: dir,
        data_dir,
        handle,
        logger,
    }
}

struct HttpResponse {
    status: u16,
    head: String,
    body: Vec<u8>,
}

impl HttpResponse {
    fn body_str(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
    fn header(&self, name: &str) -> Option<String> {
        self.head.lines().skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case(name)
                .then(|| v.trim().to_string())
        })
    }
}

/// Sends `GET <target>` with exactly the given extra header lines.
async fn get(port: u16, target: &str, headers: &[String]) -> HttpResponse {
    let mut req = format!("GET {target} HTTP/1.1\r\n");
    for h in headers {
        req.push_str(h);
        req.push_str("\r\n");
    }
    req.push_str("Connection: close\r\n\r\n");
    raw(port, req.as_bytes()).await
}

async fn raw(port: u16, request: &[u8]) -> HttpResponse {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    stream.write_all(request).await.unwrap();
    let mut buf = Vec::new();
    timeout(Duration::from_secs(10), stream.read_to_end(&mut buf))
        .await
        .expect("response timeout")
        .ok();
    let split = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("no header end");
    let head = String::from_utf8_lossy(&buf[..split]).into_owned();
    let body = buf[split + 4..].to_vec();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    HttpResponse { status, head, body }
}

fn host(port: u16) -> String {
    format!("Host: 127.0.0.1:{port}")
}

// ---------------------------------------------------------------------------

#[tokio::test]
async fn trusted_index_and_assets() {
    let env = start(Game::Poe1).await;
    let p = env.handle.port;

    let res = get(p, "/", &[host(p)]).await;
    assert_eq!(res.status, 200);
    assert_eq!(res.body_str(), INDEX);
    assert_eq!(
        res.header("content-type").as_deref(),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(
        res.header("x-content-type-options").as_deref(),
        Some("nosniff")
    );

    // what the page itself sends
    let res = get(
        p,
        "/assets/app.js",
        &[
            host(p),
            format!("Origin: http://127.0.0.1:{p}"),
            "Sec-Fetch-Site: same-origin".into(),
        ],
    )
    .await;
    assert_eq!(res.status, 200);
    assert_eq!(
        res.header("content-type").as_deref(),
        Some("text/javascript; charset=utf-8")
    );

    let res = get(
        p,
        "/index.html",
        &[
            format!("Host: localhost:{p}"),
            "Sec-Fetch-Site: none".into(),
        ],
    )
    .await;
    assert_eq!(res.status, 200);

    let res = get(p, "/missing.js", &[host(p)]).await;
    assert_eq!(res.status, 404);
    let res = get(p, "/assets", &[host(p)]).await;
    assert_eq!(res.status, 404);
    let res = get(p, "/assets/", &[host(p)]).await;
    assert_eq!(res.status, 404);
}

#[tokio::test]
async fn untrusted_requests_are_denied_everywhere() {
    let env = start(Game::Poe1).await;
    let p = env.handle.port;
    let hostile: Vec<Vec<String>> = vec![
        vec![host(p), "Origin: https://evil.com".into()],
        vec![host(p), "Origin: null".into()],
        vec![host(p), "Sec-Fetch-Site: cross-site".into()],
        vec![host(p), "Sec-Fetch-Site: same-site".into()],
        vec![format!("Host: evil.com:{p}")],
        vec![
            format!("Host: rebind.attacker.example:{p}"),
            format!("Origin: http://rebind.attacker.example:{p}"),
        ],
        vec![format!("Host: 127.0.0.1:{}", p.wrapping_add(1))],
        vec![],
        vec![host(p), host(p)],
    ];
    for headers in &hostile {
        for target in [
            "/",
            "/index.html",
            "/config",
            "/proxy/www.pathofexile.com/api/trade/data/stats",
            "/events",
        ] {
            let res = get(p, target, headers).await;
            assert_eq!(res.status, 403, "{target} {headers:?}");
            assert!(
                !res.body_str().contains("exile lens test"),
                "{target} {headers:?}"
            );
            assert!(!res.body_str().contains("version"), "{target} {headers:?}");
        }
    }
}

#[tokio::test]
async fn static_traversal_is_confined() {
    let env = start(Game::Poe1).await;
    let p = env.handle.port;
    let abs_secret = env
        ._dir
        .0
        .join("secret.txt")
        .to_string_lossy()
        .replace('\\', "/");
    let targets = [
        "/../secret.txt".to_string(),
        "/assets/../../secret.txt".into(),
        "/%2e%2e/secret.txt".into(),
        "/%2E%2E%2Fsecret.txt".into(),
        "/..%2fsecret.txt".into(),
        "/..%5csecret.txt".into(),
        "/..%5C..%5Csecret.txt".into(),
        "/assets/..%5c..%5csecret.txt".into(),
        "/%252e%252e/secret.txt".into(),
        "/../static-evil.txt".into(),
        "/C:/Windows/win.ini".into(),
        "/C%3A/Windows/win.ini".into(),
        "/c:%5cwindows%5cwin.ini".into(),
        format!("/{abs_secret}"),
        format!("//{abs_secret}"),
        "//%3F/C:/Windows/win.ini".into(),
        "/%5c%5c%3f%5cC:%5cWindows%5cwin.ini".into(),
        "/%5c%5c127.0.0.1%5cc$%5cWindows%5cwin.ini".into(),
        "/index.html%00.png".into(),
        "/index.html::$DATA".into(),
        "/CON".into(),
        "/nul".into(),
        "/%ff".into(),
    ];
    for target in &targets {
        let res = get(p, target, &[host(p)]).await;
        assert!(
            matches!(res.status, 400 | 404),
            "{target} -> {}",
            res.status
        );
        let body = res.body_str();
        assert!(!body.contains(SECRET), "{target} leaked");
        assert!(
            !body.contains("[fonts]") && !body.contains("; for 16-bit"),
            "{target} leaked win.ini"
        );
    }
    // a raw backslash in the request line
    let res = raw(
        p,
        format!(
            "GET /..\\secret.txt HTTP/1.1\r\n{}\r\nConnection: close\r\n\r\n",
            host(p)
        )
        .as_bytes(),
    )
    .await;
    assert!(!res.body_str().contains(SECRET));
}

#[tokio::test]
async fn config_route_returns_host_state() {
    let env = start(Game::Poe2).await;
    let p = env.handle.port;
    // nothing saved yet: falls back to the import source
    let res = get(
        p,
        "/config",
        &[
            host(p),
            format!("Origin: http://127.0.0.1:{p}"),
            "Sec-Fetch-Site: same-origin".into(),
        ],
    )
    .await;
    assert_eq!(res.status, 200);
    assert_eq!(
        res.header("content-type").as_deref(),
        Some("application/json")
    );
    let json: serde_json::Value = serde_json::from_slice(&res.body).unwrap();
    assert_eq!(json["version"], "9.8.7");
    assert_eq!(json["contents"], r#"{"imported":true}"#);

    std::fs::create_dir_all(&env.data_dir).unwrap();
    std::fs::write(env.data_dir.join("config.json"), "own").unwrap();
    let res = get(p, "/config", &[host(p)]).await;
    let json: serde_json::Value = serde_json::from_slice(&res.body).unwrap();
    assert_eq!(json["contents"], "own");
}

#[tokio::test]
async fn proxy_rejects_hosts_and_large_bodies_without_network() {
    let env = start(Game::Poe1).await;
    let p = env.handle.port;
    for target in [
        "/proxy/evil.com/x",
        "/proxy/127.0.0.1/config",
        "/proxy/localhost:1/x",
        "/proxy/www.pathofexile.com@evil.com/x",
        "/proxy/api.exiledexchange2.dev/x", // PoE 2 only
    ] {
        let res = get(p, target, &[host(p)]).await;
        assert_eq!(res.status, 403, "{target}");
    }
    let req = format!(
        "POST /proxy/www.pathofexile.com/api/trade/search/Standard HTTP/1.1\r\n{}\r\nContent-Type: application/json\r\nContent-Length: 2000000\r\nConnection: close\r\n\r\n{{}}",
        host(p)
    );
    let res = raw(p, req.as_bytes()).await;
    assert_eq!(res.status, 413);
}

#[test]
fn refuses_non_loopback_listen() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let res = server::start(ServerOptions {
            game: Game::Poe1,
            static_dir: std::env::temp_dir(),
            listen: "0.0.0.0:0".parse().unwrap(),
            version: "0".into(),
            config: Arc::new(ConfigStore::new(
                std::env::temp_dir().join("exile-lens-unused"),
                vec![],
            )),
            logger: Logger::new(),
        })
        .await;
        assert!(res.is_err());
    });
}

// ---------------------------------------------------------------------------
// WebSocket

struct Ws {
    stream: TcpStream,
}

async fn ws_handshake(port: u16, headers: &[String]) -> (u16, Option<Ws>) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut req = String::from("GET /events HTTP/1.1\r\n");
    for h in headers {
        req.push_str(h);
        req.push_str("\r\n");
    }
    req.push_str(
        "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n",
    );
    stream.write_all(req.as_bytes()).await.unwrap();
    // read the response head byte by byte so no frame bytes are consumed
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        let n = timeout(Duration::from_secs(10), stream.read(&mut byte))
            .await
            .unwrap()
            .unwrap();
        if n == 0 {
            break;
        }
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let status: u16 = head
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    (status, (status == 101).then_some(Ws { stream }))
}

impl Ws {
    async fn send_raw_text(&mut self, payload: &[u8]) {
        let mask = [0x12u8, 0x34, 0x56, 0x78];
        let mut frame = vec![0x81u8];
        let len = payload.len();
        if len < 126 {
            frame.push(0x80 | len as u8);
        } else if len < 65536 {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(len as u64).to_be_bytes());
        }
        frame.extend_from_slice(&mask);
        frame.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        let _ = self.stream.write_all(&frame).await;
    }

    async fn send(&mut self, name: &str, payload: serde_json::Value) {
        let text = serde_json::json!({ "name": name, "payload": payload }).to_string();
        self.send_raw_text(text.as_bytes()).await;
    }

    /// Next frame: (opcode, payload); None on EOF / timeout.
    async fn recv_frame(&mut self) -> Option<(u8, Vec<u8>)> {
        let fut = async {
            let mut h = [0u8; 2];
            self.stream.read_exact(&mut h).await.ok()?;
            let opcode = h[0] & 0x0f;
            let mut len = (h[1] & 0x7f) as u64;
            if len == 126 {
                let mut b = [0u8; 2];
                self.stream.read_exact(&mut b).await.ok()?;
                len = u16::from_be_bytes(b) as u64;
            } else if len == 127 {
                let mut b = [0u8; 8];
                self.stream.read_exact(&mut b).await.ok()?;
                len = u64::from_be_bytes(b);
            }
            let mut payload = vec![0u8; len as usize];
            self.stream.read_exact(&mut payload).await.ok()?;
            Some((opcode, payload))
        };
        timeout(Duration::from_secs(5), fut).await.ok().flatten()
    }

    /// Next text message parsed as an IpcEvent (skips control frames).
    async fn recv_event(&mut self) -> Option<IpcEvent> {
        loop {
            let (opcode, payload) = self.recv_frame().await?;
            match opcode {
                0x1 => return serde_json::from_slice(&payload).ok(),
                0x8 => return None,
                _ => continue,
            }
        }
    }

    async fn recv_named(&mut self, name: &str) -> Option<IpcEvent> {
        loop {
            let ev = self.recv_event().await?;
            if ev.name == name {
                return Some(ev);
            }
        }
    }
}

fn ws_headers(port: u16) -> Vec<String> {
    vec![
        host(port),
        format!("Origin: http://127.0.0.1:{port}"),
        "Sec-Fetch-Site: same-origin".into(),
    ]
}

async fn recv_sub(rx: &mut tokio::sync::broadcast::Receiver<IpcEvent>, name: &str) -> IpcEvent {
    timeout(Duration::from_secs(5), async {
        loop {
            let ev = rx.recv().await.unwrap();
            if ev.name == name {
                return ev;
            }
        }
    })
    .await
    .expect("event not received")
}

#[tokio::test]
async fn hostile_ws_upgrade_is_refused() {
    let env = start(Game::Poe1).await;
    let p = env.handle.port;
    for headers in [
        vec![host(p), "Origin: https://evil.com".to_string()],
        vec![host(p), "Origin: null".to_string()],
        vec![
            host(p),
            format!("Origin: http://127.0.0.1:{p}"),
            "Sec-Fetch-Site: cross-site".to_string(),
        ],
        vec![
            format!("Host: evil.com:{p}"),
            format!("Origin: http://evil.com:{p}"),
        ],
        vec![],
    ] {
        let (status, ws) = ws_handshake(p, &headers).await;
        assert_ne!(status, 101, "{headers:?}");
        assert_eq!(status, 403, "{headers:?}");
        assert!(ws.is_none());
    }
    assert_eq!(env.handle.client_count(), 0);
}

#[tokio::test]
async fn trusted_ws_events_both_ways() {
    let env = start(Game::Poe1).await;
    let p = env.handle.port;
    let mut sub = env.handle.subscribe();

    let (status, ws) = ws_handshake(p, &ws_headers(p)).await;
    assert_eq!(status, 101);
    let mut ws = ws.unwrap();

    // log history on connect
    let first = ws.recv_event().await.unwrap();
    assert_eq!(first.name, "MAIN->CLIENT::log-entry");
    assert!(first.payload["message"]
        .as_str()
        .unwrap()
        .contains("before connect"));

    // malformed messages are ignored, the connection survives
    ws.send_raw_text(b"not json").await;
    ws.send_raw_text(b"{\"payload\":1}").await;
    ws.send_raw_text(b"{{{").await;

    ws.send(
        "CLIENT->MAIN::used-recently",
        serde_json::json!({ "isOverlay": false }),
    )
    .await;
    let ev = recv_sub(&mut sub, "CLIENT->MAIN::used-recently").await;
    assert_eq!(ev.payload["isOverlay"], false);

    // core -> last-active client
    env.handle.send_event(
        Target::LastActive,
        IpcEvent::new("MAIN->CLIENT::item-text", serde_json::json!({ "x": 1 })),
    );
    let ev = ws.recv_named("MAIN->CLIENT::item-text").await.unwrap();
    assert_eq!(ev.payload["x"], 1);

    // new logger lines are forwarded
    env.logger.write("info [test] after connect");
    let ev = ws.recv_named("MAIN->CLIENT::log-entry").await.unwrap();
    assert!(ev.payload["message"]
        .as_str()
        .unwrap()
        .contains("after connect"));

    // server still serves HTTP
    assert_eq!(get(p, "/", &[host(p)]).await.status, 200);
}

#[tokio::test]
async fn save_config_writes_and_broadcasts() {
    let env = start(Game::Poe1).await;
    let p = env.handle.port;
    let mut sub = env.handle.subscribe();
    let (_, a) = ws_handshake(p, &ws_headers(p)).await;
    let (_, b) = ws_handshake(p, &ws_headers(p)).await;
    let (mut a, mut b) = (a.unwrap(), b.unwrap());

    let contents = r#"{"widgets":[],"overlayKey":"Shift + Space"}"#;
    a.send(
        "CLIENT->MAIN::save-config",
        serde_json::json!({ "contents": contents, "isTemporary": false }),
    )
    .await;

    // both clients get config-changed
    for ws in [&mut a, &mut b] {
        let ev = ws.recv_named("MAIN->CLIENT::config-changed").await.unwrap();
        assert_eq!(ev.payload["contents"], contents);
    }
    assert_eq!(
        std::fs::read_to_string(env.data_dir.join("config.json")).unwrap(),
        contents
    );
    // subscribers see the save-config event too
    let ev = recv_sub(&mut sub, "CLIENT->MAIN::save-config").await;
    assert_eq!(ev.payload["contents"], contents);

    // temporary saves go to config.json.tmp from now on
    a.send(
        "CLIENT->MAIN::save-config",
        serde_json::json!({ "contents": "tmp", "isTemporary": true }),
    )
    .await;
    a.recv_named("MAIN->CLIENT::config-changed").await.unwrap();
    assert_eq!(
        std::fs::read_to_string(env.data_dir.join("config.json.tmp")).unwrap(),
        "tmp"
    );
    assert_eq!(
        std::fs::read_to_string(env.data_dir.join("config.json")).unwrap(),
        contents
    );

    // /config now reads the file saves go to
    let res = get(p, "/config", &[host(p)]).await;
    let json: serde_json::Value = serde_json::from_slice(&res.body).unwrap();
    assert_eq!(json["contents"], "tmp");
}

#[tokio::test]
async fn close_leaves_one_client_last_active() {
    let env = start(Game::Poe1).await;
    let p = env.handle.port;
    let mut sub = env.handle.subscribe();
    let (_, overlay) = ws_handshake(p, &ws_headers(p)).await;
    let mut overlay = overlay.unwrap();
    overlay.recv_named("MAIN->CLIENT::log-entry").await.unwrap();
    let (_, browser_tab) = ws_handshake(p, &ws_headers(p)).await;
    let browser_tab = browser_tab.unwrap();
    timeout(Duration::from_secs(5), async {
        while env.handle.client_count() != 2 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();

    drop(browser_tab);
    let ev = recv_sub(&mut sub, "CLIENT->MAIN::used-recently").await;
    assert_eq!(ev.payload, serde_json::json!({ "isOverlay": true }));
    assert_eq!(env.handle.client_count(), 1);

    env.handle.send_event(
        Target::LastActive,
        IpcEvent::new("MAIN->CLIENT::ping", serde_json::json!(null)),
    );
    overlay.recv_named("MAIN->CLIENT::ping").await.unwrap();
}

#[tokio::test]
async fn oversized_ws_message_drops_connection_only() {
    let env = start(Game::Poe1).await;
    let p = env.handle.port;
    let (_, ws) = ws_handshake(p, &ws_headers(p)).await;
    let mut ws = ws.unwrap();
    ws.recv_named("MAIN->CLIENT::log-entry").await.unwrap();
    let big = vec![b'a'; server::MAX_WS_MESSAGE + 16];
    ws.send_raw_text(&big).await;
    // the connection ends (close frame or EOF), the server keeps working
    let mut closed = false;
    for _ in 0..4 {
        match ws.recv_frame().await {
            None => {
                closed = true;
                break;
            }
            Some((0x8, _)) => {
                closed = true;
                break;
            }
            Some(_) => {}
        }
    }
    assert!(closed);
    assert_eq!(get(p, "/", &[host(p)]).await.status, 200);
}
