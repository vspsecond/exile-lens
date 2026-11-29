//! AGENT C. Port of `main/src/shortcuts/HostClipboard.ts` (PoE 2 version adds
//! `initial_delay` before the first poll).
//!
//! Order matters (fixed in the Electron 45 port):
//!   read_item_text: save current text; if it is a PoE item, clear it; ONLY THEN
//!   call `press_copy_keys`; poll every 48 ms up to 500 ms for an item text;
//!   restore the saved text if `restore_clipboard`.
//!   restore_shortly: save text, run the closure (which writes text then
//!   presses paste keys), restore after 120 ms; throttled like the TS code.
//!
//! Clipboard contents are never logged.

use crate::logger::Logger;
use crate::types::Game;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;

const POLL_DELAY: u64 = 48;
const POLL_LIMIT: u64 = 500;
// PoE must read clipboard within this timeframe, after that we restore
// clipboard. If the game lagged for some reason, it will read wrong content
// (= restored clipboard, potentially containing a password).
const RESTORE_AFTER: u64 = 120;

/// Raw clipboard access (text only). The system implementation retries while
/// another process holds the clipboard open.
pub(crate) trait ClipboardBackend: Send + Sync {
    /// Current text; `""` when the clipboard holds no text (like Electron).
    fn read(&self) -> anyhow::Result<String>;
    fn write(&self, text: &str) -> anyhow::Result<()>;
}

struct SystemClipboard;

#[cfg(windows)]
mod sys {
    use clipboard_win::{formats, raw, Clipboard};

    /// OpenClipboard fails while another process has it open (e.g. the game
    /// writing the item text). clipboard-win sleeps 5 ms between attempts.
    const OPEN_ATTEMPTS: usize = 10;
    /// Extra outer retries for failures after the clipboard was opened.
    const OP_ATTEMPTS: usize = 3;

