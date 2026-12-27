//! Port of `main/src/proxy.ts` (both apps).
//!
//! `/proxy/<host>/<rest>` -> `https://<host>/<rest>` if `host` is allowed for
//! the game (unknown host -> 403). Only https upstream; redirects are followed
//! only to allowed https hosts (anything else fails with 502).
//!
//! Request: drop `sec-*`, `host`, `origin`, `referer`, `content-length`,
//! `cookie`, `accept-encoding`, `user-agent` and hop-by-hop headers, set our
//! own user agent (`ExileLens/<version> (...; contact ...)`). Cookies come
//! only from the proxy's own cookie store (never from the page). Request
//! bodies are streamed and limited to [`MAX_REQUEST_BODY`].
//!
//! Response: pass status + headers through (incl. `x-rate-limit-*`). The body
//! is decoded by reqwest (which then drops `content-encoding` and
//! `content-length`) and streamed. `set-cookie` never reaches the page (the
//! cookies stay in the proxy's jar, so the `Partitioned` workaround of the TS
//! code is not needed), hop-by-hop headers and `content-length` are dropped.

use crate::logger::Logger;
use crate::types::Game;
use axum::body::Body;
use axum::extract::Request;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::StreamExt;
use reqwest::Url;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Largest request body forwarded upstream (trade search queries are a few KiB).
pub const MAX_REQUEST_BODY: u64 = 1024 * 1024;

const MAX_REDIRECTS: usize = 10;

/// Our own copy of poe.ninja's prices, for players whose provider blocks
/// poe.ninja (`.github/workflows/prices.yml`). Everyone's files are on this
/// host, so only the folder of the copy is allowed.
const PRICE_COPY_HOST: &str = "raw.githubusercontent.com";
const PRICE_COPY_PATH: &str = "/vspsecond/exile-lens/prices/";

/// Allowed upstream hosts per game (`PROXY_HOSTS`).
pub fn allowed_hosts(game: Game) -> &'static [&'static str] {
    match game {
        Game::Poe1 => &[
            "www.pathofexile.com",
            "ru.pathofexile.com",
            "pathofexile.tw",
            "poe.kakaogames.com",
            "poe.ninja",
            PRICE_COPY_HOST,
        ],
        Game::Poe2 => &[
            "www.pathofexile.com",
            "ru.pathofexile.com",
            "pathofexile.tw",
            "poe.kakaogames.com",
            "jp.pathofexile.com",
            "de.pathofexile.com",
            "es.pathofexile.com",
            "br.pathofexile.com",
            "fr.pathofexile.com",
            "th.pathofexile.com",
            "poe.ninja",
            // TODO(remove-ee2-api): upstream dev's price cache; remove once poe.ninja has a
            // combined PoE2 endpoint (see frontends/poe2/renderer/src/web/background/Prices.ts)
            "api.exiledexchange2.dev",
            PRICE_COPY_HOST,
        ],
    }
}

pub fn is_allowed(game: Game, host: &str) -> bool {
    allowed_hosts(game).contains(&host)
}

/// User agent sent upstream. GGG asks tools that use its APIs to identify
/// themselves plainly with a way to contact the developer, so this is not a
/// browser string. Checked to work with the PoE 1/2 trade APIs (incl. the
/// exchange search), poe.ninja and api.exiledexchange2.dev.
pub fn user_agent(version: &str) -> String {
    format!(
        "ExileLens/{version} (PoE price checker; fork of Awakened PoE Trade and \
         Exiled Exchange 2; contact: github.com/vspsecond)"
    )
}

/// Maps the request target (`/proxy/<host>/<rest>?<query>`, raw, not decoded)
/// to the upstream URL. `Err(403)` for hosts that are not allowed, `Err(400)`
/// for anything malformed.
pub fn target_url(game: Game, path_and_query: &str) -> Result<Url, StatusCode> {
    let rest = path_and_query
        .strip_prefix("/proxy/")
        .ok_or(StatusCode::NOT_FOUND)?;
    let split = rest.find(['/', '?']).unwrap_or(rest.len());
    let (host, tail) = rest.split_at(split);
    if !is_allowed(game, host) {
        return Err(StatusCode::FORBIDDEN);
    }
    let url = if tail.starts_with('/') {
        format!("https://{host}{tail}")
    } else {
        format!("https://{host}/{tail}")
    };
    let url = Url::parse(&url).map_err(|_| StatusCode::BAD_REQUEST)?;
    // defence in depth: the parsed URL must still point at the allowed host
    if url.scheme() != "https"
        || url.host_str() != Some(host)
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    if !path_allowed(&url) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(url)
}

