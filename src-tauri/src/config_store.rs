//! AGENT B. Port of `main/src/host-files/ConfigStore.ts`.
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

use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;

pub struct ConfigStore {
    pub data_dir: PathBuf,
    import_from: Vec<PathBuf>,
    /// Path saves go to (`config.json`, or `config.json.tmp` once a temporary
    /// save was seen). The lock also serializes saves.
    cfg_path: Mutex<PathBuf>,
}

pub const CONFIG_FILE: &str = "config.json";

impl ConfigStore {
    /// `import_from`: configs of the old apps, tried in order on first run.
    pub fn new(data_dir: PathBuf, import_from: Vec<PathBuf>) -> Self {
        let cfg_path = data_dir.join(CONFIG_FILE);
        Self {
            data_dir,
            import_from,
            cfg_path: Mutex::new(cfg_path),
        }
    }

    /// The file saves currently go to.
    pub async fn current_path(&self) -> PathBuf {
        self.cfg_path.lock().await.clone()
    }

    pub async fn load(&self) -> Option<String> {
        let own = self.current_path().await;
        let candidates =
            std::iter::once(own.as_path()).chain(self.import_from.iter().map(PathBuf::as_path));
        for file in candidates {
            if let Ok(contents) = tokio::fs::read_to_string(file).await {
                return Some(contents);
            }
        }
        None
    }

    pub async fn save(&self, contents: &str, is_temporary: bool) -> anyhow::Result<()> {
        let mut cfg_path = self.cfg_path.lock().await;
        if is_temporary && !is_tmp_path(&cfg_path) {
            let mut name = cfg_path.as_os_str().to_owned();
            name.push(".tmp");
            *cfg_path = PathBuf::from(name);
        }
        // never write over a config of the old apps
        if self.import_from.iter().any(|p| p == &*cfg_path) {
            anyhow::bail!("refusing to write an import source: {}", cfg_path.display());
        }
        write_atomic(&cfg_path, contents.as_bytes()).await
    }
}

fn is_tmp_path(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "tmp")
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
        tokio::fs::rename(&partial, target).await?;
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
    async fn load_none_when_nothing_exists() {
        let dir = temp_dir("none");
        let store = ConfigStore::new(dir.join("poe1"), vec![dir.join("missing.json")]);
        assert_eq!(store.load().await, None);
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
        store.save("own", false).await.unwrap();
        assert_eq!(store.load().await.as_deref(), Some("own"));
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "lite");
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "upstream");
        assert_eq!(
            std::fs::read_to_string(dir.join("poe1").join("config.json")).unwrap(),
            "own"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn temporary_switches_permanently_to_tmp_file() {
        let dir = temp_dir("tmp");
        let data = dir.join("poe2");
        let store = ConfigStore::new(data.clone(), vec![]);
        store.save("v1", false).await.unwrap();
        assert_eq!(
            std::fs::read_to_string(data.join("config.json")).unwrap(),
            "v1"
        );

        store.save("v2", true).await.unwrap();
        assert_eq!(
            std::fs::read_to_string(data.join("config.json.tmp")).unwrap(),
            "v2"
        );
        assert_eq!(
            std::fs::read_to_string(data.join("config.json")).unwrap(),
            "v1"
        );

        // later non-temporary saves still go to the .tmp file
        store.save("v3", false).await.unwrap();
        assert_eq!(
            std::fs::read_to_string(data.join("config.json.tmp")).unwrap(),
            "v3"
        );
        assert_eq!(
            std::fs::read_to_string(data.join("config.json")).unwrap(),
            "v1"
        );
        assert_eq!(store.load().await.as_deref(), Some("v3"));
        assert!(store.current_path().await.ends_with("config.json.tmp"));

        // no leftover partial files
        let names: Vec<_> = std::fs::read_dir(&data)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert!(names.iter().all(|n| !n.ends_with(".new")), "{names:?}");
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