    fn retry<T>(mut op: impl FnMut() -> Result<T, clipboard_win::ErrorCode>) -> anyhow::Result<T> {
        let mut last = None;
        for attempt in 0..OP_ATTEMPTS {
            match op() {
                Ok(v) => return Ok(v),
                Err(e) => last = Some(e),
            }
            if attempt + 1 < OP_ATTEMPTS {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        Err(anyhow::anyhow!(
            "clipboard unavailable: {}",
            last.map(|e| e.to_string()).unwrap_or_default()
        ))
    }

    pub fn read() -> anyhow::Result<String> {
        retry(|| {
            let _clip = Clipboard::new_attempts(OPEN_ATTEMPTS)?;
            if !raw::is_format_avail(formats::CF_UNICODETEXT) {
                return Ok(String::new());
            }
            let mut out = Vec::new();
            raw::get_string(&mut out)?;
            Ok(String::from_utf8_lossy(&out).into_owned())
        })
    }

    pub fn write(text: &str) -> anyhow::Result<()> {
        retry(|| {
            let _clip = Clipboard::new_attempts(OPEN_ATTEMPTS)?;
            // empties the clipboard first, like Electron's writeText
            raw::set_string(text)
        })
    }
}

#[cfg(not(windows))]
mod sys {
    pub fn read() -> anyhow::Result<String> {
        anyhow::bail!("clipboard is only supported on Windows")
    }
    pub fn write(_text: &str) -> anyhow::Result<()> {
        anyhow::bail!("clipboard is only supported on Windows")
    }
}

impl ClipboardBackend for SystemClipboard {
    fn read(&self) -> anyhow::Result<String> {
        sys::read()
    }
    fn write(&self, text: &str) -> anyhow::Result<()> {
        sys::write(text)
    }
}

type PollResult = Option<Result<String, String>>;

struct Inner {
    backend: Box<dyn ClipboardBackend>,
    logger: Arc<Logger>,
    /// `None` = accept item texts of both games.
    game: Option<Game>,
    should_restore: AtomicBool,
    initial_delay: AtomicU64,
    elapsed: AtomicU64,
    /// Pending poll (`pollPromise`): resolves to `Some(result)`.
    poll: Mutex<Option<watch::Receiver<PollResult>>>,
    is_restored: AtomicBool,
}

impl Inner {
    fn is_item(&self, text: &str) -> bool {
        match self.game {
            Some(game) => is_poe_item_for(game, text),
            None => is_poe_item(text),
        }
    }
}

pub struct HostClipboard {
    inner: Arc<Inner>,
}

impl HostClipboard {
    /// Accepts item texts of both games. Prefer [`HostClipboard::for_game`].
    pub fn new(logger: Arc<Logger>) -> Self {
        Self::with_backend(None, logger, Box::new(SystemClipboard))
    }

    /// Item detection and first-poll delay of `game` (PoE 1 always waits
    /// 48 ms before the first poll and ignores `update_delay`).
    pub fn for_game(game: Game, logger: Arc<Logger>) -> Self {
        Self::with_backend(Some(game), logger, Box::new(SystemClipboard))
    }

    pub(crate) fn with_backend(
        game: Option<Game>,
        logger: Arc<Logger>,
        backend: Box<dyn ClipboardBackend>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                backend,
                logger,
                game,
                should_restore: AtomicBool::new(false),
                initial_delay: AtomicU64::new(POLL_DELAY),
                elapsed: AtomicU64::new(0),
                poll: Mutex::new(None),
                is_restored: AtomicBool::new(true),
            }),
        }
    }

    pub fn update_options(&self, restore_clipboard: bool) {
        self.inner
            .should_restore
            .store(restore_clipboard, Ordering::SeqCst);
    }

    /// PoE 2 `initialDelay` in ms (0 for PoE 1). Ignored for a PoE 1 clipboard,
    /// which keeps the 48 ms first-poll delay of its `HostClipboard.ts`.
    pub fn update_delay(&self, ms: u64) {
        if self.inner.game != Some(Game::Poe1) {
            self.inner.initial_delay.store(ms, Ordering::SeqCst);
        }
    }

    pub fn is_polling(&self) -> bool {
        self.inner.poll.lock().is_some()
    }

    /// `press_copy_keys` is called once the clipboard is prepared, so the game
    /// never copies the item before we clear the old item text. Must be called
    /// from within a tokio runtime (the poll runs on a spawned task).
    pub async fn read_item_text<F: FnOnce() + Send>(
        &self,
        press_copy_keys: F,
    ) -> anyhow::Result<String> {
        let inner = &self.inner;
        inner.elapsed.store(0, Ordering::SeqCst);

        // check-and-set under one lock so two concurrent calls share one poll
        let pending = {
            let mut poll = inner.poll.lock();
            match poll.as_ref() {
                Some(rx) => Err(rx.clone()),
                None => {
                    let (tx, rx) = watch::channel::<PollResult>(None);
                    *poll = Some(rx.clone());
                    Ok((tx, rx))
                }
            }
        };
        let (tx, rx) = match pending {
            Ok(new_poll) => new_poll,
            Err(existing) => {
                press_copy_keys();
                return wait_poll(existing).await;
            }
        };

        let prepared = (|| -> anyhow::Result<String> {
            let text_before = inner.backend.read()?;
            if inner.is_item(&text_before) {
                inner.backend.write("")?;
                Ok(String::new())
            } else {
                Ok(text_before)
            }
        })();
        let text_before = match prepared {
            Ok(text) => text,
            Err(err) => {
                *inner.poll.lock() = None;
                let _ = tx.send(Some(Err(err.to_string())));
                return Err(err);
            }
        };

        press_copy_keys();

        let first_delay = inner.initial_delay.load(Ordering::SeqCst);
        let task_inner = inner.clone();
        tokio::spawn(async move {
            let inner = task_inner;
            tokio::time::sleep(Duration::from_millis(first_delay)).await;
            loop {
                // a busy clipboard counts as "no item yet"
                let text_after = inner.backend.read().unwrap_or_default();
                if inner.is_item(&text_after) {
                    if inner.should_restore.load(Ordering::SeqCst) {
                        let _ = inner.backend.write(&text_before);
                    }
                    *inner.poll.lock() = None;
                    let _ = tx.send(Some(Ok(text_after)));
                    return;
                }
                let elapsed = inner.elapsed.fetch_add(POLL_DELAY, Ordering::SeqCst) + POLL_DELAY;
                if elapsed < POLL_LIMIT {
                    tokio::time::sleep(Duration::from_millis(POLL_DELAY)).await;
                } else {
                    if inner.should_restore.load(Ordering::SeqCst) {
                        let _ = inner.backend.write(&text_before);
                    }
                    *inner.poll.lock() = None;
                    inner
                        .logger
                        .write("warn [ClipboardPoller] No item text found.");
                    let _ = tx.send(Some(Err("Reading clipboard timed out".into())));
                    return;
                }
            }
        });

        wait_poll(rx).await
    }

    /// Port of `restoreShortly`: save the clipboard text, run `cb` (which
    /// writes the text and presses the paste keys), then restore the saved
    /// text after 120 ms if `restore_clipboard`. While a restore is pending,
    /// further calls are dropped without running `cb` (throttle against
    /// "Too many actions" disconnects). Must be called within a tokio runtime.
    pub async fn restore_shortly<F>(&self, cb: F)
    where
        F: FnOnce(&HostClipboard) -> anyhow::Result<()> + Send,
    {
        let inner = &self.inner;
        if inner
            .is_restored
            .compare_exchange(true, false, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }

        let saved = match inner.backend.read() {
            Ok(text) => text,
            Err(_) => {
                inner.is_restored.store(true, Ordering::SeqCst);
                return;
            }
        };
        if cb(self).is_err() {
            inner.is_restored.store(true, Ordering::SeqCst);
            return;
        }
        let inner = inner.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(RESTORE_AFTER)).await;
            if inner.should_restore.load(Ordering::SeqCst) {
                let _ = inner.backend.write(&saved);
            }
            inner.is_restored.store(true, Ordering::SeqCst);
        });
    }

    /// `None` if the clipboard could not be opened; `Some("")` if it holds no text.
    pub fn read_text(&self) -> Option<String> {
        self.inner.backend.read().ok()
    }

    pub fn write_text(&self, text: &str) -> anyhow::Result<()> {
        self.inner.backend.write(text)
    }
}

