use std::path::PathBuf;

/// All knobs the library reads at runtime. Everything that used to be a magic
/// literal scattered through the modules (default file, capture target,
/// indentation widths, initial state) lives here, so behavior is tuned by
/// constructing a different config — not by editing call sites.
#[derive(Debug, Clone)]
pub struct AgendaConfig {
    pub vault_dir: PathBuf,
    /// File that `task_add` appends top-level tasks to.
    pub default_file: PathBuf,
    /// File (relative to the vault) that `task_capture` targets when no
    /// explicit target is given.
    pub capture_file: String,
    /// State given to newly created tasks.
    pub default_state: String,
    /// Indent width used when rendering a task body under its task line.
    pub tab_width: u8,
    /// Extra indent a new subtask gets relative to its parent bullet.
    // TODO: unify with tab_width — subtasks indent by 2 while bodies indent by
    // 4; both should probably derive from one setting, but existing vaults
    // (and tests) encode the 2-space subtask layout.
    pub subtask_indent: u8,
}

impl AgendaConfig {
    pub fn new(vault_dir: PathBuf) -> Self {
        let default_file = vault_dir.join("agenda.md");
        AgendaConfig {
            vault_dir,
            default_file,
            capture_file: "capture.md".to_string(),
            default_state: "TODO".to_string(),
            tab_width: 4,
            subtask_indent: 2,
        }
    }

    pub fn default_file_string(&self) -> String {
        self.default_file.to_string_lossy().to_string()
    }

    pub fn vault_dir_string(&self) -> String {
        self.vault_dir.to_string_lossy().to_string()
    }
}
