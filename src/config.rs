use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::source::{Overlay, VaultSource};

pub const CONFIG_PATH: &str = ".agenda/config.json";

/// Unknown keys are refused: a misspelled key that silently does nothing is the
/// failure a config file exists to avoid.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ConfigFile {
    states: Option<Vec<String>>,
    done_states: Option<Vec<String>>,
    default_state: Option<String>,
    default_file: Option<String>,
    capture_file: Option<String>,
    sort: Option<Vec<String>>,
    tab_width: Option<u8>,
    subtask_indent: Option<u8>,
    search: Option<SearchFile>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct SearchFile {
    min_length: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct AgendaConfig {
    pub vault_dir: PathBuf,
    pub source: VaultSource,
    pub default_file: PathBuf,
    pub capture_file: String,
    pub default_state: String,
    pub states: Vec<String>,
    pub done_states: Vec<String>,
    pub tab_width: u8,
    pub sort: Vec<String>,
    /// Used only when the parent has no child bullet whose indent can be copied.
    pub subtask_indent: u8,
    pub search_min_length: usize,
}

impl AgendaConfig {
    pub fn new(vault_dir: PathBuf) -> Self {
        let source = VaultSource::Dir(vault_dir.clone());
        Self::with_source(vault_dir, source)
    }

    /// Nothing may write through this config; the CLI refuses write commands first.
    pub fn from_content(files: BTreeMap<String, String>) -> Self {
        Self::with_source(PathBuf::from("."), VaultSource::Memory(files))
    }

    fn with_source(vault_dir: PathBuf, source: VaultSource) -> Self {
        let default_file = vault_dir.join("agenda.md");
        AgendaConfig {
            vault_dir,
            source,
            default_file,
            capture_file: "capture.md".to_string(),
            default_state: "TODO".to_string(),
            states: crate::grep::TASK_STATES
                .iter()
                .map(|s| s.to_string())
                .collect(),
            done_states: vec![
                "DONE".to_string(),
                "DELEGATED".to_string(),
                "CANCELLED".to_string(),
                "ARCHIVED".to_string(),
            ],
            sort: vec!["scheduled".to_string(), "priority".to_string()],
            tab_width: 4,
            subtask_indent: 2,
            search_min_length: 3,
        }
    }

    /// An unreadable file is an error, never a fallback to the defaults.
    pub fn load(vault_dir: PathBuf) -> Result<AgendaConfig, String> {
        let mut config = Self::new(vault_dir);
        let path = config.vault_dir.join(CONFIG_PATH);
        let Some(file) = read_config_file(&path)? else {
            return Ok(config);
        };
        config.apply(file)?;
        Ok(config)
    }

    /// `load`, with some files' content handed in over the directory: what a
    /// client holds and has not written yet. Writes land in the overlay.
    pub fn load_with_overlay(
        vault_dir: PathBuf,
        files: BTreeMap<String, String>,
    ) -> Result<AgendaConfig, String> {
        let mut config = Self::load(vault_dir.clone())?;
        let overlay = Overlay::new(vault_dir, files)?;
        config.source = VaultSource::Overlay(std::sync::Arc::new(overlay));
        Ok(config)
    }

    fn apply(&mut self, file: ConfigFile) -> Result<(), String> {
        if let Some(states) = file.states {
            if states.is_empty() {
                return Err(format!(
                    "{}: states must name at least one state",
                    CONFIG_PATH
                ));
            }
            self.states = states;
            // Done states the new vocabulary lacks can never be reached.
            self.done_states.retain(|state| self.states.contains(state));
        }

        if let Some(done) = file.done_states {
            if let Some(unknown) = done.iter().find(|state| !self.states.contains(state)) {
                return Err(format!(
                    "{}: doneStates names {}, which is not one of the states",
                    CONFIG_PATH, unknown
                ));
            }
            self.done_states = done;
        }

        if let Some(state) = file.default_state {
            if !self.states.contains(&state) {
                return Err(format!(
                    "{}: defaultState is {}, which is not one of the states",
                    CONFIG_PATH, state
                ));
            }
            self.default_state = state;
        }

        if let Some(file_name) = file.default_file {
            self.default_file = self.vault_dir.join(relative_path(&file_name)?);
        }
        if let Some(capture) = file.capture_file {
            self.capture_file = relative_path(&capture)?.to_string();
        }
        if let Some(sort) = file.sort {
            self.sort = sort;
        }
        if let Some(width) = file.tab_width {
            self.tab_width = width;
        }
        if let Some(indent) = file.subtask_indent {
            self.subtask_indent = indent;
        }
        if let Some(min_length) = file.search.and_then(|search| search.min_length) {
            self.search_min_length = min_length;
        }

        Ok(())
    }

    /// An unrecognised state resets to the first.
    pub fn state_next(&self, current: &str) -> String {
        self.state_step(current, 1)
    }

    pub fn state_prev(&self, current: &str) -> String {
        self.state_step(current, -1)
    }

    fn state_step(&self, current: &str, delta: isize) -> String {
        if self.states.is_empty() {
            return current.to_string();
        }
        match self.states.iter().position(|s| s == current) {
            Some(index) => {
                let len = self.states.len() as isize;
                let next = ((index as isize + delta) % len + len) % len;
                self.states[next as usize].clone()
            }
            None => self.states[0].clone(),
        }
    }

    pub fn is_valid_state(&self, state: &str) -> bool {
        self.states.iter().any(|s| s == state)
    }

    pub fn is_done_state(&self, state: &str) -> bool {
        self.done_states.iter().any(|s| s == state)
    }

    pub fn default_file_string(&self) -> String {
        self.default_file.to_string_lossy().to_string()
    }

    /// The default file as the vault names it, for reading and writing through
    /// the source.
    pub fn default_file_relative(&self) -> String {
        match self.default_file.strip_prefix(&self.vault_dir) {
            Ok(relative) => relative.to_string_lossy().replace('\\', "/"),
            Err(_) => self.default_file_string(),
        }
    }

    pub fn vault_dir_string(&self) -> String {
        self.vault_dir.to_string_lossy().to_string()
    }
}

fn read_config_file(path: &Path) -> Result<Option<ConfigFile>, String> {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Cannot read {}: {}", CONFIG_PATH, error)),
    };

    if raw.trim().is_empty() {
        return Ok(Some(ConfigFile::default()));
    }

    serde_json::from_str(&raw).map_err(|e| format!("{}: {}", CONFIG_PATH, e))
}

