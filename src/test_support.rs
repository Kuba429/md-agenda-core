//! The one tempdir vault the writer tests share.

use crate::config::AgendaConfig;
use std::path::PathBuf;
use tempfile::TempDir;

pub struct TempVault {
    dir: TempDir,
    pub config: AgendaConfig,
}

impl TempVault {
    pub fn new(files: &[(&str, &str)]) -> Self {
        let dir = TempDir::new().unwrap();
        for (name, content) in files {
            let path = dir.path().join(name);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(path, content).unwrap();
        }
        let config = AgendaConfig::new(dir.path().to_path_buf());
        TempVault { dir, config }
    }

    /// A tempdir holding `names` (paths relative to the scenario) copied from
    /// `test-vault/<scenario>`.
    pub fn from_scenario(scenario: &str, names: &[&str]) -> Self {
        let root = std::path::Path::new("test-vault").join(scenario);
        let files: Vec<(String, String)> = names
            .iter()
            .map(|name| {
                (
                    name.to_string(),
                    std::fs::read_to_string(root.join(name)).unwrap(),
                )
            })
            .collect();
        let borrowed: Vec<(&str, &str)> = files
            .iter()
            .map(|(name, content)| (name.as_str(), content.as_str()))
            .collect();
        Self::new(&borrowed)
    }

    /// A tempdir holding the whole of `test-vault/<scenario>`.
    pub fn from_whole_scenario(scenario: &str) -> Self {
        let vault = Self::new(&[]);
        copy_dir(
            &std::path::Path::new("test-vault").join(scenario),
            vault.dir.path(),
        );
        vault
    }

    pub fn into_parts(self) -> (TempDir, AgendaConfig) {
        (self.dir, self.config)
    }

    pub fn with_file(name: &str, content: &str) -> Self {
        Self::new(&[(name, content)])
    }

    pub fn path(&self) -> PathBuf {
        self.dir.path().to_path_buf()
    }

    pub fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(name)).unwrap()
    }
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        match entry.path().is_dir() {
            true => copy_dir(&entry.path(), &target),
            false => {
                std::fs::copy(entry.path(), target).unwrap();
            }
        }
    }
}

/// A `path:line` written in a test, read as the CLI edge reads it.
pub fn at(id: impl AsRef<str>) -> crate::grep::TaskAddress {
    crate::grep::TaskAddress::parse(id.as_ref()).unwrap()
}
