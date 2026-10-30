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
//! `Overlay` is the directory with some files' content handed in instead: what
//! a client holds that it has not written yet. A write lands in the overlay,
//! never on disk, and the overlay remembers what each file held before, so the
//! command's answer can say what it *would* have written. A later read in the
//! same command sees the write — `capture` reads back the task it just made.
//!
//! The point of putting them behind one type is that **there is one loader, not
//! two**. Every reader takes `&AgendaConfig` already, so nothing above this file
//! knows which source it is reading, and they cannot drift apart in what they
//! report about the same content.

use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use serde::Serialize;

use crate::fs_utils::{file_lines_get_result, split_lines_lossy, write_atomic};

#[derive(Debug, Clone)]
pub enum VaultSource {
    /// A directory on disk.
    Dir(PathBuf),
    /// Content handed in, keyed by vault-relative path. Read-only.
    Memory(BTreeMap<String, String>),
    /// A directory, with some files' content handed in instead. Shared, so a
    /// cloned config writes into the same overlay.
    Overlay(Arc<Overlay>),
}

#[derive(Debug)]
pub struct Overlay {
    dir: PathBuf,
    files: RwLock<BTreeMap<String, String>>,
    /// Each file a write reached, with what it held before the first one —
    /// `None` when it did not exist.
    before: RwLock<BTreeMap<String, Option<String>>>,
}

/// A file a command changed in an overlay: what it held, and what it holds now.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileChange {
    pub path: String,
    pub before: Option<String>,
    pub after: String,
}

impl Overlay {
    /// Every path must name a file inside the vault the way the vault names it
    /// — `notes/a.md`, never `./notes/a.md` — or the overlay and the directory
    /// would hold one file under two names.
    pub fn new(dir: PathBuf, files: BTreeMap<String, String>) -> Result<Overlay, String> {
        for path in files.keys() {
            inside_vault(path)?;
            if overlay_key(path) != *path {
                return Err(format!(
                    "--overlay paths are written as the vault names them, not {}",
                    path
                ));
            }
        }
        Ok(Overlay {
            dir,
            files: RwLock::new(files),
            before: RwLock::new(BTreeMap::new()),
        })
    }

    /// The files this command changed, in path order. A file written back
    /// exactly as it was is not one.
    pub fn changes(&self) -> Vec<FileChange> {
        let files = read_lock(&self.files);
        read_lock(&self.before)
            .iter()
            .filter_map(|(path, before)| {
                let after = files.get(path)?;
                if before.as_ref() == Some(after) {
                    return None;
                }
                Some(FileChange {
                    path: path.clone(),
                    before: before.clone(),
                    after: after.clone(),
                })
            })
            .collect()
    }

    fn held(&self, relative: &str) -> Option<String> {
        read_lock(&self.files).get(&overlay_key(relative)).cloned()
    }

    fn write(&self, relative: &str, content: &str) -> Result<(), String> {
        let key = overlay_key(relative);
        if !read_lock(&self.before).contains_key(&key) {
            let before = self.current(&key)?;
            write_lock(&self.before).insert(key.clone(), before);
        }
        write_lock(&self.files).insert(key, content.to_string());
        Ok(())
    }

    /// What a file holds now, overlay first. A file on disk that is not text is
    /// refused rather than reported missing: its `before` would claim the
    /// file did not exist.
    fn current(&self, key: &str) -> Result<Option<String>, String> {
        if let Some(held) = self.held(key) {
            return Ok(Some(held));
        }
        let full = self.dir.join(key);
        if !full.exists() {
            return Ok(None);
        }
        std::fs::read_to_string(&full)
            .map(Some)
            .map_err(|e| format!("Cannot read {}: {}", key, e))
    }
}