/// `url` is parsed, so `..` in its path is already resolved.
fn path_allowed(url: &Url) -> bool {
    url.host_str() != Some(PRICE_COPY_HOST) || url.path().starts_with(PRICE_COPY_PATH)
}

/// Redirect targets the proxy may follow.
pub fn redirect_allowed(game: Game, url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|h| is_allowed(game, h))
        && path_allowed(url)
}

fn is_hop_by_hop(name: &str) -> bool {
    matches!(
        name,
        "connection"
            | "keep-alive"
            | "proxy-connection"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
    )
}

/// Request headers (lowercase names) that are passed upstream.
pub fn forward_request_header(name: &str) -> bool {
    !(name.starts_with("sec-")
        || is_hop_by_hop(name)
        || matches!(
            name,
            "host"
                | "origin"
                | "referer"
                | "content-length"
                | "cookie"
                | "cookie2"
                | "user-agent"
                | "accept-encoding"
                | "expect"
                | "forwarded"
                | "via"
                | "x-forwarded-for"
                | "x-forwarded-host"
                | "x-forwarded-proto"
                | "x-real-ip"
        ))
}

/// Response headers (lowercase names) that are passed to the page.
pub fn forward_response_header(name: &str) -> bool {
    !(is_hop_by_hop(name)
        || matches!(
            name,
            "set-cookie"
                | "set-cookie2"
                | "content-length"
                | "alt-svc"
                | "strict-transport-security"
        ))
}

pub struct Proxy {
    game: Game,
    client: reqwest::Client,
    logger: Arc<Logger>,
}

