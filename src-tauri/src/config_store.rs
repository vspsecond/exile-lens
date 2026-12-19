//! Port of `main/src/host-files/ConfigStore.ts`.
//!
//! Own config: `<data_dir>/config.json` (data_dir = app data/<game id>).
//! `load()` returns the own config, else the first readable import source
//! (never written). `save(contents, is_temporary)`: once `is_temporary` is
//! seen, all later saves go to `config.json.tmp` (same as the TS code).
//! Creates the folder on save.
//!
//! Writes are atomic: the contents go to `<target>.new` first (flushed to
//! disk), then the file is renamed over the target, so a crash never leaves a
//! half-written config. Saves are serialized.
//!
//! Like the TS code, `load()` reads the file that saves currently go to (so
//! after a temporary save it reads `config.json.tmp`), then the import sources.
//!
//! The own config is never replaced by a problem of the moment: the import
//! sources are only read when it does not exist. A damaged file is kept as
//! `config.broken.json`; one that cannot be read stays as it is and saves go
//! to `config.json.tmp`. Both start from defaults, and `take_problem()` says so.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;

/// Antivirus and backup tools hold a file open for a moment.
const ATTEMPTS: u32 = 5;
const RETRY_DELAY: Duration = Duration::from_millis(100);

pub struct ConfigStore {
    pub data_dir: PathBuf,
    import_from: Vec<PathBuf>,
    /// Path saves go to (`config.json`, or `config.json.tmp` once a temporary
    /// save was seen). The lock also serializes saves.
    cfg_path: Mutex<PathBuf>,
    problem: parking_lot::Mutex<Option<String>>,
}

pub const CONFIG_FILE: &str = "config.json";
/// Where a damaged config is kept.
pub const BROKEN_FILE: &str = "config.broken.json";

impl ConfigStore {
    /// `import_from`: configs of the old apps, tried in order on first run.
    pub fn new(data_dir: PathBuf, import_from: Vec<PathBuf>) -> Self {
        let cfg_path = data_dir.join(CONFIG_FILE);
        Self {
            data_dir,
            import_from,
            cfg_path: Mutex::new(cfg_path),
            problem: parking_lot::Mutex::new(None),
        }
    }

    /// Why the last `load()` could not use the own config.
    pub fn take_problem(&self) -> Option<String> {
        self.problem.lock().take()
    }

    /// The file saves currently go to.
    pub async fn current_path(&self) -> PathBuf {
        self.cfg_path.lock().await.clone()
    }

    pub async fn load(&self) -> Option<String> {
        let mut cfg_path = self.cfg_path.lock().await;
        match read_own(&cfg_path).await {
            Ok(Some(contents)) if is_json(&contents) => return Some(contents),
            Ok(Some(_)) => {
                let kept = self.data_dir.join(BROKEN_FILE);
                *self.problem.lock() = Some(match tokio::fs::rename(&*cfg_path, &kept).await {
                    Ok(()) => format!("the config is damaged, kept as {BROKEN_FILE}"),
                    Err(err) => format!("the config is damaged and could not be kept: {err}"),
                });
                return None;
            }
            Ok(None) => {}
            Err(err) => {
                *self.problem.lock() = Some(format!("the config could not be read: {err}"));
                use_temporary(&mut cfg_path);
                return None;
            }
        }
        for file in &self.import_from {
            if let Ok(contents) = tokio::fs::read_to_string(file).await {
                return Some(contents);
            }
        }
        None
    }

    pub async fn save(&self, contents: &str, is_temporary: bool) -> anyhow::Result<()> {
        let mut cfg_path = self.cfg_path.lock().await;
        if is_temporary {
            use_temporary(&mut cfg_path);
        }
        // never write over a config of the old apps
        if self.import_from.iter().any(|p| p == &*cfg_path) {
            anyhow::bail!("refusing to write an import source: {}", cfg_path.display());
        }
        write_atomic(&cfg_path, contents.as_bytes()).await
    }
}

fn use_temporary(cfg_path: &mut PathBuf) {
    if !cfg_path.extension().is_some_and(|ext| ext == "tmp") {
        let mut name = cfg_path.as_os_str().to_owned();
        name.push(".tmp");
        *cfg_path = PathBuf::from(name);
    }
}

