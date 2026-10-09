use crate::config::AgendaConfig;
use crate::fs_utils::write_atomic;
use crate::source::inside_vault;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;

/// Resolves a vault-relative file path, refusing anything that could reach
/// outside the vault: absolute paths and `..` components.
pub(crate) fn resolve_vault_path(config: &AgendaConfig, path: &str) -> Result<PathBuf, String> {
    Ok(config.vault_dir.join(inside_vault(path)?))
}

/// Every markdown file in the vault, as sorted vault-relative paths.
pub fn files_list(config: &AgendaConfig) -> Vec<String> {
    config.source.list_files()
}

/// The file's full content, verbatim.
pub fn file_content_get(config: &AgendaConfig, path: &str) -> Result<String, String> {
    // Resolved first even for a handed-in source: the containment rule ("no
    // absolute paths, no `..`") is about what a client is allowed to *ask for*,
    // and dropping it for one source would make the same request legal in one
    // mode and refused in the other.
    resolve_vault_path(config, path)?;
    config
        .source
        .read_string(path)
        .ok_or_else(|| format!("Cannot read {}", path))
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
    config.source.write_file(path, "")?;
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
    write_atomic(&full, bytes).map_err(|e| format!("Cannot write {}: {}", path, e))
}

/// Reads a vault file's raw bytes, verbatim — the binary-safe counterpart of
/// `file_content_get`, for serving an image back to a client.
pub fn file_content_read_bytes(config: &AgendaConfig, path: &str) -> Result<Vec<u8>, String> {
    let full = resolve_vault_path(config, path)?;
    fs::read(&full).map_err(|e| format!("Cannot read {}: {}", path, e))
}

/// Removes one file. A directory is refused rather than emptied — the one thing a
/// caller deleting a file never means — and a missing file is an error, so a
/// delete that did nothing says so.
pub fn file_content_delete(config: &AgendaConfig, path: &str) -> Result<(), String> {
    let full = resolve_vault_path(config, path)?;
    if full.is_dir() {
        return Err(format!("{} is a directory, not a file", path));
    }
    fs::remove_file(&full).map_err(|e| format!("Cannot delete {}: {}", path, e))
}

/// What `file-get` answers as `sha256`, and `file-set --expect-sha256` compares:
/// the hash of the content as read, lowercase hex.
pub fn content_sha256(content: &str) -> String {
    Sha256::digest(content.as_bytes())
        .iter()
        .map(|byte| format!("{:02x}", byte))
        .collect()
}

#[derive(Debug, PartialEq)]
pub enum Swap {
    Written,
    MovedOn,
}

/// `file_content_set`, but only over the content the caller read: a file whose
/// hash is no longer `expected` — or that is gone — is left as it is, so a
/// read–splice–write cannot overwrite a write that landed in between.
pub fn file_content_swap(
    config: &AgendaConfig,
    path: &str,
    content: &str,
    expected: &str,
) -> Result<Swap, String> {
    resolve_vault_path(config, path)?;
    let unchanged = config
        .source
        .read_string(path)
        .is_some_and(|current| content_sha256(&current) == expected);
    if !unchanged {
        return Ok(Swap::MovedOn);
    }
    file_content_set(config, path, content)?;
    Ok(Swap::Written)
}

/// `file_content_set`, but only where no file is: one made meanwhile by
/// someone else is left as it is.
pub fn file_content_create(
    config: &AgendaConfig,
    path: &str,
    content: &str,
) -> Result<Swap, String> {
    resolve_vault_path(config, path)?;
    if config.source.contains(path) {
        return Ok(Swap::MovedOn);
    }
    file_content_set(config, path, content)?;
    Ok(Swap::Written)
}

/// Replaces the file's content wholesale, creating the file (and parent
/// directories) when missing.
pub fn file_content_set(config: &AgendaConfig, path: &str, content: &str) -> Result<(), String> {
    config.source.write_file(path, &content_as_written(content))
}

/// What `file_content_set` puts on disk for this content: a trailing newline
/// is ensured — vault files are line-based, and every other writer ends them
/// with one.
pub fn content_as_written(content: &str) -> String {
    let mut data = content.to_string();
    if !data.is_empty() && !data.ends_with('\n') {
        data.push('\n');
    }
    data
}
