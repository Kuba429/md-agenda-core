//! Where a vault's content comes from.
//!
//! Until now "the vault" meant a directory, and every reader joined
//! `config.vault_dir` with a relative path and hit the filesystem. That is one
//! answer to the question, not the question itself: a client may hold content
//! that has no directory at all — a file's *previous* version, which lives only
//! inside git and which nothing can hand to a parser by path.
//!
//! So the source is named. `Dir` is the vault as it has always been. `Memory`
//! is content handed in whole, keyed by the same vault-relative paths, and it is
//! **read-only by construction**: parsing must never create files (many readers
//! run at once, for unrelated reasons, and a parser that writes to answer a
//! question is a parser that cannot be run concurrently), so there is no write
//! side here to get wrong. A write command asked to run against `Memory` is
//! refused at the CLI boundary before it reaches any of this.
//!
//! The point of putting both behind one type is that **there is one loader, not
//! two**. Every reader takes `&AgendaConfig` already, so nothing above this file
//! knows which source it is reading, and the two cannot drift apart in what they
//! report about the same content.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::fs_utils::{file_lines_get_result, split_lines_lossy};

#[derive(Debug, Clone)]
pub enum VaultSource {
    /// A directory on disk.
    Dir(PathBuf),
    /// Content handed in, keyed by vault-relative path. Read-only.
    Memory(BTreeMap<String, String>),
}

impl VaultSource {
    /// Whether this source can be written to. `Memory` never can.
    pub fn is_writable(&self) -> bool {
        matches!(self, VaultSource::Dir(_))
    }

    /// A file's lines, or `None` when it is not in the source.
    ///
    /// Line splitting goes through the same `split_lines_lossy` the filesystem
    /// reader uses, so a `\r\n` file, a file with no trailing newline and a file
    /// with undecodable bytes all become the same `Vec<String>` whichever side
    /// they arrived from. Ids are `path:line`, so two answers here would be two
    /// different sets of ids for the same text.
    pub fn read_lines(&self, relative: &str) -> Option<Vec<String>> {
        match self {
            VaultSource::Dir(dir) => {
                file_lines_get_result(dir.join(relative).to_string_lossy().as_ref()).ok()
            }
            VaultSource::Memory(files) => {
                files.get(relative).map(|c| split_lines_lossy(c.as_bytes()))
            }
        }
    }

    /// A file's whole content, or `None` when it is not in the source.
    pub fn read_string(&self, relative: &str) -> Option<String> {
        match self {
            VaultSource::Dir(dir) => std::fs::read_to_string(dir.join(relative)).ok(),
            VaultSource::Memory(files) => files.get(relative).cloned(),
        }
    }

    /// Whether a file of any kind is there — an image a note links to as well
    /// as a note.
    pub fn contains(&self, relative: &str) -> bool {
        match self {
            VaultSource::Dir(dir) => dir.join(relative).is_file(),
            VaultSource::Memory(files) => files.contains_key(relative),
        }
    }

    /// Every markdown file, as sorted vault-relative paths.
    ///
    /// A `Memory` source lists exactly what it was handed, including paths that
    /// are not markdown: the caller chose them, and inventing an extension rule
    /// here would silently drop content someone deliberately passed in.
    pub fn list_files(&self) -> Vec<String> {
        match self {
            VaultSource::Dir(dir) => {
                let mut files = Vec::new();
                collect_markdown_files(dir, dir, &mut files);
                files.sort();
                files
            }
            VaultSource::Memory(files) => files.keys().cloned().collect(),
        }
    }
}

fn collect_markdown_files(dir: &std::path::Path, base: &std::path::Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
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
        } else if path.extension().is_some_and(|ext| ext == "md")
            && let Ok(rel) = path.strip_prefix(base)
        {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory(pairs: &[(&str, &str)]) -> VaultSource {
        VaultSource::Memory(
            pairs
                .iter()
                .map(|(p, c)| (p.to_string(), c.to_string()))
                .collect(),
        )
    }

    #[test]
    fn memory_is_never_writable() {
        assert!(!memory(&[]).is_writable());
        assert!(VaultSource::Dir(PathBuf::from(".")).is_writable());
    }

    #[test]
    fn missing_file_is_none_not_empty() {
        let source = memory(&[("a.md", "- one #TODO\n")]);

        assert_eq!(source.read_lines("b.md"), None);
        assert_eq!(source.read_string("b.md"), None);
    }

    /// A task id is `path:line`, so the two sources must split lines identically
    /// or the same text yields two different sets of ids.
    #[test]
    fn line_splitting_matches_the_filesystem_reader() {
        let cases = [
            ("", vec![]),
            ("a", vec!["a"]),
            ("a\n", vec!["a"]),
            ("a\nb", vec!["a", "b"]),
            ("a\r\nb\r\n", vec!["a", "b"]),
            ("a\n\nb\n", vec!["a", "", "b"]),
        ];

        for (content, expected) in cases {
            let source = memory(&[("f.md", content)]);
            assert_eq!(
                source.read_lines("f.md").unwrap(),
                expected,
                "input {:?}",
                content
            );
        }
    }

    #[test]
    fn listing_is_what_was_handed_in() {
        let source = memory(&[("b.md", ""), ("a.md", ""), ("notes/c.md", "")]);

        assert_eq!(source.list_files(), vec!["a.md", "b.md", "notes/c.md"]);
    }
}