fn is_json(contents: &str) -> bool {
    serde_json::from_str::<serde::de::IgnoredAny>(contents).is_ok()
}

/// `Ok(None)` only when there is no such file.
async fn read_own(path: &Path) -> std::io::Result<Option<String>> {
    let mut attempt = 1;
    loop {
        match tokio::fs::read(path).await {
            // not UTF-8 = damaged, like anything that is not JSON
            Ok(bytes) => return Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
            Err(err) if attempt == ATTEMPTS => return Err(err),
            Err(_) => {
                attempt += 1;
                tokio::time::sleep(RETRY_DELAY).await;
            }
        }
    }
}

async fn write_atomic(target: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    if let Some(dir) = target.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    let mut partial = target.as_os_str().to_owned();
    partial.push(".new");
    let partial = PathBuf::from(partial);

    let result = async {
        let mut file = tokio::fs::File::create(&partial).await?;
        file.write_all(bytes).await?;
        file.sync_all().await?;
        drop(file);
        // replaces an existing target (MoveFileExW + MOVEFILE_REPLACE_EXISTING on Windows)
        let mut attempt = 1;
        while let Err(err) = tokio::fs::rename(&partial, target).await {
            if attempt == ATTEMPTS {
                return Err(err.into());
            }
            attempt += 1;
            tokio::time::sleep(RETRY_DELAY).await;
        }
        anyhow::Ok(())
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&partial).await;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn temp_dir(tag: &str) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "exile-lens-cfg-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[tokio::test]
    async fn import_fallback_in_order_and_never_written() {
        let dir = temp_dir("import");
        std::fs::create_dir_all(&dir).unwrap();
        let first = dir.join("lite.json");
        let second = dir.join("upstream.json");
        std::fs::write(&second, "upstream").unwrap();
        let store = ConfigStore::new(dir.join("poe1"), vec![first.clone(), second.clone()]);
        // first missing -> second
        assert_eq!(store.load().await.as_deref(), Some("upstream"));
        std::fs::write(&first, "lite").unwrap();
        assert_eq!(store.load().await.as_deref(), Some("lite"));

        // own config wins after a save; import sources untouched
        store.save("\"own\"", false).await.unwrap();
        assert_eq!(store.load().await.as_deref(), Some("\"own\""));
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "lite");
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "upstream");
        assert_eq!(
            std::fs::read_to_string(dir.join("poe1").join("config.json")).unwrap(),
            "\"own\""
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_damaged_config_is_kept_and_not_replaced_by_an_import() {
        let dir = temp_dir("damaged");
        let data = dir.join("poe1");
        std::fs::create_dir_all(&data).unwrap();
        let import = dir.join("old-app.json");
        std::fs::write(&import, "{}").unwrap();
        std::fs::write(data.join(CONFIG_FILE), "{\"half\":").unwrap();
        let store = ConfigStore::new(data.clone(), vec![import]);

        assert_eq!(store.load().await, None);
        assert!(store.take_problem().is_some());
        assert_eq!(
            std::fs::read_to_string(data.join(BROKEN_FILE)).unwrap(),
            "{\"half\":"
        );
        // the settings made after that are kept
        store.save("{}", false).await.unwrap();
        assert_eq!(store.load().await.as_deref(), Some("{}"));
        assert!(store.take_problem().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn an_unreadable_config_is_not_overwritten() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = temp_dir("locked");
        let data = dir.join("poe1");
        std::fs::create_dir_all(&data).unwrap();
        let own = data.join(CONFIG_FILE);
        std::fs::write(&own, "{\"mine\":1}").unwrap();
        let store = ConfigStore::new(data.clone(), vec![]);
        {
            let _held = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&own)
                .unwrap();
            assert_eq!(store.load().await, None);
            assert!(store.take_problem().is_some());
        }
        store.save("{}", false).await.unwrap();
        assert_eq!(std::fs::read_to_string(&own).unwrap(), "{\"mine\":1}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn refuses_to_write_import_source() {
        let dir = temp_dir("guard");
        let data = dir.join("poe1");
        let store = ConfigStore::new(data.clone(), vec![data.join("config.json")]);
        assert!(store.save("x", false).await.is_err());
        assert!(!data.join("config.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
