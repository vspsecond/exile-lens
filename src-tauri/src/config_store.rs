//! AGENT B. Port of `main/src/host-files/ConfigStore.ts`.
//!
//! Own config: `<data_dir>/config.json` (data_dir = app data/<game id>).
//! `load()` returns the own config, else the first readable import source
//! (never written). `save(contents, is_temporary)`: once `is_temporary` is
//! seen, all later saves go to `config.json.tmp` (same as the TS code).
//! Creates the folder on save.

use std::path::PathBuf;

pub struct ConfigStore {
    pub data_dir: PathBuf,
}

impl ConfigStore {
    /// `import_from`: configs of the old apps, tried in order on first run.
    pub fn new(_data_dir: PathBuf, _import_from: Vec<PathBuf>) -> Self {
        todo!("agent B")
    }

    pub async fn load(&self) -> Option<String> {
        todo!("agent B")
    }

    pub async fn save(&self, _contents: &str, _is_temporary: bool) -> anyhow::Result<()> {
        todo!("agent B")
    }
}
