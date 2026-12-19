//! Port of `main/src/shortcuts/HostClipboard.ts` (PoE 2 version adds
//! `initial_delay` before the first poll).
//!
//! Order matters (fixed in the Electron 45 port):
//!   read_item_text: save the clipboard; if it is a PoE item, clear it; ONLY
//!   THEN call `press_copy_keys`; poll every 48 ms up to 500 ms for an item
//!   text; put the saved content back (always: the game has finished with the
//!   clipboard, so nothing can go wrong; upstream only does it as an option).
//!   restore_shortly: save the clipboard, run the closure (which writes text
//!   then presses paste keys), restore after 120 ms only if `restore_clipboard`
//!   (off by default: a game that lags could paste the restored content into
//!   the chat); throttled like the TS code.
//!
//! Text, pictures and copied files are kept; a text loses its formatting.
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

/// What was on the clipboard before we used it.
#[derive(Clone)]
pub(crate) enum Saved {
    Nothing,
    Text(String),
    /// A picture or copied files: Win32 format + its bytes.
    Data(Vec<(u32, Vec<u8>)>),
}

/// Raw clipboard access. The system implementation retries while another
/// process holds the clipboard open.
pub(crate) trait ClipboardBackend: Send + Sync {
    /// Current text; `""` when the clipboard holds no text (like Electron).
    fn read(&self) -> anyhow::Result<String>;
    fn write(&self, text: &str) -> anyhow::Result<()>;
    fn save(&self) -> anyhow::Result<Saved>;
    fn restore(&self, saved: &Saved) -> anyhow::Result<()>;
    /// Changes whenever the content does.
    fn sequence(&self) -> u32;
}

/// Why no item text was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyError {
    /// Another program holds the clipboard open.
    Busy,
    /// The game copied nothing within the time limit.
    NoItem,
    Cancelled,
}

impl std::fmt::Display for CopyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            CopyError::Busy => "Clipboard is in use by another program",
            CopyError::NoItem => "Reading clipboard timed out",
            CopyError::Cancelled => "Clipboard poll was cancelled",
        })
    }
}

impl std::error::Error for CopyError {}

struct SystemClipboard;

#[cfg(windows)]
mod sys {
    use super::Saved;
    use clipboard_win::{formats, options::NoClear, raw, Clipboard};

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

    /// Larger pictures are not kept (an 8K screenshot is about 130 MB).
    const MAX_SAVED: usize = 256 * 1024 * 1024;

    /// Text, else copied files, else a picture. Only formats that are plain
    /// memory; the text of a program that has it in several forms is enough
    /// (asking Word or Excel for all of them can take seconds).
    pub fn save() -> anyhow::Result<Saved> {
        retry(|| {
            let _clip = Clipboard::new_attempts(OPEN_ATTEMPTS)?;
            if raw::is_format_avail(formats::CF_UNICODETEXT) {
                let mut out = Vec::new();
                raw::get_string(&mut out)?;
                return Ok(Saved::Text(String::from_utf8_lossy(&out).into_owned()));
            }
            let mut data = Vec::new();
            let mut keep = |format: u32| {
                let mut bytes = Vec::new();
                let fits = raw::size(format).is_some_and(|n| n.get() <= MAX_SAVED);
                if fits && raw::get_vec(format, &mut bytes).is_ok() {
                    data.push((format, bytes));
                    true
                } else {
                    false
                }
            };
            if raw::is_format_avail(formats::CF_HDROP) {
                keep(formats::CF_HDROP);
                // copied or cut
                if let Some(effect) = raw::register_format("Preferred DropEffect") {
                    keep(effect.get());
                }
            } else {
                if let Some(png) = raw::register_format("PNG") {
                    keep(png.get());
                }
                if !keep(formats::CF_DIBV5) {
                    keep(formats::CF_DIB);
                }
            }
            Ok(if data.is_empty() {
                Saved::Nothing
            } else {
                Saved::Data(data)
            })
        })
    }

    pub fn restore(saved: &Saved) -> anyhow::Result<()> {
        retry(|| {
            let _clip = Clipboard::new_attempts(OPEN_ATTEMPTS)?;
            raw::empty()?;
            match saved {
                Saved::Nothing => return Ok(()),
                Saved::Text(text) => raw::set_string_with(text, NoClear)?,
                Saved::Data(data) => {
                    for (format, bytes) in data {
                        raw::set_without_clear(*format, bytes)?;
                    }
                }
            }
            // Not a new copy: keeps it out of the clipboard history (Win+V)
            // and its cloud sync, where a password manager's text must not go.
            if let Some(format) =
                raw::register_format("ExcludeClipboardContentFromMonitorProcessing")
            {
                let _ = raw::set_without_clear(format.get(), &[0; 4]);
            }
            Ok(())
        })
    }

