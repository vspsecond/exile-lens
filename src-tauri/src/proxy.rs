//! AGENT B. Port of `main/src/proxy.ts` (both apps).
//!
//! `/proxy/<host>/<rest>` -> `https://<host>/<rest>` if `host` is allowed for
//! the game. Request: drop `sec-*`, `host`, `origin`, `content-length`
//! headers, set a browser-like user agent, keep a shared cookie store.
//! Response: pass status + headers through (incl. `x-rate-limit-*`), drop
//! `content-encoding` (body is decoded), strip `Partitioned` from `set-cookie`.

use crate::types::Game;

/// Allowed upstream hosts per game (`PROXY_HOSTS`).
pub fn allowed_hosts(game: Game) -> &'static [&'static str] {
    match game {
        Game::Poe1 => &[
            "www.pathofexile.com",
            "ru.pathofexile.com",
            "pathofexile.tw",
            "poe.kakaogames.com",
            "poe.ninja",
            "www.poeprices.info",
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
            "poe.ninja",
            "www.poeprices.info",
            // TODO(remove-ee2-api): upstream dev's price cache; remove once poe.ninja has a
            // combined PoE2 endpoint (see frontends/poe2/renderer/src/web/background/Prices.ts)
            "api.exiledexchange2.dev",
        ],
    }
}

pub fn is_allowed(game: Game, host: &str) -> bool {
    allowed_hosts(game).contains(&host)
}
