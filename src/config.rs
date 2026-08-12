use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::source::VaultSource;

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
    /// Fallback extra indent a new subtask gets relative to its parent bullet,
    /// used only when the parent has no existing child bullet to copy. A subtask
    /// added under a parent that already has children matches their indentation
    /// (see `task::child_indent`) — the file's own convention wins over this
    /// default. Body rendering keeps its own `tab_width`; the two are different
    /// concerns (a new sibling's step vs. how a body is laid out under its task).
    pub subtask_indent: u8,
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
                "CANCELLED".to_string(),
                "ARCHIVED".to_string(),
            ],
            tab_width: 4,
            subtask_indent: 2,
        }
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
