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

const MEMORY_REFUSES: &str = "the vault cannot be written to";
const OVERLAY_REFUSES: &str = "this command cannot run into an overlay; nothing was written";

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
            VaultSource::Memory(files) => files.contains_key(&overlay_key(relative)),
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
            VaultSource::Memory(_) => Err(MEMORY_REFUSES.to_string()),
            VaultSource::Overlay(overlay) => overlay.write(relative, content),
        }
    }

    /// A file's bytes, verbatim. `Memory` answers the handed-in content's bytes,
    /// `Overlay` the held content, else the disk's.
    pub fn read_bytes(&self, relative: &str) -> Result<Vec<u8>, String> {
        inside_vault(relative)?;
        let missing = || format!("Cannot read {}", relative);
        match self {
            VaultSource::Dir(dir) => read_disk_bytes(&dir.join(relative), relative),
            VaultSource::Memory(files) => files
                .get(relative)
                .map(|content| content.as_bytes().to_vec())
                .ok_or_else(missing),
            VaultSource::Overlay(overlay) => match overlay.held(relative) {
                Some(content) => Ok(content.into_bytes()),
                None => read_disk_bytes(&overlay.dir.join(relative), relative),
            },
        }
    }

    /// Replaces a file's bytes verbatim — no newline munging — creating its
    /// folder when missing. Only a directory takes it.
    pub fn write_bytes(&self, relative: &str, bytes: &[u8]) -> Result<(), String> {
        let path = self.disk_path(relative)?;
        write_bytes_to_disk(&path, relative, bytes)
    }

    /// A write of text that is not a line edit — a whole-file replace, a
    /// vault-wide index — so nothing an overlay's answer could show. A
    /// directory takes it; an overlay refuses, as it does every whole-file effect.
    pub fn write_whole(&self, relative: &str, content: &str) -> Result<(), String> {
        let path = self.disk_path(relative)?;
        write_to_disk(&path, relative, content)
    }

    /// Writes a file that must not exist yet, creating its folder when missing.
    pub fn write_new(&self, relative: &str, bytes: &[u8]) -> Result<(), String> {
        let path = self.disk_path(relative)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Cannot create {}: {}", relative, e))?;
        }
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut file| std::io::Write::write_all(&mut file, bytes))
            .map_err(|e| format!("Cannot write {}: {}", relative, e))
    }

    /// Removes one file. A folder is refused rather than emptied, and a missing
    /// file is an error, so a delete that did nothing says so.
    pub fn remove(&self, relative: &str) -> Result<(), String> {
        let path = self.disk_path(relative)?;
        if path.is_dir() {
            return Err(format!("{} is a directory, not a file", relative));
        }
        std::fs::remove_file(&path).map_err(|e| format!("Cannot delete {}: {}", relative, e))
    }

    /// Moves a file or a folder in one step, creating the target's folder when
    /// missing.
    pub fn rename(&self, from: &str, to: &str) -> Result<(), String> {
        let from_path = self.disk_path(from)?;
        let to_path = self.disk_path(to)?;
        if let Some(parent) = to_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Cannot make {}: {}", to, e))?;
        }
        std::fs::rename(&from_path, &to_path).map_err(|e| format!("Cannot move {}: {}", from, e))
    }

    /// Whether a folder is there.
    pub fn is_dir(&self, relative: &str) -> bool {
        let under = format!("{}/", overlay_key(relative));
        let held = |files: &BTreeMap<String, String>| files.keys().any(|k| k.starts_with(&under));
        match self {
            VaultSource::Dir(dir) => dir.join(relative).is_dir(),
            VaultSource::Memory(files) => held(files),
            VaultSource::Overlay(overlay) => {
                overlay.dir.join(relative).is_dir() || held(&read_lock(&overlay.files))
            }
        }
    }

    /// Every file under a folder, of every kind, as vault paths starting with
    /// `folder`, sorted. Links are not followed.
    pub fn files_under(&self, folder: &str) -> Vec<String> {
        let folder = overlay_key(folder);
        let under = format!("{folder}/");
        let held = |files: &BTreeMap<String, String>| -> Vec<String> {
            files
                .keys()
                .filter(|k| k.starts_with(&under))
                .cloned()
                .collect()
        };
        let mut found = match self {
            VaultSource::Dir(dir) => disk_files_under(&dir.join(&folder), &folder),
            VaultSource::Memory(files) => held(files),
            VaultSource::Overlay(overlay) => {
                let mut found = disk_files_under(&overlay.dir.join(&folder), &folder);
                found.extend(held(&read_lock(&overlay.files)));
                found
            }
        };
        found.sort();
        found.dedup();
        found
    }

    /// Whether a scratch note about this vault (the id-sequence hint) may be
    /// kept outside it. Only a directory is a vault that outlives the command.
    pub fn may_remember(&self) -> bool {
        matches!(self, VaultSource::Dir(_))
    }

    /// Whether a whole-file effect at this path would be taken — asked by a
    /// caller that must do work (read stdin) before it can make the effect.
    pub fn accepts_whole_file(&self, relative: &str) -> Result<(), String> {
        self.disk_path(relative).map(|_| ())
    }

    /// Where a whole-file effect lands on disk: only a directory takes one.
    fn disk_path(&self, relative: &str) -> Result<PathBuf, String> {
        let path = inside_vault(relative)?;
        match self {
            VaultSource::Dir(dir) => Ok(dir.join(path)),
            VaultSource::Memory(_) => Err(MEMORY_REFUSES.to_string()),
            VaultSource::Overlay(_) => Err(OVERLAY_REFUSES.to_string()),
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
    write_bytes_to_disk(full, relative, content.as_bytes())
}

fn read_disk_bytes(full: &Path, relative: &str) -> Result<Vec<u8>, String> {
    std::fs::read(full).map_err(|e| format!("Cannot read {}: {}", relative, e))
}

fn disk_files_under(dir: &Path, prefix: &str) -> Vec<String> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = format!("{prefix}/{}", entry.file_name().to_string_lossy());
        if kind.is_dir() {
            found.extend(disk_files_under(&entry.path(), &path));
        } else if kind.is_file() {
            found.push(path);
        }
    }
    found
}