impl Proxy {
    pub fn new(game: Game, version: &str, logger: Arc<Logger>) -> anyhow::Result<Self> {
        let policy = reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() >= MAX_REDIRECTS {
                attempt.error("too many redirects")
            } else if redirect_allowed(game, attempt.url()) {
                attempt.follow()
            } else {
                attempt.error("redirect to a host that is not allowed")
            }
        });
        let client = reqwest::Client::builder()
            .user_agent(user_agent(version))
            .cookie_store(true)
            .redirect(policy)
            .https_only(true)
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(60))
            .build()?;
        Ok(Self {
            game,
            client,
            logger,
        })
    }

    pub fn game(&self) -> Game {
        self.game
    }

    /// Handles one `/proxy/...` request (the caller has already checked trust).
    pub async fn forward(&self, req: Request) -> Response {
        let target = req
            .uri()
            .path_and_query()
            .map(|pq| pq.as_str())
            .unwrap_or("/");
        let url = match target_url(self.game, target) {
            Ok(url) => url,
            Err(status) => return status.into_response(),
        };
        let host = url.host_str().unwrap_or_default().to_string();
        let path_for_log = url.path().to_string();

        let (parts, body) = req.into_parts();

        let declared_len = match parts.headers.get(header::CONTENT_LENGTH) {
            None => None,
            Some(v) => match v.to_str().ok().and_then(|s| s.trim().parse::<u64>().ok()) {
                Some(n) => Some(n),
                None => return StatusCode::BAD_REQUEST.into_response(),
            },
        };
        if declared_len.is_some_and(|n| n > MAX_REQUEST_BODY) {
            return StatusCode::PAYLOAD_TOO_LARGE.into_response();
        }
        let chunked = parts.headers.contains_key(header::TRANSFER_ENCODING);

        let mut headers = HeaderMap::new();
        for (name, value) in &parts.headers {
            if forward_request_header(name.as_str()) {
                headers.append(name.clone(), value.clone());
            }
        }

        let mut upstream = self.client.request(parts.method.clone(), url);
        let too_large = Arc::new(AtomicBool::new(false));
        let has_body = match declared_len {
            Some(n) => n > 0,
            None => chunked && parts.method != Method::GET && parts.method != Method::HEAD,
        };
        if has_body {
            if let Some(n) = declared_len {
                headers.insert(header::CONTENT_LENGTH, HeaderValue::from(n));
            }
            let flag = too_large.clone();
            let mut seen: u64 = 0;
            type BoxError = Box<dyn std::error::Error + Send + Sync>;
            let stream =
                body.into_data_stream()
                    .map(move |chunk| -> Result<axum::body::Bytes, BoxError> {
                        let chunk = chunk.map_err(|e| -> BoxError { Box::new(e) })?;
                        seen += chunk.len() as u64;
                        if seen > MAX_REQUEST_BODY {
                            flag.store(true, Ordering::Relaxed);
                            return Err(BoxError::from("request body too large"));
                        }
                        Ok(chunk)
                    });
            upstream = upstream.body(reqwest::Body::wrap_stream(stream));
        }
        upstream = upstream.headers(headers);

        let started = std::time::Instant::now();
        log::info!("[proxy] -> {} {host}{path_for_log}", parts.method);
        let res = upstream.send().await;
        log::info!(
            "[proxy] <- {host}{path_for_log}: {} after {} ms",
            res.as_ref()
                .map(|r| r.status().as_u16().to_string())
                .unwrap_or_else(|e| e.to_string()),
            started.elapsed().as_millis()
        );
        let res = match res {
            Ok(res) => res,
            Err(err) => {
                if too_large.load(Ordering::Relaxed) {
                    return StatusCode::PAYLOAD_TOO_LARGE.into_response();
                }
                self.logger.write(&format!(
                    "error [cors-proxy] {} ({host})",
                    error_chain(&err)
                ));
                let status = if err.is_timeout() {
                    StatusCode::GATEWAY_TIMEOUT
                } else {
                    StatusCode::BAD_GATEWAY
                };
                return status.into_response();
            }
        };

        let mut response = Response::builder().status(res.status());
        if let Some(out) = response.headers_mut() {
            copy_response_headers(res.headers(), out);
        }
        // Read the whole (small) body before answering. A streamed body was
        // only delivered to the WebView when something else woke the app
        // (price checks hung until a click or key press).
        let body = match read_body_limited(res, MAX_RESPONSE_BODY).await {
            Ok(body) => body,
            Err(err) => {
                self.logger
                    .write(&format!("error [cors-proxy] {err} ({host})"));
                return StatusCode::BAD_GATEWAY.into_response();
            }
        };
        log::info!(
            "[proxy] body {host}{path_for_log}: {} bytes after {} ms",
            body.len(),
            started.elapsed().as_millis()
        );
        response
            .body(Body::from(body))
            .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
    }
}

/// Largest upstream answer passed on (poe.ninja's dense overview is ~5 MB).
pub const MAX_RESPONSE_BODY: usize = 64 * 1024 * 1024;

async fn read_body_limited(
    res: reqwest::Response,
    limit: usize,
) -> Result<axum::body::Bytes, String> {
    if res.content_length().is_some_and(|n| n as usize > limit) {
        return Err("response too large".into());
    }
    let mut buf = Vec::new();
    let mut stream = res.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| error_chain(&e))?;
        if buf.len() + chunk.len() > limit {
            return Err("response too large".into());
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf.into())
}

fn copy_response_headers(from: &HeaderMap, to: &mut HeaderMap) {
    for (name, value) in from {
        if forward_response_header(name.as_str()) {
            to.append(name.clone(), value.clone());
        }
    }
}

