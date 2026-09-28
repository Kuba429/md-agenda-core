use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::source::VaultSource;

/// Where a vault's own settings live, if it has any.
pub const CONFIG_PATH: &str = ".agenda/config.json";

/// The vault's `config.json`, as written.
///
/// Every field is optional and falls back to the built-in default, so a file
/// naming one key is a legal config and a vault with no file at all behaves
/// exactly as it did before there was one. Unknown keys are **refused** rather
/// than ignored: a misspelled key that silently does nothing is the failure mode
/// a config file exists to avoid.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ConfigFile {
    /// Every state the vault recognises, in cycle order.
    states: Option<Vec<String>>,
    /// The subset of `states` that mean finished.
    done_states: Option<Vec<String>>,
    /// The state a newly created task is given.
    default_state: Option<String>,
    /// Vault-relative file `add` appends top-level tasks to.
    default_file: Option<String>,
    /// Vault-relative file `capture` targets when given no `--target`.
    capture_file: Option<String>,
    /// What `get` sorts by when no `--sort` is given.
    sort: Option<Vec<String>>,
    /// Indent width a task body is rendered at.
    tab_width: Option<u8>,
    /// Fallback indent step for a new subtask whose parent has no child to copy.
    subtask_indent: Option<u8>,
    /// How `search-bullets` behaves.
    search: Option<SearchFile>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct SearchFile {
    /// The fewest letters, over every word, a query must have before it is run.
    min_length: Option<usize>,
}

/// All knobs the library reads at runtime. Everything that used to be a magic
/// literal scattered through the modules (default file, capture target,
/// indentation widths, initial state) lives here, so behavior is tuned by
/// constructing a different config — not by editing call sites.
#[derive(Debug, Clone)]
pub struct AgendaConfig {
    pub vault_dir: PathBuf,
    /// Where content is read from. `Dir(vault_dir)` normally; `Memory` when the
    /// caller handed the content in. Every reader goes through this, so the two
    /// cannot answer differently about the same text — see `source.rs`.
    pub source: VaultSource,
    /// File that `task_add` appends top-level tasks to.
    pub default_file: PathBuf,
    /// File (relative to the vault) that `task_capture` targets when no
    /// explicit target is given.
    pub capture_file: String,
    /// State given to newly created tasks.
    pub default_state: String,
    /// Every state the library recognises, in cycle order (`state_next` /
    /// `state_prev` walk this list). What counts as a task's state lives here,
    /// not in a hardcoded const, so a vault with its own workflow states is a
    /// matter of config, not a code change.
    pub states: Vec<String>,
    /// The subset of `states` that mean "finished" (`DONE`, `CANCELLED`,
    /// `ARCHIVED` by default). A client asks `is_done_state` rather than
    /// hardcoding its own copy of which states are terminal.
    pub done_states: Vec<String>,
    /// Indent width used when rendering a task body under its task line.
    pub tab_width: u8,
    /// What `get` sorts by when the caller names no `--sort`. Criteria are read
    /// left to right, the first that separates two tasks wins — see
    /// `task::tasks_sort`.
    pub sort: Vec<String>,
    /// Fallback extra indent a new subtask gets relative to its parent bullet,
    /// used only when the parent has no existing child bullet to copy. A subtask
    /// added under a parent that already has children matches their indentation
    /// (see `task::child_indent`) — the file's own convention wins over this
    /// default. Body rendering keeps its own `tab_width`; the two are different
    /// concerns (a new sibling's step vs. how a body is laid out under its task).
    pub subtask_indent: u8,
    /// The fewest letters a `search-bullets` query needs before anything is read —
    /// below it the answer is `tooShort`, so early keystrokes cost nothing.
    pub search_min_length: usize,
}

impl AgendaConfig {
    pub fn new(vault_dir: PathBuf) -> Self {
        let source = VaultSource::Dir(vault_dir.clone());
        Self::with_source(vault_dir, source)
    }

