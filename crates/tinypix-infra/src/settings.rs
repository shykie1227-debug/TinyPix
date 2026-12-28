use std::fs;

use atomicwrites::{AllowOverwrite, AtomicFile};
use tinypix_core::{Config, PortablePaths, Result, TinyPixError};

/// Atomic JSON settings store confined to `Config/settings.json`.
pub struct SettingsStore {
    paths: PortablePaths,
}

impl SettingsStore {
    pub fn new(paths: PortablePaths) -> Self {
        Self { paths }
    }

    pub fn load(&self) -> Result<Config> {
        let path = self.paths.settings_path();
        if !path.is_file() {
            return Config::for_portable_root(self.paths.root());
        }
        let content = fs::read_to_string(&path)?;
        let config: Config = serde_json::from_str(&content)?;
        // Always anchor to the validated portable root, never to a stale saved path.
        let config = Config {
            portable_root: self.paths.root().to_path_buf(),
            ..config
        };
        config.validate()?;
        Ok(config)
    }

    pub fn save(&self, config: &Config) -> Result<()> {
        config.validate()?;
        let path = self
            .paths
            .ensure_within_allowed(self.paths.settings_path())?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(config)?;
        AtomicFile::new(&path, AllowOverwrite)
            .write(|file| std::io::Write::write_all(file, &bytes))
            .map_err(|err| {
                TinyPixError::Config(format!(
                    "写入 {} 失败（便携目录可能不可写）: {err}",
                    path.display()
                ))
            })?;
        Ok(())
    }

    pub fn settings_path(&self) -> std::path::PathBuf {
        self.paths.settings_path()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("portable.flag"), "").expect("flag");
        dir
    }

    #[test]
    fn round_trips_settings_in_allowed_location() {
        let dir = root();
        let store = SettingsStore::new(PortablePaths::from_root(dir.path()).expect("paths"));
        let mut config = store.load().expect("default config");
        config.max_concurrent_jobs = 4;
        store.save(&config).expect("save");
        assert_eq!(store.load().expect("reload").max_concurrent_jobs, 4);
        assert!(dir.path().join("Config/settings.json").is_file());
    }

    #[test]
    fn refuses_to_write_outside_config() {
        let dir = root();
        let paths = PortablePaths::from_root(dir.path()).expect("paths");
        let store = SettingsStore::new(paths.clone());
        let mut config = store.load().expect("config");
        config.portable_root = dir.path().join("Engines");
        assert!(store.save(&config).is_err());
        assert!(paths.ensure_within_allowed("Config/extra.json").is_err());
    }
}