fn relative_path(path: &str) -> Result<&str, String> {
    let candidate = Path::new(path);
    if candidate.is_absolute() {
        return Err(format!("{}: {} must be vault-relative", CONFIG_PATH, path));
    }
    for component in candidate.components() {
        match component {
            std::path::Component::Normal(_) | std::path::Component::CurDir => {}
            _ => {
                return Err(format!("{}: {} may not leave the vault", CONFIG_PATH, path));
            }
        }
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn vault(raw: Option<&str>) -> (TempDir, Result<AgendaConfig, String>) {
        let dir = TempDir::new().unwrap();
        if let Some(raw) = raw {
            std::fs::create_dir_all(dir.path().join(".agenda")).unwrap();
            std::fs::write(dir.path().join(CONFIG_PATH), raw).unwrap();
        }
        let loaded = AgendaConfig::load(dir.path().to_path_buf());
        (dir, loaded)
    }

    fn error(raw: &str) -> String {
        let (_dir, loaded) = vault(Some(raw));
        loaded.expect_err("this config should be refused")
    }

    #[test]
    fn a_vault_with_no_file_gets_the_defaults() {
        let (_dir, loaded) = vault(None);
        let config = loaded.unwrap();

        assert_eq!(config.states.len(), 9);
        assert_eq!(config.default_state, "TODO");
        assert_eq!(config.capture_file, "capture.md");
    }

    #[test]
    fn an_absent_key_keeps_its_default() {
        let (_dir, loaded) = vault(Some(r#"{ "captureFile": "inbox.md" }"#));
        let config = loaded.unwrap();

        assert_eq!(config.capture_file, "inbox.md");
        assert_eq!(config.default_state, "TODO");
        assert_eq!(config.states.len(), 9);
    }

    #[test]
    fn the_search_minimum_is_three_unless_the_vault_says_otherwise() {
        let (_dir, loaded) = vault(None);
        assert_eq!(loaded.unwrap().search_min_length, 3);

        let (_dir, loaded) = vault(Some(r#"{ "search": { "minLength": 5 } }"#));
        assert_eq!(loaded.unwrap().search_min_length, 5);

        assert!(error(r#"{ "search": { "minLen": 5 } }"#).contains("minLength"));
    }

    #[test]
    fn an_empty_file_is_a_config_that_says_nothing() {
        let (_dir, loaded) = vault(Some("   \n"));

        assert_eq!(loaded.unwrap().default_state, "TODO");
    }

    #[test]
    fn a_vocabulary_replaces_the_built_in_one() {
        let (_dir, loaded) = vault(Some(
            r#"{ "states": ["OPEN", "DOING", "SHIPPED"], "doneStates": ["SHIPPED"] }"#,
        ));
        let config = loaded.unwrap();

        assert_eq!(config.states, vec!["OPEN", "DOING", "SHIPPED"]);
        assert!(config.is_done_state("SHIPPED"));
        assert!(!config.is_valid_state("TODO"));
        assert_eq!(config.state_next("SHIPPED"), "OPEN");
    }

    #[test]
    fn done_states_that_the_new_vocabulary_dropped_are_forgotten() {
        let (_dir, loaded) = vault(Some(r#"{ "states": ["OPEN", "DONE"] }"#));
        let config = loaded.unwrap();

        assert_eq!(config.done_states, vec!["DONE"]);
    }

    #[test]
    fn a_state_that_is_not_a_state_is_refused() {
        assert!(error(r#"{ "doneStates": ["NOPE"] }"#).contains("doneStates names NOPE"));
        assert!(error(r#"{ "defaultState": "NOPE" }"#).contains("defaultState is NOPE"));
        assert!(error(r#"{ "states": [] }"#).contains("at least one state"));
    }

    #[test]
    fn a_path_leaving_the_vault_is_refused() {
        assert!(error(r#"{ "captureFile": "../escape.md" }"#).contains("may not leave the vault"));
        assert!(error(r#"{ "defaultFile": "/etc/passwd" }"#).contains("must be vault-relative"));
    }

    #[test]
    fn a_misspelled_key_is_refused_and_the_real_ones_are_named() {
        let message = error(r#"{ "stats": ["A"] }"#);

        assert!(message.contains("unknown field `stats`"), "{}", message);
        assert!(message.contains("`states`"), "{}", message);
    }

    #[test]
    fn a_file_that_is_not_json_is_refused() {
        assert!(error("{not json").contains(CONFIG_PATH));
    }

    #[test]
    fn the_default_file_is_named_relative_to_the_vault() {
        let (_dir, loaded) = vault(Some(r#"{ "defaultFile": "inbox/agenda.md" }"#));

        assert_eq!(loaded.unwrap().default_file_relative(), "inbox/agenda.md");
        assert_eq!(
            AgendaConfig::new(PathBuf::from("/v")).default_file_relative(),
            "agenda.md"
        );
    }

    #[test]
    fn handed_in_content_reads_no_config_file() {
        let config = AgendaConfig::from_content(BTreeMap::new());

        assert_eq!(config.default_state, "TODO");
        assert!(config.source.write_file("a.md", "x").is_err());
    }
}
