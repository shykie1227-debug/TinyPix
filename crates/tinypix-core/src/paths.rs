use std::path::{Path, PathBuf};

use path_clean::PathClean;

use crate::error::{Result, TinyPixError};

pub const PORTABLE_FLAG: &str = "portable.flag";
pub const SETTINGS_RELATIVE: &str = "Config/settings.json";
pub const DATABASE_RELATIVE: &str = "Data/tinypix.db";
pub const ALLOWED_MUTABLE_DIRS: &[&str] = &["Config", "Data", "Cache", "Logs"];

#[derive(Debug, Clone)]
pub struct PortablePaths {
    root: PathBuf,
}

impl PortablePaths {
    /// Fail-fast portable root resolution: `portable.flag` must sit next to the executable.
    pub fn from_root(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref();
        let flag = root.join(PORTABLE_FLAG);
        if !flag.is_file() {
            return Err(TinyPixError::PortableBoundary(format!(
                "缺少 {}，请将整个便携目录移动到可写位置后重试: {}",
                PORTABLE_FLAG,
                root.display()
            )));
        }
        Ok(Self { root: root.clean() })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn settings_path(&self) -> PathBuf {
        self.root.join(SETTINGS_RELATIVE)
    }

    pub fn database_path(&self) -> PathBuf {
        self.root.join(DATABASE_RELATIVE)
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.root.join("Cache")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("Logs")
    }

    pub fn engines_dir(&self) -> PathBuf {
        self.root.join("Engines")
    }

    pub fn models_dir(&self) -> PathBuf {
        self.root.join("Models")
    }

    pub fn templates_dir(&self) -> PathBuf {
        self.root.join("Templates")
    }

    pub fn licenses_dir(&self) -> PathBuf {
        self.root.join("Licenses")
    }

    /// Reject any write outside the four allowed mutable locations.
    /// Lexical normalization plus canonicalization of the nearest existing ancestor
    /// blocks both `..` traversal and symlink escapes.
    pub fn ensure_within_allowed(&self, path: impl AsRef<Path>) -> Result<PathBuf> {
        let path = self.root.join(path.as_ref()).clean();
        let relative = path.strip_prefix(&self.root).map_err(|_| {
            TinyPixError::PortableBoundary(format!("路径不在便携根目录内: {}", path.display()))
        })?;

        let top = relative
            .components()
            .next()
            .and_then(|c| c.as_os_str().to_str())
            .unwrap_or_default();
        if !ALLOWED_MUTABLE_DIRS.contains(&top) {
            return Err(TinyPixError::PortableBoundary(format!(
                "禁止写入便携目录的 {} 区域（仅允许 Config/Data/Cache/Logs）: {}",
                top,
                path.display()
            )));
        }
        if top == "Config" && relative != Path::new(SETTINGS_RELATIVE) {
            return Err(TinyPixError::PortableBoundary(format!(
                "Config 仅允许写入 settings.json: {}",
                path.display()
            )));
        }
        if top == "Data" && relative != Path::new(DATABASE_RELATIVE) {
            return Err(TinyPixError::PortableBoundary(format!(
                "Data 仅允许写入 tinypix.db: {}",
                path.display()
            )));
        }

        let existing_ancestor = ancestor_or_self(&path);
        let canonical = existing_ancestor.canonicalize().map_err(|err| {
            TinyPixError::PortableBoundary(format!("无法校验路径归属 {}: {err}", path.display()))
        })?;
        let canonical_root = self.root.canonicalize()?;
        if !canonical.starts_with(&canonical_root) {
            return Err(TinyPixError::PortableBoundary(format!(
                "路径经由符号链接逃出便携目录: {}",
                path.display()
            )));
        }
        Ok(path)
    }

    /// Hard protection: no output may resolve to any input path. Cannot be bypassed by confirmation.
    pub fn reject_same_as_inputs(output: impl AsRef<Path>, inputs: &[PathBuf]) -> Result<PathBuf> {
        let output = output.as_ref();
        if output.as_os_str().is_empty() {
            return Err(TinyPixError::Validation("输出路径不能为空".into()));
        }
        let output_norm = output.clean();
        for input in inputs {
            let input_norm = input.clean();
            if output_norm == input_norm
                || (output_norm.exists()
                    && input_norm.exists()
                    && output_norm.canonicalize()? == input_norm.canonicalize()?)
            {
                return Err(TinyPixError::PortableBoundary(format!(
                    "输出路径不得与输入源文件相同: {}",
                    output.display()
                )));
            }
        }
        Ok(output_norm)
    }
}

fn ancestor_or_self(path: &Path) -> PathBuf {
    let mut current = path;
    loop {
        if current.exists() {
            return current.to_path_buf();
        }
        match current.parent() {
            Some(parent) if parent != current => current = parent,
            _ => return path.to_path_buf(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn portable_root() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join(PORTABLE_FLAG), "").expect("flag");
        dir
    }

    #[test]
    fn rejects_root_without_portable_flag() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(PortablePaths::from_root(dir.path()).is_err());
    }

    #[test]
    fn allows_only_declared_mutable_paths() {
        let dir = portable_root();
        let paths = PortablePaths::from_root(dir.path()).expect("paths");
        assert!(paths.ensure_within_allowed(paths.settings_path()).is_ok());
        assert!(paths.ensure_within_allowed(paths.database_path()).is_ok());
        assert!(paths.ensure_within_allowed("Cache/thumb.png").is_ok());
        assert!(paths.ensure_within_allowed("Logs/tinypix.log").is_ok());
        assert!(paths.ensure_within_allowed("Engines/ffmpeg.exe").is_err());
        assert!(paths.ensure_within_allowed("Config/other.json").is_err());
        assert!(paths.ensure_within_allowed("../outside.txt").is_err());
    }

    #[test]
    fn rejects_output_equal_to_input() {
        let input = PathBuf::from("/tmp/sample.mp4");
        assert!(
            PortablePaths::reject_same_as_inputs(&input, std::slice::from_ref(&input)).is_err()
        );
        assert!(PortablePaths::reject_same_as_inputs("/tmp/out.mp4", &[input]).is_ok());
    }
}
