//! Local preview cache with SHA-256 keys, TTL and atomic writes.
//! Uses mature `sha2` + `atomicwrites`; confined to `Cache/`.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use atomicwrites::{AllowOverwrite, AtomicFile};
use sha2::{Digest, Sha256};
use tinypix_core::{PortablePaths, Result, TinyPixError};

pub struct PreviewCache {
    dir: PathBuf,
    ttl: Duration,
    max_entries: usize,
}

impl PreviewCache {
    pub fn new(dir: impl Into<PathBuf>, ttl: Duration, max_entries: usize) -> Result<Self> {
        let dir = dir.into();
        fs::create_dir_all(&dir)?;
        Ok(Self {
            dir,
            ttl,
            max_entries: max_entries.max(1),
        })
    }

    pub fn for_portable(paths: &PortablePaths, ttl_secs: u64, max_entries: usize) -> Result<Self> {
        let dir = paths.ensure_within_allowed(paths.cache_dir())?;
        Self::new(dir, Duration::from_secs(ttl_secs), max_entries)
    }

    /// Deterministic key from canonical input path, modification time and byte length.
    pub fn key(input: &Path) -> Result<String> {
        let canonical = input.canonicalize().map_err(|err| {
            TinyPixError::Validation(format!("无法解析预览源文件 {}: {err}", input.display()))
        })?;
        let meta = fs::metadata(&canonical)?;
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let mut hasher = Sha256::new();
        hasher.update(canonical.to_string_lossy().as_bytes());
        hasher.update(modified.to_le_bytes());
        hasher.update(meta.len().to_le_bytes());
        Ok(hex::encode(hasher.finalize()))
    }

    pub fn path_for(&self, key: &str) -> Result<PathBuf> {
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(TinyPixError::Validation("非法缓存键".into()));
        }
        Ok(self.dir.join(format!("{key}.png")))
    }

    pub fn read(&self, key: &str) -> Result<Option<Vec<u8>>> {
        let path = self.path_for(key)?;
        if !path.is_file() {
            return Ok(None);
        }
        let modified = fs::metadata(&path)?.modified()?;
        if modified.elapsed().unwrap_or(self.ttl) > self.ttl {
            let _ = fs::remove_file(&path);
            return Ok(None);
        }
        Ok(Some(fs::read(&path)?))
    }

    pub fn write(&self, key: &str, bytes: &[u8]) -> Result<()> {
        let path = self.path_for(key)?;
        AtomicFile::new(&path, AllowOverwrite)
            .write(|file| std::io::Write::write_all(file, bytes))
            .map_err(|err| TinyPixError::Io(std::io::Error::other(format!("写入缓存: {err}"))))?;
        Ok(())
    }

    /// Remove expired entries and enforce the entry cap (oldest first).
    /// Only touches files inside `Cache/`.
    pub fn prune(&self) -> Result<usize> {
        let mut entries: Vec<(SystemTime, PathBuf)> = Vec::new();
        for item in fs::read_dir(&self.dir)? {
            let item = item?;
            let path = item.path();
            if path.extension().and_then(|e| e.to_str()) != Some("png") {
                continue;
            }
            let modified = item.metadata()?.modified()?;
            if modified.elapsed().unwrap_or(Duration::ZERO) > self.ttl {
                let _ = fs::remove_file(&path);
            } else {
                entries.push((modified, path));
            }
        }
        entries.sort_by_key(|(time, _)| *time);
        let mut removed = 0;
        while entries.len() > self.max_entries {
            let (_, path) = entries.remove(0);
            if fs::remove_file(path).is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caches_bytes_with_ttl_and_cap() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cache_dir = dir.path().join("Cache");
        let cache = PreviewCache::new(&cache_dir, Duration::from_secs(3600), 2).expect("cache");
        let source = dir.path().join("sample.png");
        fs::write(&source, b"fake-image").expect("source");
        let key = PreviewCache::key(&source).expect("key");
        assert!(cache.read(&key).expect("read").is_none());
        cache.write(&key, b"thumbnail").expect("write");
        assert_eq!(cache.read(&key).expect("read"), Some(b"thumbnail".to_vec()));
        cache
            .write("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", b"1")
            .expect("w1");
        cache
            .write("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", b"2")
            .expect("w2");
        assert_eq!(cache.prune().expect("prune"), 1);
        assert!(cache.path_for("../escape").is_err());
    }
}
