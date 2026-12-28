use std::path::Path;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{Result, TinyPixError};
use crate::paths::{ALLOWED_MUTABLE_DIRS, PORTABLE_FLAG, PortablePaths};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Config {
    pub portable_root: std::path::PathBuf,
    pub output_dir: Option<std::path::PathBuf>,
    pub max_concurrent_jobs: usize,
    pub preview_cache_ttl_secs: u64,
}

impl Config {
    pub fn for_portable_root(root: impl AsRef<Path>) -> Result<Self> {
        let paths = PortablePaths::from_root(root)?;
        Ok(Self {
            portable_root: paths.root().to_path_buf(),
            output_dir: None,
            max_concurrent_jobs: 2,
            preview_cache_ttl_secs: 7 * 24 * 3600,
        })
    }

    pub fn validate(&self) -> Result<()> {
        let flag = self.portable_root.join(PORTABLE_FLAG);
        if !flag.is_file() {
            return Err(TinyPixError::PortableBoundary(format!(
                "缺少 {}，拒绝启动: {}",
                PORTABLE_FLAG,
                self.portable_root.display()
            )));
        }
        if !(1..=8).contains(&self.max_concurrent_jobs) {
            return Err(TinyPixError::Config(format!(
                "max_concurrent_jobs 必须在 1..=8 之间，当前 {}",
                self.max_concurrent_jobs
            )));
        }
        if self.preview_cache_ttl_secs == 0 {
            return Err(TinyPixError::Config(
                "preview_cache_ttl_secs 必须大于 0".into(),
            ));
        }
        for dir in ALLOWED_MUTABLE_DIRS {
            let candidate = self.portable_root.join(dir);
            if candidate.exists() && !candidate.is_dir() {
                return Err(TinyPixError::PortableBoundary(format!(
                    "可变数据项必须是目录: {}",
                    candidate.display()
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fail_fast_without_portable_flag() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(Config::for_portable_root(dir.path()).is_err());
    }

    #[test]
    fn rejects_invalid_concurrency() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join(PORTABLE_FLAG), "").expect("flag");
        let mut cfg = Config::for_portable_root(dir.path()).expect("config");
        cfg.max_concurrent_jobs = 0;
        assert!(cfg.validate().is_err());
        cfg.max_concurrent_jobs = 2;
        assert!(cfg.validate().is_ok());
    }
}
