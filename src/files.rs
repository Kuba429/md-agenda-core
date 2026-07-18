use crate::config::AgendaConfig;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Resolves a vault-relative file path, refusing anything that could reach
/// outside the vault: absolute paths and `..` components.
fn resolve_vault_path(config: &AgendaConfig, path: &str) -> Result<PathBuf, String> {
    let rel = Path::new(path);
    if rel.is_absolute() {
        return Err(format!("Path must be relative to the vault: {}", path));
    }
    for component in rel.components() {
        match component {
            Component::Normal(_) | Component::CurDir => {}
            _ => return Err(format!("Path may not leave the vault: {}", path)),
        }
    }
    Ok(config.vault_dir.join(rel))
}

fn collect_markdown_files(dir: &Path, base: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            collect_markdown_files(&path, base, out);
        } else if path.extension().is_some_and(|ext| ext == "md") {
            if let Ok(rel) = path.strip_prefix(base) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

/// Every markdown file in the vault, as sorted vault-relative paths.
pub fn files_list(config: &AgendaConfig) -> Vec<String> {
    let mut files = Vec::new();
    collect_markdown_files(&config.vault_dir, &config.vault_dir, &mut files);
    files.sort();
    files
}

/// The file's full content, verbatim.
pub fn file_content_get(config: &AgendaConfig, path: &str) -> Result<String, String> {
    let full = resolve_vault_path(config, path)?;
    fs::read_to_string(&full).map_err(|e| format!("Cannot read {}: {}", path, e))
}

/// Ensures the file exists, creating it empty (with parent directories) when
/// missing, and returns its content. A file that is already there is left
/// exactly as it is — this never clobbers. Used to open a note that should
/// exist to type into (a daily note) without a missing-file error first.
pub fn file_content_ensure(config: &AgendaConfig, path: &str) -> Result<String, String> {
    let full = resolve_vault_path(config, path)?;
    if full.exists() {
        return fs::read_to_string(&full).map_err(|e| format!("Cannot read {}: {}", path, e));
    }
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {}", path, e))?;
    }
    fs::write(&full, "").map_err(|e| format!("Cannot write {}: {}", path, e))?;
    Ok(String::new())
}

/// Writes raw bytes to a vault file (creating parent directories when missing),
/// verbatim — no trailing-newline munging. Binary-safe: for images and other
/// files too large to pass as a CLI argument, whose bytes arrive on stdin.
pub fn file_content_put_bytes(
    config: &AgendaConfig,
    path: &str,
    bytes: &[u8],
) -> Result<(), String> {
    let full = resolve_vault_path(config, path)?;
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {}", path, e))?;
    }
    fs::write(&full, bytes).map_err(|e| format!("Cannot write {}: {}", path, e))
}

/// Reads a vault file's raw bytes, verbatim — the binary-safe counterpart of
/// `file_content_get`, for serving an image back to a client.
pub fn file_content_read_bytes(config: &AgendaConfig, path: &str) -> Result<Vec<u8>, String> {
    let full = resolve_vault_path(config, path)?;
    fs::read(&full).map_err(|e| format!("Cannot read {}: {}", path, e))
}

/// Replaces the file's content wholesale, creating the file (and parent
/// directories) when missing. A trailing newline is ensured — vault files are
/// line-based, and every other writer ends them with one.
pub fn file_content_set(config: &AgendaConfig, path: &str, content: &str) -> Result<(), String> {
    let full = resolve_vault_path(config, path)?;
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {}", path, e))?;
    }
    let mut data = content.to_string();
    if !data.is_empty() && !data.ends_with('\n') {
        data.push('\n');
    }
    fs::write(&full, data).map_err(|e| format!("Cannot write {}: {}", path, e))
}
