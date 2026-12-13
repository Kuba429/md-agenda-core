//! A path inside the vault, as a client names it.
//!
//! The rule — relative, never leaving the vault — and the vault's own name for a
//! path (`./a.md` and `a//a.md` are `a.md` and `a/a.md`) were written six ways:
//! `inside_vault`, `overlay_key`, `file_move::clean`, `resolve_vault_path` and
//! the config's `relative_path`. They live here once. What each caller *does*
//! with a refused path is still its own: the config names its file in the
//! message. `links::normalize` is not one of them: it walks a link's `..` from
//! the file the link is in, which is resolving, not checking.

use std::path::{Component, Path};

/// A vault-relative path that has been checked, held by the name the vault
/// lists it under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VaultPath {
    name: String,
}

/// Why a path is not a vault path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outside {
    Absolute,
    Leaves,
}

impl VaultPath {
    /// Refuses an absolute path, or one with a `..` (or a prefix) in it.
    pub(crate) fn check(raw: &str) -> Result<VaultPath, Outside> {
        let path = Path::new(raw);
        if path.is_absolute() {
            return Err(Outside::Absolute);
        }
        for component in path.components() {
            match component {
                Component::Normal(_) | Component::CurDir => {}
                _ => return Err(Outside::Leaves),
            }
        }
        Ok(VaultPath { name: name_of(raw) })
    }

    /// [`check`](Self::check), refused in the words every command uses.
    pub(crate) fn parse(raw: &str) -> Result<VaultPath, String> {
        VaultPath::check(raw).map_err(|outside| match outside {
            Outside::Absolute => format!("Path must be relative to the vault: {}", raw),
            Outside::Leaves => format!("Path may not leave the vault: {}", raw),
        })
    }

    /// The path as the vault lists it: no `./`, no doubled or trailing `/`.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn into_name(self) -> String {
        self.name
    }
}

/// The vault's name for a path that is only looked up, never checked: a lookup
/// of a path outside the vault finds nothing, so it need not be refused.
pub(crate) fn name_of(raw: &str) -> String {
    Path::new(raw)
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_named_the_way_the_vault_lists_it() {
        let named = |raw| VaultPath::parse(raw).unwrap().into_name();
        assert_eq!(named("a.md"), "a.md");
        assert_eq!(named("./notes/a.md"), "notes/a.md");
        assert_eq!(named("notes//./a.md"), "notes/a.md");
        assert_eq!(named("notes/"), "notes");
    }

    #[test]
    fn a_path_leaving_the_vault_is_refused() {
        assert_eq!(VaultPath::check("/etc/passwd"), Err(Outside::Absolute));
        assert_eq!(VaultPath::check("../x.md"), Err(Outside::Leaves));
        assert_eq!(VaultPath::check("a/../../x.md"), Err(Outside::Leaves));
        assert_eq!(
            VaultPath::parse("../x.md"),
            Err("Path may not leave the vault: ../x.md".to_string())
        );
    }
}