fn error_chain(err: &dyn std::error::Error) -> String {
    let mut msg = err.to_string();
    let mut source = err.source();
    while let Some(s) = source {
        msg.push_str(": ");
        msg.push_str(&s.to_string());
        source = s.source();
    }
    msg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_url_rejects() {
        let forbidden = [
            "/proxy/evil.com/x",
            "/proxy/api.exiledexchange2.dev/x", // PoE 2 only
            "/proxy/www.pathofexile.com:8443/x",
            "/proxy/www.pathofexile.com@evil.com/x",
            "/proxy/user@www.pathofexile.com/x",
            "/proxy/www.pathofexile.com.evil.com/x",
            "/proxy/WWW.PATHOFEXILE.COM/x",
            "/proxy/www.pathofexile.com%2fevil/x",
            "/proxy/www.pathofexile.com\\@evil.com/x",
            "/proxy/127.0.0.1/x",
            "/proxy//x",
        ];
        for t in forbidden {
            assert_eq!(
                target_url(Game::Poe1, t).unwrap_err(),
                StatusCode::FORBIDDEN,
                "{t}"
            );
        }
        assert_eq!(
            target_url(Game::Poe1, "/config").unwrap_err(),
            StatusCode::NOT_FOUND
        );
        // path tricks stay on the allowed host
        let u = target_url(Game::Poe1, "/proxy/poe.ninja/@evil.com/../x").unwrap();
        assert_eq!(u.host_str(), Some("poe.ninja"));
        let u = target_url(Game::Poe1, "/proxy/poe.ninja/\\\\evil.com/x").unwrap();
        assert_eq!(u.host_str(), Some("poe.ninja"));
        let u = target_url(Game::Poe1, "/proxy/poe.ninja//evil.com/x").unwrap();
        assert_eq!(u.host_str(), Some("poe.ninja"));
    }

    #[test]
    fn only_our_price_copy_on_github() {
        for game in [Game::Poe1, Game::Poe2] {
            let ok = "/proxy/raw.githubusercontent.com/vspsecond/exile-lens/prices/poe2/New%20League.json";
            assert!(target_url(game, ok).is_ok());
            for bad in [
                "/proxy/raw.githubusercontent.com/",
                "/proxy/raw.githubusercontent.com/someone/else/prices/x.json",
                "/proxy/raw.githubusercontent.com/vspsecond/exile-lens/prices/../../../someone/x",
                "/proxy/raw.githubusercontent.com/vspsecond/exile-lens/prices/%2e%2e/main/x",
            ] {
                assert_eq!(
                    target_url(game, bad).unwrap_err(),
                    StatusCode::FORBIDDEN,
                    "{bad}"
                );
            }
        }
        let bad = Url::parse("https://raw.githubusercontent.com/someone/else/x").unwrap();
        assert!(!redirect_allowed(Game::Poe1, &bad));
    }

    #[test]
    fn redirects() {
        let ok = Url::parse("https://www.pathofexile.com/trade").unwrap();
        assert!(redirect_allowed(Game::Poe1, &ok));
        for bad in [
            "http://www.pathofexile.com/trade",
            "https://evil.com/",
            "https://www.pathofexile.com:444/",
            "https://u:p@www.pathofexile.com/",
            "file:///C:/Windows/win.ini",
        ] {
            assert!(
                !redirect_allowed(Game::Poe1, &Url::parse(bad).unwrap()),
                "{bad}"
            );
        }
    }

    #[test]
    fn header_filters() {
        for h in [
            "sec-fetch-site",
            "sec-ch-ua",
            "host",
            "origin",
            "referer",
            "content-length",
            "cookie",
            "user-agent",
            "accept-encoding",
            "connection",
            "transfer-encoding",
        ] {
            assert!(!forward_request_header(h), "{h}");
        }
        for h in [
            "content-type",
            "accept",
            "accept-language",
            "x-requested-with",
        ] {
            assert!(forward_request_header(h), "{h}");
        }
        for h in [
            "set-cookie",
            "transfer-encoding",
            "content-length",
            "connection",
        ] {
            assert!(!forward_response_header(h), "{h}");
        }
        for h in [
            "x-rate-limit-policy",
            "x-rate-limit-rules",
            "x-rate-limit-ip",
            "x-rate-limit-ip-state",
            "x-rate-limit-account",
            "x-rate-limit-account-state",
            "retry-after",
            "content-type",
            "content-encoding",
        ] {
            assert!(forward_response_header(h), "{h}");
        }
    }

    #[test]
    fn ua_identifies_the_app_and_a_contact() {
        let ua = user_agent("1.2.3");
        assert_eq!(
            ua,
            "ExileLens/1.2.3 (PoE price checker; fork of Awakened PoE Trade and \
             Exiled Exchange 2; contact: github.com/vspsecond)"
        );
        assert!(!ua.contains("Mozilla"), "must not pose as a browser");
    }
}