    /// A config reading content handed in rather than a directory. `vault_dir`
    /// is still set (paths in ids stay vault-relative and the states/indent
    /// knobs are unchanged), but nothing reads from it — and nothing may write,
    /// which the CLI enforces before a write command ever gets here.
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

    /// The config a vault-directory run reads through: the built-in defaults,
    /// with the vault's own `.agenda/config.json` applied over them.
    ///
    /// A vault with no file gets the defaults. A file that cannot be read *is*
    /// an error and not a silent fallback: a config that quietly does nothing is
    /// indistinguishable from one that is working, and the states it names decide
    /// what counts as a task at all.
    pub fn load(vault_dir: PathBuf) -> Result<AgendaConfig, String> {
        let mut config = Self::new(vault_dir);
        let path = config.vault_dir.join(CONFIG_PATH);
        let Some(file) = read_config_file(&path)? else {
            return Ok(config);
        };
        config.apply(file)?;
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
            // The default done states are the built-in ones, which a vault with
            // its own vocabulary need not contain. Anything not in the new list
            // is unreachable, so it is dropped rather than left to be validated
            // against a list it was never meant for.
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

    /// The state one step forward in the cycle, wrapping at the end. An
    /// unrecognised state resets to the first — cycling always lands somewhere
    /// valid.
    pub fn state_next(&self, current: &str) -> String {
        self.state_step(current, 1)
    }

    /// The state one step back in the cycle, wrapping at the start.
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

    /// Whether `state` is one this config recognises at all.
    pub fn is_valid_state(&self, state: &str) -> bool {
        self.states.iter().any(|s| s == state)
    }

    /// Whether `state` is a terminal ("done") state.
    pub fn is_done_state(&self, state: &str) -> bool {
        self.done_states.iter().any(|s| s == state)
    }

    pub fn default_file_string(&self) -> String {
        self.default_file.to_string_lossy().to_string()
    }

    pub fn vault_dir_string(&self) -> String {
        self.vault_dir.to_string_lossy().to_string()
    }
}

/// The vault's config file, or None when it has none.
fn read_config_file(path: &Path) -> Result<Option<ConfigFile>, String> {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Cannot read {}: {}", CONFIG_PATH, error)),
    };

    // An empty file is a vault that has one and has not written anything in it.
    if raw.trim().is_empty() {
        return Ok(Some(ConfigFile::default()));
    }

    serde_json::from_str(&raw).map_err(|e| format!("{}: {}", CONFIG_PATH, e))
}

/// A vault-relative path, refused if it could name something outside the vault.
/// The same rule `files.rs` applies to a path a client asks for.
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

    /// A vault with the given `config.json`, or none when `raw` is None.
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

    /// A file naming one key is a legal config: everything it does not mention
    /// keeps the default, so a vault need not restate the whole vocabulary to
    /// change where captures land.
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

    /// The built-in done states are `DONE`/`CANCELLED`/`ARCHIVED`. A vault that
    /// names its own vocabulary and *not* its own done states must not be left
    /// holding three terminal states no task can ever reach.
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

    /// The same containment rule `files.rs` applies to a path a client asks for.
    #[test]
    fn a_path_leaving_the_vault_is_refused() {
        assert!(error(r#"{ "captureFile": "../escape.md" }"#).contains("may not leave the vault"));
        assert!(error(r#"{ "defaultFile": "/etc/passwd" }"#).contains("must be vault-relative"));
    }

    /// A key that does nothing is indistinguishable from a config that is
    /// working, which is the whole failure a config file exists to avoid.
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

    /// `--input` hands content in with no directory behind it, so there is no
    /// file to read and the defaults are the whole answer.
    #[test]
    fn handed_in_content_reads_no_config_file() {
        let config = AgendaConfig::from_content(BTreeMap::new());

        assert_eq!(config.default_state, "TODO");
        assert!(!config.source.is_writable());
    }
}