    pub fn sequence() -> u32 {
        raw::seq_num().map_or(0, |n| n.get())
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
    pub fn save() -> anyhow::Result<super::Saved> {
        anyhow::bail!("clipboard is only supported on Windows")
    }
    pub fn restore(_saved: &super::Saved) -> anyhow::Result<()> {
        anyhow::bail!("clipboard is only supported on Windows")
    }
    pub fn sequence() -> u32 {
        0
    }
}

impl ClipboardBackend for SystemClipboard {
    fn read(&self) -> anyhow::Result<String> {
        sys::read()
    }
    fn write(&self, text: &str) -> anyhow::Result<()> {
        sys::write(text)
    }
    fn save(&self) -> anyhow::Result<Saved> {
        sys::save()
    }
    fn restore(&self, saved: &Saved) -> anyhow::Result<()> {
        sys::restore(saved)
    }
    fn sequence(&self) -> u32 {
        sys::sequence()
    }
}

type PollResult = Option<Result<String, CopyError>>;

struct Inner {
    backend: Box<dyn ClipboardBackend>,
    logger: Arc<Logger>,
    /// `None` = accept item texts of both games.
    game: Option<Game>,
    /// Also restore after a chat command or a stash search.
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
    ) -> Result<String, CopyError> {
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

        let prepared = (|| -> anyhow::Result<(Saved, Option<u32>)> {
            let saved = inner.backend.save()?;
            if matches!(&saved, Saved::Text(text) if inner.is_item(text)) {
                inner.backend.write("")?;
                return Ok((saved, None));
            }
            Ok((saved, Some(inner.backend.sequence())))
        })();
        let (saved, untouched) = match prepared {
            Ok(prepared) => prepared,
            Err(err) => {
                *inner.poll.lock() = None;
                inner.logger.write(&format!("warn [ClipboardPoller] {err}"));
                let _ = tx.send(Some(Err(CopyError::Busy)));
                return Err(CopyError::Busy);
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
                    let _ = inner.backend.restore(&saved);
                    *inner.poll.lock() = None;
                    let _ = tx.send(Some(Ok(text_after)));
                    return;
                }
                let elapsed = inner.elapsed.fetch_add(POLL_DELAY, Ordering::SeqCst) + POLL_DELAY;
                if elapsed < POLL_LIMIT {
                    tokio::time::sleep(Duration::from_millis(POLL_DELAY)).await;
                } else {
                    // nothing was copied: leave the clipboard as it is, with
                    // every format of its content
                    if untouched != Some(inner.backend.sequence()) {
                        let _ = inner.backend.restore(&saved);
                    }
                    *inner.poll.lock() = None;
                    inner
                        .logger
                        .write("warn [ClipboardPoller] No item text found.");
                    let _ = tx.send(Some(Err(CopyError::NoItem)));
                    return;
                }
            }
        });

        wait_poll(rx).await
    }

    /// Port of `restoreShortly`: save the clipboard, run `cb` (which writes
    /// the text and presses the paste keys), then restore the saved content
    /// after 120 ms if `restore_clipboard`. While a restore is pending,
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

        let saved = if inner.should_restore.load(Ordering::SeqCst) {
            match inner.backend.save() {
                Ok(saved) => Some(saved),
                Err(_) => {
                    inner.is_restored.store(true, Ordering::SeqCst);
                    return;
                }
            }
        } else {
            None
        };
        if cb(self).is_err() {
            inner.is_restored.store(true, Ordering::SeqCst);
            return;
        }
        let inner = inner.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(RESTORE_AFTER)).await;
            if let Some(saved) = saved {
                let _ = inner.backend.restore(&saved);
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

async fn wait_poll(mut rx: watch::Receiver<PollResult>) -> Result<String, CopyError> {
    match rx.wait_for(Option::is_some).await {
        Ok(v) => v.clone().unwrap_or(Err(CopyError::Cancelled)),
        Err(_) => Err(CopyError::Cancelled),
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
    const POE2_UNCUT_GEM: &str = "Rarity: Currency\nUncut Skill Gem\n--------\nLevel: 18\n";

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

    /// In-memory clipboard; a test plays the game by calling `copy`.
    #[derive(Default)]
    struct Mock {
        content: Mutex<Option<Saved>>,
        log: Mutex<Vec<String>>,
        sequence: std::sync::atomic::AtomicU32,
        busy: AtomicBool,
    }

    impl Mock {
        fn set(&self, content: Saved) {
            *self.content.lock() = Some(content);
            self.sequence.fetch_add(1, Ordering::SeqCst);
        }
        fn copy(&self, text: &str) {
            self.set(Saved::Text(text.into()));
        }
        fn text(&self) -> Option<String> {
            match &*self.content.lock() {
                Some(Saved::Text(text)) => Some(text.clone()),
                _ => None,
            }
        }
    }

    struct MockBackend(Arc<Mock>);

    impl ClipboardBackend for MockBackend {
        fn read(&self) -> anyhow::Result<String> {
            Ok(self.0.text().unwrap_or_default())
        }
        fn write(&self, text: &str) -> anyhow::Result<()> {
            self.0.log.lock().push(format!("write:{text}"));
            self.0.copy(text);
            Ok(())
        }
        fn save(&self) -> anyhow::Result<Saved> {
            if self.0.busy.load(Ordering::SeqCst) {
                anyhow::bail!("busy");
            }
            self.0.log.lock().push("save".into());
            Ok(self.0.content.lock().clone().unwrap_or(Saved::Nothing))
        }
        fn restore(&self, saved: &Saved) -> anyhow::Result<()> {
            self.0.log.lock().push("restore".into());
            self.0.set(saved.clone());
            Ok(())
        }
        fn sequence(&self) -> u32 {
            self.0.sequence.load(Ordering::SeqCst)
        }
    }

    fn make(game: Game, initial: Saved) -> (Arc<HostClipboard>, Arc<Mock>, Arc<Logger>) {
        let mock = Arc::new(Mock::default());
        mock.set(initial);
        let logger = Logger::new();
        let clip = HostClipboard::with_backend(
            Some(game),
            logger.clone(),
            Box::new(MockBackend(mock.clone())),
        );
        (Arc::new(clip), mock, logger)
    }

    #[tokio::test(start_paused = true)]
    async fn read_item_clears_old_item_before_pressing_and_restores() {
        let (clip, mock, _) = make(Game::Poe1, Saved::Text(POE1_RU.into()));
        let m = mock.clone();
        let text = clip
            .read_item_text(move || {
                // the old item text must already be gone
                assert_eq!(m.text().as_deref(), Some(""));
                m.log.lock().push("press".into());
                m.copy(POE1_ITEM);
            })
            .await
            .unwrap();
        assert_eq!(text, POE1_ITEM);
        assert_eq!(
            *mock.log.lock(),
            ["save", "write:", "press", "restore"].map(String::from)
        );
        // the player had copied that item in the game
        assert_eq!(mock.text().as_deref(), Some(POE1_RU));
        assert!(!clip.is_polling());
    }

    #[tokio::test(start_paused = true)]
    async fn read_item_puts_back_text_and_pictures() {
        for before in [
            Saved::Text("secret".into()),
            Saved::Data(vec![(8, vec![1, 2, 3])]),
            Saved::Nothing,
        ] {
            let (clip, mock, _) = make(Game::Poe2, before.clone());
            let m = mock.clone();
            let text = clip
                .read_item_text(move || m.copy(POE2_UNCUT_GEM))
                .await
                .unwrap();
            assert_eq!(text, POE2_UNCUT_GEM);
            let after = mock.content.lock().clone().unwrap();
            match (before, after) {
                (Saved::Text(a), Saved::Text(b)) => assert_eq!(a, b),
                (Saved::Data(a), Saved::Data(b)) => assert_eq!(a, b),
                (Saved::Nothing, Saved::Nothing) => {}
                _ => panic!("another kind of content was put back"),
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn read_item_times_out() {
        let (clip, mock, logger) = make(Game::Poe1, Saved::Text("secret".into()));
        let start = tokio::time::Instant::now();
        let m = mock.clone();
        let err = clip
            .read_item_text(move || m.copy("not an item"))
            .await
            .unwrap_err();
        assert_eq!(err, CopyError::NoItem);
        // first poll at 48 ms, then 48 ms apart until elapsed reaches 500
        let ms = start.elapsed().as_millis();
        assert!((528..=560).contains(&ms), "{ms}");
        assert_eq!(mock.text().as_deref(), Some("secret"));
        assert_eq!(
            logger.history(),
            "warn [ClipboardPoller] No item text found.\n"
        );
        assert!(!clip.is_polling());

        // nothing copied: the clipboard is not even written again
        mock.log.lock().clear();
        assert!(clip.read_item_text(|| {}).await.is_err());
        assert_eq!(*mock.log.lock(), ["save"].map(String::from));
    }

    #[tokio::test(start_paused = true)]
    async fn busy_clipboard_does_not_press() {
        let (clip, mock, _) = make(Game::Poe1, Saved::Nothing);
        mock.busy.store(true, Ordering::SeqCst);
        let pressed = Arc::new(AtomicBool::new(false));
        let p = pressed.clone();
        assert_eq!(
            clip.read_item_text(move || p.store(true, Ordering::SeqCst))
                .await,
            Err(CopyError::Busy)
        );
        assert!(!pressed.load(Ordering::SeqCst));
        assert!(!clip.is_polling());
    }

    /// Chat commands only put the clipboard back when asked to: a game that
    /// lags would paste the restored content into the chat.
    #[tokio::test(start_paused = true)]
    async fn chat_commands_restore_only_as_an_option() {
        for (restore, after) in [(false, "/hideout"), (true, "secret")] {
            let (clip, mock, _) = make(Game::Poe1, Saved::Text("secret".into()));
            clip.update_options(restore);
            clip.restore_shortly(|clip| clip.write_text("/hideout"))
                .await;
            tokio::time::sleep(Duration::from_millis(RESTORE_AFTER + 1)).await;
            assert_eq!(mock.text().as_deref(), Some(after));
        }
    }
}