fn write_bytes_to_disk(full: &Path, relative: &str, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Cannot create {}: {}", relative, e))?;
    }
    write_atomic(full, bytes).map_err(|e| format!("Cannot write {}: {}", relative, e))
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
    fn missing_file_is_none_not_empty() {
        let source = memory(&[("a.md", "- TODO one\n")]);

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
        std::fs::write(dir.path().join("l.md"), b"- TODO caf\xe9\n").unwrap();
        let source = VaultSource::Dir(dir.path().to_path_buf());

        assert_eq!(
            source.read_string("l.md").as_deref(),
            Some("- TODO caf\u{fffd}\n")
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

    fn on_disk(files: &[(&str, &str)]) -> (tempfile::TempDir, VaultSource) {
        let dir = tempfile::tempdir().unwrap();
        for (path, content) in files {
            let full = dir.path().join(path);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, content).unwrap();
        }
        let source = VaultSource::Dir(dir.path().to_path_buf());
        (dir, source)
    }

    #[test]
    fn read_bytes_answers_each_sources_own_content() {
        let (_dir, disk) = on_disk(&[("a.md", "- disk\n")]);
        assert_eq!(disk.read_bytes("a.md").unwrap(), b"- disk\n");
        assert!(disk.read_bytes("gone.md").is_err());

        let handed = memory(&[("a.md", "- handed\n")]);
        assert_eq!(handed.read_bytes("a.md").unwrap(), b"- handed\n");
        assert!(handed.read_bytes("gone.md").is_err());

        let (_dir, over) = overlay(
            &[("a.md", "- disk\n"), ("b.md", "- b\n")],
            &[("a.md", "- held\n")],
        );
        assert_eq!(over.read_bytes("a.md").unwrap(), b"- held\n");
        assert_eq!(over.read_bytes("b.md").unwrap(), b"- b\n");
    }

    #[test]
    fn write_bytes_is_verbatim_and_only_a_directory_takes_it() {
        let (dir, disk) = on_disk(&[]);
        disk.write_bytes("sub/x.bin", b"\x00\xff no newline")
            .unwrap();
        assert_eq!(
            std::fs::read(dir.path().join("sub/x.bin")).unwrap(),
            b"\x00\xff no newline"
        );
        assert!(disk.write_bytes("../escape", b"x").is_err());

        assert_eq!(
            memory(&[]).write_bytes("a.md", b"x").unwrap_err(),
            MEMORY_REFUSES
        );
        let (odir, over) = overlay(&[], &[]);
        assert_eq!(over.write_bytes("a.md", b"x").unwrap_err(), OVERLAY_REFUSES);
        assert!(!odir.path().join("a.md").exists());
    }

    #[test]
    fn a_whole_write_lands_on_a_directory_and_nowhere_else() {
        let (dir, disk) = on_disk(&[]);
        disk.write_whole("d/a.md", "- x\n").unwrap();
        assert_eq!(std::fs::read(dir.path().join("d/a.md")).unwrap(), b"- x\n");
        assert_eq!(
            memory(&[]).write_whole("a.md", "x").unwrap_err(),
            MEMORY_REFUSES
        );
        let (odir, over) = overlay(&[], &[]);
        assert_eq!(over.write_whole("a.md", "x").unwrap_err(), OVERLAY_REFUSES);
        assert!(!odir.path().join("a.md").exists());
    }

    #[test]
    fn a_handed_in_file_is_found_by_a_dotted_path() {
        let files = memory(&[("d/a.md", "x")]);
        assert!(files.contains("d/a.md"));
        assert!(files.contains("./d/a.md"));
        assert!(files.is_dir("./d"));
    }

    #[test]
    fn a_whole_file_is_accepted_by_a_directory_only() {
        assert!(on_disk(&[]).1.accepts_whole_file("a.md").is_ok());
        assert_eq!(
            memory(&[]).accepts_whole_file("a.md").unwrap_err(),
            MEMORY_REFUSES
        );
        assert_eq!(
            overlay(&[], &[]).1.accepts_whole_file("a.md").unwrap_err(),
            OVERLAY_REFUSES
        );
    }

    #[test]
    fn write_new_refuses_an_existing_file() {
        let (dir, disk) = on_disk(&[("a.md", "- one\n")]);
        assert!(disk.write_new("a.md", b"x").is_err());
        disk.write_new("deep/b.md", b"y").unwrap();
        assert_eq!(std::fs::read(dir.path().join("deep/b.md")).unwrap(), b"y");
        assert!(memory(&[]).write_new("a.md", b"x").is_err());
        assert!(overlay(&[], &[]).1.write_new("a.md", b"x").is_err());
    }

    #[test]
    fn remove_refuses_a_folder_and_a_missing_file() {
        let (dir, disk) = on_disk(&[("a.md", ""), ("d/b.md", "")]);
        assert!(disk.remove("d").unwrap_err().contains("is a directory"));
        assert!(disk.remove("gone.md").is_err());
        disk.remove("a.md").unwrap();
        assert!(!dir.path().join("a.md").exists());
        assert_eq!(
            memory(&[("a.md", "")]).remove("a.md").unwrap_err(),
            MEMORY_REFUSES
        );
        let (odir, over) = overlay(&[("a.md", "")], &[]);
        assert_eq!(over.remove("a.md").unwrap_err(), OVERLAY_REFUSES);
        assert!(odir.path().join("a.md").exists());
    }

    #[test]
    fn rename_moves_a_file_or_a_folder_and_only_on_a_directory() {
        let (dir, disk) = on_disk(&[("a.md", "- a\n"), ("d/b.md", "- b\n")]);
        disk.rename("a.md", "x/a.md").unwrap();
        disk.rename("d", "e/f").unwrap();
        assert!(dir.path().join("x/a.md").exists());
        assert!(dir.path().join("e/f/b.md").exists());
        assert!(!dir.path().join("d").exists());
        assert!(memory(&[("a.md", "")]).rename("a.md", "b.md").is_err());
        assert!(
            overlay(&[("a.md", "")], &[])
                .1
                .rename("a.md", "b.md")
                .is_err()
        );
    }

    #[test]
    fn folders_and_what_is_under_them() {
        let (_dir, disk) = on_disk(&[("d/a.md", ""), ("d/s/i.png", ""), ("o.md", "")]);
        assert!(disk.is_dir("d"));
        assert!(!disk.is_dir("o.md"));
        assert_eq!(disk.files_under("d"), vec!["d/a.md", "d/s/i.png"]);

        let handed = memory(&[("d/a.md", ""), ("o.md", "")]);
        assert!(handed.is_dir("d"));
        assert!(!handed.is_dir("o.md"));
        assert_eq!(handed.files_under("d"), vec!["d/a.md"]);

        let (_dir, over) = overlay(&[("d/a.md", "")], &[("d/new.md", "")]);
        assert!(over.is_dir("d"));
        assert_eq!(over.files_under("d"), vec!["d/a.md", "d/new.md"]);
    }

    #[test]
    fn only_a_directory_remembers() {
        assert!(on_disk(&[]).1.may_remember());
        assert!(!memory(&[]).may_remember());
        assert!(!overlay(&[], &[]).1.may_remember());
    }
}