impl VaultSource {
    /// Whether this source can be written to. `Memory` never can.
    pub fn is_writable(&self) -> bool {
        !matches!(self, VaultSource::Memory(_))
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
            VaultSource::Dir(dir) => read_lines_from_disk(dir, relative),
            VaultSource::Memory(files) => {
                files.get(relative).map(|c| split_lines_lossy(c.as_bytes()))
            }
            VaultSource::Overlay(overlay) => match overlay.held(relative) {
                Some(content) => Some(split_lines_lossy(content.as_bytes())),
                None => read_lines_from_disk(&overlay.dir, relative),
            },
        }
    }

    /// A file's whole content, or `None` when it is not in the source. Undecodable bytes
    /// read as `U+FFFD`, as every line read does (C1).
    pub fn read_string(&self, relative: &str) -> Option<String> {
        match self {
            VaultSource::Dir(dir) => read_lossy(&dir.join(relative)),
            VaultSource::Memory(files) => files.get(relative).cloned(),
            VaultSource::Overlay(overlay) => overlay
                .held(relative)
                .or_else(|| read_lossy(&overlay.dir.join(relative))),
        }
    }

    /// Whether a file of any kind is there — an image a note links to as well
    /// as a note.
    pub fn contains(&self, relative: &str) -> bool {
        match self {
            VaultSource::Dir(dir) => dir.join(relative).is_file(),
            VaultSource::Memory(files) => files.contains_key(relative),
            VaultSource::Overlay(overlay) => {
                overlay.held(relative).is_some() || overlay.dir.join(relative).is_file()
            }
        }
    }

    /// The paths whose content was handed in over a directory, sorted. Empty
    /// for any other source.
    pub fn overlaid_files(&self) -> Vec<String> {
        match self {
            VaultSource::Overlay(overlay) => read_lock(&overlay.files).keys().cloned().collect(),
            _ => Vec::new(),
        }
    }

    /// Whether this path's content was handed in rather than read from disk.
    pub fn is_overlaid(&self, relative: &str) -> bool {
        match self {
            VaultSource::Overlay(overlay) => overlay.held(relative).is_some(),
            _ => false,
        }
    }

    /// Replaces a file's whole content, creating its folder when missing. Every
    /// write of a vault file's text goes through here; under an overlay it lands
    /// in the overlay instead of on disk.
    pub fn write_file(&self, relative: &str, content: &str) -> Result<(), String> {
        let path = inside_vault(relative)?;
        match self {
            VaultSource::Dir(dir) => write_to_disk(&dir.join(path), relative, content),
            VaultSource::Memory(_) => Err("the vault cannot be written to".to_string()),
            VaultSource::Overlay(overlay) => overlay.write(relative, content),
        }
    }

    /// Every markdown file, as sorted vault-relative paths.
    ///
    /// A `Memory` source lists exactly what it was handed, including paths that
    /// are not markdown: the caller chose them, and inventing an extension rule
    /// here would silently drop content someone deliberately passed in. An
    /// `Overlay` lists the directory's and the overlay's together, so a file
    /// that exists only in the overlay is there.
    pub fn list_files(&self) -> Vec<String> {
        match self {
            VaultSource::Dir(dir) => markdown_files(dir),
            VaultSource::Memory(files) => files.keys().cloned().collect(),
            VaultSource::Overlay(overlay) => {
                let mut files = markdown_files(&overlay.dir);
                files.extend(read_lock(&overlay.files).keys().cloned());
                files.sort();
                files.dedup();
                files
            }
        }
    }
}

/// Refuses a path that could reach outside the vault: an absolute one, or one
/// with a `..` in it.
pub(crate) fn inside_vault(path: &str) -> Result<&Path, String> {
    let relative = Path::new(path);
    if relative.is_absolute() {
        return Err(format!("Path must be relative to the vault: {}", path));
    }
    for component in relative.components() {
        match component {
            Component::Normal(_) | Component::CurDir => {}
            _ => return Err(format!("Path may not leave the vault: {}", path)),
        }
    }
    Ok(relative)
}

/// The path as the vault names it: `./a.md` and `a.md` are one file.
fn overlay_key(relative: &str) -> String {
    Path::new(relative)
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// A poisoned lock means a reader panicked mid-command; the map itself is
/// still whole, and the command is about to fail anyway.
fn read_lock<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write_lock<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    lock.write()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn read_lines_from_disk(dir: &Path, relative: &str) -> Option<Vec<String>> {
    file_lines_get_result(dir.join(relative).to_string_lossy().as_ref()).ok()
}

fn write_to_disk(full: &Path, relative: &str, content: &str) -> Result<(), String> {
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Cannot create {}: {}", relative, e))?;
    }
    write_atomic(full, content.as_bytes()).map_err(|e| format!("Cannot write {}: {}", relative, e))
}