async fn wait_poll(mut rx: watch::Receiver<PollResult>) -> anyhow::Result<String> {
    let result = match rx.wait_for(Option::is_some).await {
        Ok(v) => v.clone(),
        Err(_) => Some(Err("Clipboard poll was cancelled".into())),
    };
    match result {
        Some(Ok(text)) => Ok(text),
        Some(Err(msg)) => Err(anyhow::anyhow!(msg)),
        None => Err(anyhow::anyhow!("Clipboard poll was cancelled")),
    }
}

/// `firstLine` of `LANGUAGE_DETECTOR`, PoE 1 (`awakened-poe-trade`).
const POE1_FIRST_LINES: &[&str] = &[
    "Item Class: ",        // en
    "Класс предмета: ",    // ru
    "Classe d'objet: ",    // fr
    "Gegenstandsklasse: ", // de
    "Classe do Item: ",    // pt
    "Clase de objeto: ",   // es
    "ชนิดไอเทม: ",          // th
    "아이템 종류: ",       // ko
    "物品種類: ",          // cmn-Hant
    "物品类别: ",          // cmn-Hans
];

/// `(firstLine, uncutSkillGemLine)` of `LANGUAGE_DETECTOR`, PoE 2 (`exiled-exchange-2`).
const POE2_LINES: &[(&str, &str)] = &[
    ("Item Class: ", "Rarity: "),            // en
    ("Класс предмета: ", "Редкость: "),      // ru
    ("Classe d'objet: ", "Rareté: "),        // fr
    ("Gegenstandsklasse: ", "Seltenheit: "), // de
    ("Classe do Item: ", "Raridade: "),      // pt
    ("Clase de objeto: ", "Rareza: "),       // es
    ("ชนิดไอเทม: ", "Rarity: "),              // th
    ("아이템 종류: ", "아이템 희귀도: "),    // ko
    ("物品種類: ", "稀有度: "),              // cmn-Hant
    ("物品类别: ", "Rarity: "),              // cmn-Hans
    ("アイテムクラス: ", "レアリティ: "),    // ja
];

