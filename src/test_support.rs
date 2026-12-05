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