fn read_lossy(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn markdown_files(dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    let mut walked = HashSet::new();
    collect_markdown_files(dir, dir, &mut walked, &mut files);
    files.sort();
    files
}

/// A linked folder is followed, but a folder already walked is not walked again: a link
/// back up (`a/up -> ..`) would otherwise list every file under it once per lap.
fn collect_markdown_files(
    dir: &Path,
    base: &Path,
    walked: &mut HashSet<PathBuf>,
    out: &mut Vec<String>,
) {
    if !walked.insert(dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf())) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            collect_markdown_files(&path, base, walked, out);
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
    fn a_write_creates_the_folder_and_replaces_the_file_whole() {
        let dir = tempfile::tempdir().unwrap();
        let source = VaultSource::Dir(dir.path().to_path_buf());

        source.write_file("notes/new.md", "- one\n").unwrap();
        source.write_file("notes/new.md", "- two\n").unwrap();

        assert_eq!(source.read_string("notes/new.md").unwrap(), "- two\n");
    }

    #[test]
    fn a_write_outside_the_vault_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let source = VaultSource::Dir(dir.path().join("vault"));

        assert!(source.write_file("../escape.md", "x").is_err());
        assert!(source.write_file("/tmp/escape.md", "x").is_err());
        assert!(!dir.path().join("escape.md").exists());
    }

    #[test]
    fn handed_in_content_refuses_a_write() {
        assert!(memory(&[]).write_file("a.md", "x").is_err());
    }

    #[test]
    fn a_file_that_is_not_utf8_reads_with_replacement_characters() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("l.md"), b"- caf\xe9 #TODO\n").unwrap();
        let source = VaultSource::Dir(dir.path().to_path_buf());

        assert_eq!(
            source.read_string("l.md").as_deref(),
            Some("- caf\u{fffd} #TODO\n")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_back_up_lists_each_file_once() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("a")).unwrap();
        std::fs::write(dir.path().join("a/n.md"), "- n\n").unwrap();
        std::os::unix::fs::symlink("..", dir.path().join("a/up")).unwrap();

        assert_eq!(markdown_files(dir.path()), vec!["a/n.md"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_in_folder_is_still_walked() {
        let vault = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("x.md"), "- x\n").unwrap();
        std::os::unix::fs::symlink(outside.path(), vault.path().join("linked")).unwrap();

        assert_eq!(markdown_files(vault.path()), vec!["linked/x.md"]);
    }

    fn overlay(disk: &[(&str, &str)], held: &[(&str, &str)]) -> (tempfile::TempDir, VaultSource) {
        let dir = tempfile::tempdir().unwrap();
        for (path, content) in disk {
            let full = dir.path().join(path);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, content).unwrap();
        }
        let files = held
            .iter()
            .map(|(p, c)| (p.to_string(), c.to_string()))
            .collect();
        let overlay = Overlay::new(dir.path().to_path_buf(), files).unwrap();
        (dir, VaultSource::Overlay(Arc::new(overlay)))
    }

    fn changes(source: &VaultSource) -> Vec<FileChange> {
        match source {
            VaultSource::Overlay(overlay) => overlay.changes(),
            _ => panic!("not an overlay"),
        }
    }

    #[test]
    fn an_overlay_reads_what_it_holds_and_the_disk_for_the_rest() {
        let (_dir, source) = overlay(
            &[("a.md", "- on disk\n"), ("b.md", "- b on disk\n")],
            &[("a.md", "- held\n"), ("new.md", "- only held\n")],
        );

        assert_eq!(source.read_string("a.md").unwrap(), "- held\n");
        assert_eq!(source.read_string("./a.md").unwrap(), "- held\n");
        assert_eq!(source.read_lines("b.md").unwrap(), vec!["- b on disk"]);
        assert_eq!(source.read_lines("new.md").unwrap(), vec!["- only held"]);
        assert!(source.contains("new.md"));
        assert!(source.is_overlaid("a.md"));
        assert!(!source.is_overlaid("b.md"));
        assert_eq!(source.read_string("missing.md"), None);
    }

    #[test]
    fn an_overlay_splits_lines_as_the_filesystem_reader_does() {
        let cases = [
            ("", vec![]),
            ("a", vec!["a"]),
            ("a\n", vec!["a"]),
            ("a\nb", vec!["a", "b"]),
            ("a\r\nb\r\n", vec!["a", "b"]),
            ("a\n\nb\n", vec!["a", "", "b"]),
        ];

        for (content, expected) in cases {
            let (_dir, source) = overlay(&[], &[("f.md", content)]);
            assert_eq!(
                source.read_lines("f.md").unwrap(),
                expected,
                "input {:?}",
                content
            );
        }
    }

    #[test]
    fn an_overlay_lists_the_directory_and_what_it_holds() {
        let (_dir, source) = overlay(
            &[("b.md", ""), ("notes/c.md", ""), ("image.png", "")],
            &[("a.md", ""), ("b.md", "")],
        );

        assert_eq!(source.list_files(), vec!["a.md", "b.md", "notes/c.md"]);
    }

    #[test]
    fn a_write_into_an_overlay_never_reaches_the_disk() {
        let (dir, source) = overlay(&[("a.md", "- one\n")], &[]);

        source.write_file("a.md", "- two\n").unwrap();
        source.write_file("sub/new.md", "- new\n").unwrap();

        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.md")).unwrap(),
            "- one\n"
        );
        assert!(!dir.path().join("sub").exists());
        assert_eq!(source.read_string("a.md").unwrap(), "- two\n");
        assert_eq!(source.list_files(), vec!["a.md", "sub/new.md"]);
    }

    /// `before` is what the file held when the command first touched it —
    /// the overlay's content when it held one, the disk's otherwise — however
    /// many writes follow.
    #[test]
    fn an_overlay_remembers_what_each_file_held_before_the_first_write() {
        let (_dir, source) = overlay(
            &[("disk.md", "- disk\n"), ("held.md", "- stale\n")],
            &[("held.md", "- held\n")],
        );

        source.write_file("disk.md", "- first\n").unwrap();
        source.write_file("./disk.md", "- second\n").unwrap();
        source.write_file("held.md", "- changed\n").unwrap();
        source.write_file("new.md", "- new\n").unwrap();

        assert_eq!(
            changes(&source),
            vec![
                FileChange {
                    path: "disk.md".to_string(),
                    before: Some("- disk\n".to_string()),
                    after: "- second\n".to_string(),
                },
                FileChange {
                    path: "held.md".to_string(),
                    before: Some("- held\n".to_string()),
                    after: "- changed\n".to_string(),
                },
                FileChange {
                    path: "new.md".to_string(),
                    before: None,
                    after: "- new\n".to_string(),
                },
            ]
        );
    }

    #[test]
    fn a_file_written_back_as_it_was_is_not_a_change() {
        let (_dir, source) = overlay(&[("a.md", "- same\n")], &[]);

        source.write_file("a.md", "- same\n").unwrap();

        assert_eq!(changes(&source), vec![]);
    }

    #[test]
    fn a_cloned_source_writes_into_the_same_overlay() {
        let (_dir, source) = overlay(&[], &[]);

        source.clone().write_file("a.md", "- x\n").unwrap();

        assert_eq!(source.read_string("a.md").unwrap(), "- x\n");
    }

    #[test]
    fn an_overlay_path_must_be_inside_the_vault_and_written_plainly() {
        for path in ["../escape.md", "/tmp/escape.md", "./a.md", "notes//a.md"] {
            let files = [(path.to_string(), String::new())].into_iter().collect();
            assert!(
                Overlay::new(PathBuf::from("/v"), files).is_err(),
                "{}",
                path
            );
        }
    }

    #[test]
    fn listing_is_what_was_handed_in() {
        let source = memory(&[("b.md", ""), ("a.md", ""), ("notes/c.md", "")]);

        assert_eq!(source.list_files(), vec!["a.md", "b.md", "notes/c.md"]);
    }
}