/// Port of `isPoeItem` for one game.
pub fn is_poe_item_for(game: Game, text: &str) -> bool {
    match game {
        Game::Poe1 => POE1_FIRST_LINES.iter().any(|l| text.starts_with(l)),
        Game::Poe2 => POE2_LINES
            .iter()
            .any(|(first, uncut)| text.starts_with(first) || text.starts_with(uncut)),
    }
}

/// Port of `isPoeItem` (PoE 1 and PoE 2 item text headers, all languages).
pub fn is_poe_item(text: &str) -> bool {
    is_poe_item_for(Game::Poe1, text) || is_poe_item_for(Game::Poe2, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const POE1_ITEM: &str = "Item Class: Body Armours\r\nRarity: Rare\r\nDread Shell\r\nVaal Regalia\r\n--------\r\nEnergy Shield: 200\r\n";
    const POE1_RU: &str = "Класс предмета: Перчатки\nРедкость: Редкий\n";
    const POE2_ITEM: &str = "Item Class: Quarterstaves\nRarity: Magic\nAcrobat's Wrapped Quarterstaff\n--------\nPhysical Damage: 7-14\n";
    const POE2_UNCUT_GEM: &str = "Rarity: Currency\nUncut Skill Gem\n--------\nLevel: 18\n";
    const POE2_JA: &str = "アイテムクラス: 両手剣\nレアリティ: レア\n";
    const POE2_KO_GEM: &str = "아이템 희귀도: 화폐\n";

    #[test]
    fn detects_items() {
        assert!(is_poe_item_for(Game::Poe1, POE1_ITEM));
        assert!(is_poe_item_for(Game::Poe1, POE1_RU));
        assert!(is_poe_item_for(Game::Poe1, "Gegenstandsklasse: Ringe\n"));
        assert!(is_poe_item_for(Game::Poe1, "物品类别: 戒指\n"));
        assert!(is_poe_item_for(Game::Poe2, POE2_ITEM));
        assert!(is_poe_item_for(Game::Poe2, POE2_UNCUT_GEM));
        assert!(is_poe_item_for(Game::Poe2, POE2_JA));
        assert!(is_poe_item_for(Game::Poe2, POE2_KO_GEM));
        assert!(is_poe_item_for(Game::Poe2, "Rareté: Normal\n"));
        // PoE 1 detector has no "Rarity:" or Japanese header.
        assert!(!is_poe_item_for(Game::Poe1, POE2_UNCUT_GEM));
        assert!(!is_poe_item_for(Game::Poe1, POE2_JA));
        // union
        assert!(is_poe_item(POE1_ITEM) && is_poe_item(POE2_UNCUT_GEM) && is_poe_item(POE2_JA));
    }

    #[test]
    fn rejects_non_items() {
        for text in [
            "",
            "hello world",
            " Item Class: Rings",
            "item class: Rings",
            "Item Class:Rings",
            "@SomePlayer Hi, I would like to buy your Dread Shell",
            "Rarity:Rare",
            "\u{feff}Item Class: Rings",
        ] {
            assert!(!is_poe_item(text), "{text:?}");
            assert!(!is_poe_item_for(Game::Poe1, text), "{text:?}");
            assert!(!is_poe_item_for(Game::Poe2, text), "{text:?}");
        }
    }

    /// In-memory clipboard. `on_read` hooks let a test simulate the game
    /// writing the item text.
    #[derive(Default)]
    struct Mock {
        text: Mutex<String>,
        log: Mutex<Vec<String>>,
        fail_read: AtomicBool,
    }

    struct MockBackend(Arc<Mock>);

    impl ClipboardBackend for MockBackend {
        fn read(&self) -> anyhow::Result<String> {
            if self.0.fail_read.load(Ordering::SeqCst) {
                anyhow::bail!("busy");
            }
            self.0.log.lock().push("read".into());
            Ok(self.0.text.lock().clone())
        }
        fn write(&self, text: &str) -> anyhow::Result<()> {
            self.0.log.lock().push(format!("write:{text}"));
            *self.0.text.lock() = text.to_string();
            Ok(())
        }
    }

    fn make(game: Option<Game>, initial: &str) -> (Arc<HostClipboard>, Arc<Mock>, Arc<Logger>) {
        let mock = Arc::new(Mock::default());
        *mock.text.lock() = initial.to_string();
        let logger = Logger::new();
        let clip =
            HostClipboard::with_backend(game, logger.clone(), Box::new(MockBackend(mock.clone())));
        (Arc::new(clip), mock, logger)
    }

    #[tokio::test(start_paused = true)]
    async fn read_item_clears_old_item_before_pressing_and_restores() {
        let (clip, mock, _) = make(Some(Game::Poe1), POE1_RU);
        clip.update_options(true);
        let m = mock.clone();
        let text = clip
            .read_item_text(move || {
                // the old item text must already be gone
                assert_eq!(*m.text.lock(), "");
                m.log.lock().push("press".into());
                *m.text.lock() = POE1_ITEM.to_string();
            })
            .await
            .unwrap();
        assert_eq!(text, POE1_ITEM);
        let log = mock.log.lock().clone();
        assert_eq!(&log[..3], &["read", "write:", "press"]);
        // restored to "" (the saved text was an item, so it was dropped)
        assert_eq!(log.last().unwrap(), "write:");
        assert!(!clip.is_polling());
    }

    #[tokio::test(start_paused = true)]
    async fn read_item_restores_user_text() {
        let (clip, mock, _) = make(Some(Game::Poe2), "secret");
        clip.update_options(true);
        let m = mock.clone();
        let text = clip
            .read_item_text(move || *m.text.lock() = POE2_UNCUT_GEM.to_string())
            .await
            .unwrap();
        assert_eq!(text, POE2_UNCUT_GEM);
        assert_eq!(*mock.text.lock(), "secret");
        // non-item text is not cleared before pressing
        assert_eq!(mock.log.lock()[1], "read");
    }

    #[tokio::test(start_paused = true)]
    async fn read_item_without_restore_keeps_item() {
        let (clip, mock, _) = make(Some(Game::Poe1), "secret");
        let m = mock.clone();
        clip.read_item_text(move || *m.text.lock() = POE1_ITEM.to_string())
            .await
            .unwrap();
        assert_eq!(*mock.text.lock(), POE1_ITEM);
    }

    #[tokio::test(start_paused = true)]
    async fn read_item_times_out() {
        let (clip, mock, logger) = make(Some(Game::Poe1), "secret");
        clip.update_options(true);
        let start = tokio::time::Instant::now();
        let m = mock.clone();
        let err = clip
            .read_item_text(move || *m.text.lock() = "not an item".into())
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "Reading clipboard timed out");
        // first poll at 48 ms, then 48 ms apart until elapsed reaches 500
        let ms = start.elapsed().as_millis();
        assert!((528..=560).contains(&ms), "{ms}");
        assert_eq!(*mock.text.lock(), "secret");
        assert_eq!(
            logger.history(),
            "warn [ClipboardPoller] No item text found.\n"
        );
        assert!(!clip.is_polling());
    }

    #[tokio::test(start_paused = true)]
    async fn poe2_initial_delay() {
        let (clip, mock, _) = make(Some(Game::Poe2), "");
        clip.update_delay(200);
        let m = mock.clone();
        let start = tokio::time::Instant::now();
        clip.read_item_text(move || *m.text.lock() = POE2_ITEM.to_string())
            .await
            .unwrap();
        assert_eq!(start.elapsed().as_millis(), 200);

        // PoE 1 ignores update_delay
        let (clip, mock, _) = make(Some(Game::Poe1), "");
        clip.update_delay(0);
        let m = mock.clone();
        let start = tokio::time::Instant::now();
        clip.read_item_text(move || *m.text.lock() = POE1_ITEM.to_string())
            .await
            .unwrap();
        assert_eq!(start.elapsed().as_millis(), 48);
    }

    #[tokio::test(start_paused = true)]
    async fn second_call_shares_poll() {
        let (clip, mock, _) = make(Some(Game::Poe1), "");
        let presses = Arc::new(AtomicU64::new(0));
        let p1 = presses.clone();
        let c1 = clip.clone();
        let first = tokio::spawn(async move {
            c1.read_item_text(move || {
                p1.fetch_add(1, Ordering::SeqCst);
            })
            .await
        });
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(clip.is_polling());
        let m = mock.clone();
        let p2 = presses.clone();
        let second = clip
            .read_item_text(move || {
                p2.fetch_add(1, Ordering::SeqCst);
                *m.text.lock() = POE1_ITEM.to_string();
            })
            .await
            .unwrap();
        assert_eq!(second, POE1_ITEM);
        assert_eq!(first.await.unwrap().unwrap(), POE1_ITEM);
        assert_eq!(presses.load(Ordering::SeqCst), 2);
        // only one "prepare" read + write happened (the second call just pressed keys)
        assert_eq!(
            mock.log
                .lock()
                .iter()
                .filter(|l| l.starts_with("write"))
                .count(),
            0
        );
    }

    #[tokio::test(start_paused = true)]
    async fn read_failure_does_not_press() {
        let (clip, mock, _) = make(Some(Game::Poe1), "");
        mock.fail_read.store(true, Ordering::SeqCst);
        let pressed = Arc::new(AtomicBool::new(false));
        let p = pressed.clone();
        assert!(clip
            .read_item_text(move || p.store(true, Ordering::SeqCst))
            .await
            .is_err());
        assert!(!pressed.load(Ordering::SeqCst));
        assert!(!clip.is_polling());
    }

    #[tokio::test(start_paused = true)]
    async fn restore_shortly_writes_then_restores_and_throttles() {
        let (clip, mock, _) = make(Some(Game::Poe1), "saved");
        clip.update_options(true);
        clip.restore_shortly(|c| c.write_text("/hideout")).await;
        assert_eq!(*mock.text.lock(), "/hideout");
        // throttled while the restore is pending: callback not run
        let ran = AtomicBool::new(false);
        clip.restore_shortly(|_| {
            ran.store(true, Ordering::SeqCst);
            Ok(())
        })
        .await;
        assert!(!ran.load(Ordering::SeqCst));
        tokio::time::sleep(Duration::from_millis(119)).await;
        assert_eq!(*mock.text.lock(), "/hideout");
        tokio::time::sleep(Duration::from_millis(5)).await;
        assert_eq!(*mock.text.lock(), "saved");
        // free again
        clip.restore_shortly(|_| {
            ran.store(true, Ordering::SeqCst);
            Ok(())
        })
        .await;
        assert!(ran.load(Ordering::SeqCst));
    }

    #[tokio::test(start_paused = true)]
    async fn restore_shortly_without_restore_still_throttles() {
        let (clip, mock, _) = make(Some(Game::Poe1), "saved");
        clip.restore_shortly(|c| c.write_text("hi")).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(*mock.text.lock(), "hi");
    }
}
