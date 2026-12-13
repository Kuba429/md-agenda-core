//! A bullet as a thing of its own — task or not.
//!
//! Everything else in this crate is about tasks. A *portal* (a bullet embedded
//! somewhere else by its durable id) needs the same identity for a plain bullet,
//! and a client needs to name a bullet it cannot address by `path:line`: the
//! outline editor's document drops blank lines and rewrites indentation, so the
//! line number it would compute is a guess. What it *does* know is where the
//! bullet sits in the tree — the third child of the first child — and that is
//! what a **path** is.
//!
//! The tree is `outline.rs`'s (C10). The web client's parser
//! (`web/frontend/src/utils/markdown.ts::parseMarkdownIntoTree`) must read the
//! same one (`.agent/LOG.md`, *The web's outline reader and core's*).

use serde::Serialize;

use crate::config::AgendaConfig;
use crate::files::content_sha256;
use crate::grep::TaskAddress;
use crate::index::bullet_wearing;
use crate::line;
use crate::outline::Outline;
pub use crate::outlined_file::ChildPosition;
use crate::outlined_file::OutlinedFile;
use crate::repository::{MarkdownTaskRepository, dedent_lines};
use crate::task::{Task, has_state};
use crate::vault_path::VaultPath;

/// One bullet, resolved: where it is, what it says, and what hangs under it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct BulletRef {
    /// `path:line`, 1-based — the address a client can act on *now*.
    pub address: String,
    pub uid: Option<String>,
    /// The child-index path from the file's top level, `3.1`.
    pub path: String,
    /// The bullet's own text: its line without indent and marker, then any
    /// continuation lines (indented prose before the first child bullet),
    /// dedented, joined with `\n`. The `@id(...)` stays in — a client hides
    /// it in the render, never in the text.
    pub text: String,
    /// The subtree: from the first child bullet to the end of the block,
    /// dedented so a direct child sits at column 0. `""` when there is none.
    pub body: String,
    /// The task on this line, resolved as `get --task-id` would, when the line
    /// is one. A client acting on a portal's state or chips needs the task, not
    /// the text.
    pub task: Option<Task>,
}

/// The bullet's own text, as `BulletRef::text` reports it: its line without
/// indent and marker, then its continuation lines dedented. Cheaper than
/// `resolve`, so a scan asks this first and resolves only the bullets it keeps.
pub(crate) fn own_text(outline: &Outline, lines: &[String], index: usize) -> String {
    let code = outline.code();
    let first_child = outline.text_end(index);
    let continuation = dedent_lines(
        &lines[index + 1..first_child],
        &code[index + 1..first_child],
    );
    let own = line::bullet_text(&lines[index]);
    if continuation.trim().is_empty() {
        own
    } else {
        format!("{}\n{}", own, continuation.trim_end())
    }
}

/// The subtree: from the first child bullet to the end of the block, dedented
/// with the rule a task body uses.
fn subtree_text(outline: &Outline, lines: &[String], index: usize) -> String {
    let code = outline.code();
    let end = outline.end(index);
    let first_child = outline.text_end(index);
    dedent_lines(&lines[first_child..end], &code[first_child..end])
}

pub(crate) fn resolve(
    config: &AgendaConfig,
    filename: &str,
    lines: &[String],
    outline: &Outline,
    index: usize,
) -> BulletRef {
    let address = TaskAddress {
        file: filename.to_string(),
        line: index + 1,
    };
    let line = &lines[index];
    let text = own_text(outline, lines, index);
    let body = subtree_text(outline, lines, index);
    let task = if has_state(config, line) {
        Some(MarkdownTaskRepository::new(config).tree(&address))
    } else {
        None
    };

    BulletRef {
        uid: line::uid(line).map(String::from),
        path: outline.path(index),
        address: address.to_string(),
        text,
        body,
        task,
    }
}

/// The bullet at a `path:line` address, or why there is none there.
pub fn bullet_by_address(config: &AgendaConfig, address: &str) -> Result<BulletRef, String> {
    let parsed =
        TaskAddress::parse(address).map_err(|_| format!("{} is not a bullet address", address))?;
    let filename = parsed.file.as_str();
    let Some(file) = OutlinedFile::read(&config.source, filename) else {
        return Err(format!("No such file: {}", filename));
    };
    let index = Some(parsed.index())
        .filter(|&i| i < file.lines().len())
        .ok_or_else(|| format!("No bullet at {}", address))?;
    if !file.outline().is_bullet(index) {
        return Err(format!("No bullet at {}", address));
    }
    Ok(resolve(
        config,
        filename,
        file.lines(),
        file.outline(),
        index,
    ))
}

#[cfg(test)]
/// The bullet wearing `uid`, wherever it has moved to — or `None`. A source
/// that no longer exists is an *answer*: a portal draws it as removed.
pub fn bullet_by_uid(config: &AgendaConfig, uid: &str) -> Option<BulletRef> {
    bullet_by_uid_hashed(config, uid).map(|(bullet, _)| bullet)
}

/// `bullet_by_uid`, and the `sha256` of the file it was read from, as `file-get`
/// answers it: from the same read, so a write handed it back meets the words read.
pub fn bullet_by_uid_hashed(config: &AgendaConfig, uid: &str) -> Option<(BulletRef, String)> {
    let (filename, index) = bullet_wearing(config, uid)?;
    let (file, content) = OutlinedFile::read_content(&config.source, &filename)?;
    let bullet = resolve(config, &filename, file.lines(), file.outline(), index);
    Some((bullet, content_sha256(&content)))
}

/// What a `bullet-set` did.
#[derive(Debug)]
pub enum BulletSet {
    /// The bullet as written, re-read.
    Written(Box<BulletRef>),
    /// The file it is in changed since the read whose hash was expected, or it is
    /// gone: nothing written, and why.
    MovedOn(String),
}

/// `"3.1"` → `[3, 1]`; an empty string is the empty path.
pub fn parse_path(path: &str) -> Result<Vec<usize>, String> {
    if path.trim().is_empty() {
        return Ok(Vec::new());
    }
    path.split('.')
        .map(|step| {
            step.parse::<usize>()
                .map_err(|_| format!("{} is not a bullet path", path))
        })
        .collect()
}

#[cfg(test)]
/// Rewrites the bullet wearing `uid`: its text, its subtree, or both — the
/// write behind a portal, which is why it is addressed by id and not by line.
///
/// `text` is the bullet's own text as `BulletRef::text` reports it: its first
/// line replaces the bullet line (indent and marker kept, and the `@id` put back
/// if the text dropped it — an identity must not die on an edit), its other
/// lines are written as continuation lines at the child indent. `body` is the
/// subtree as `BulletRef::body` reports it, written at the child indent with
/// its own nesting kept. A field not given is left as it was. Answers the bullet
/// re-read from disk, so what is returned is what was kept.
pub fn bullet_set(
    config: &AgendaConfig,
    uid: &str,
    text: Option<&str>,
    body: Option<&str>,
) -> Result<BulletRef, String> {
    match bullet_set_expecting(config, uid, text, body, None)? {
        BulletSet::Written(bullet) => Ok(*bullet),
        BulletSet::MovedOn(why) => Err(why),
    }
}

/// `bullet_set`; `expect`, the `sha256` of the file as last read (`file-get`, `bullet --uid`),
/// makes it `file-set --expect-sha256`'s compare-and-swap: a file that changed
/// since, or a bullet that is gone, is left alone. The hash is of the file the id
/// is in now, so a bullet moved to another file is a change too.
pub fn bullet_set_expecting(
    config: &AgendaConfig,
    uid: &str,
    text: Option<&str>,
    body: Option<&str>,
    expect: Option<&str>,
) -> Result<BulletSet, String> {
    let gone = || format!("No bullet wears id {} any more", uid);
    let Some((filename, index)) = bullet_wearing(config, uid) else {
        return match expect {
            Some(_) => Ok(BulletSet::MovedOn(gone())),
            None => Err(format!("No bullet with id {}", uid)),
        };
    };
    let Some((mut file, content)) = OutlinedFile::read_content(&config.source, &filename) else {
        return match expect {
            Some(_) => Ok(BulletSet::MovedOn(gone())),
            None => Err(format!("No such file: {}", filename)),
        };
    };
    if expect.is_some_and(|expected| content_sha256(&content) != expected) {
        let why = format!("{} changed since it was read", filename);
        return Ok(BulletSet::MovedOn(why));
    }

    let continuation: Option<Vec<&str>> = match text {
        Some(text) => {
            let mut parts = text.split('\n');
            let first = parts.next().unwrap_or("").trim();
            let line = file.line(index);
            let marker = line::bullet_marker(line).unwrap_or("-");
            let own = format!("{}{} {}", line::split_indent(line).0, marker, first);
            let rewritten = line::with_uid(&own, uid);
            file.replace_line(index, rewritten);
            Some(parts.collect())
        }
        None => None,
    };
    file.set_body_like_children(
        index,
        continuation.as_deref(),
        body,
        config.subtask_indent as usize,
    );
    file.commit(&config.source)?;

    bullet_by_address(config, &format!("{}:{}", filename, index + 1))
        .map(|bullet| BulletSet::Written(Box::new(bullet)))
}

/// Puts one bullet line under the bullet wearing `uid`, first or last among its
/// children — the write that sends a portal somewhere. The new line takes the
/// indent the parent's children already use and the parent's own marker; no
/// other line is touched. Answers the new bullet re-read from disk.
pub fn bullet_add(
    config: &AgendaConfig,
    uid: &str,
    text: &str,
    position: ChildPosition,
) -> Result<BulletRef, String> {
    let text = addable_text(text)?;
    let (filename, index) =
        bullet_wearing(config, uid).ok_or_else(|| format!("No bullet with id {}", uid))?;
    let Some(mut file) = OutlinedFile::read(&config.source, &filename) else {
        return Err(format!("No such file: {}", filename));
    };
    let at = file.insert_child(index, position, text, config.subtask_indent as usize);
    answer_added(config, file, at)
}

/// Puts one top-level bullet line at the end of `file` — after its last line
/// that is not blank — for a place that is a whole file rather than a bullet.
/// The file must exist. Answers the new bullet re-read from disk.
pub fn bullet_append_to_file(
    config: &AgendaConfig,
    file: &str,
    text: &str,
) -> Result<BulletRef, String> {
    let text = addable_text(text)?;
    VaultPath::parse(file)?;
    let Some(mut outlined) = OutlinedFile::read(&config.source, file) else {
        return Err(format!("No such file: {}", file));
    };
    let at = outlined.append_bullet_after_content(text);
    answer_added(config, outlined, at)
}

/// The text a new bullet line may carry — one line, not empty.
fn addable_text(text: &str) -> Result<&str, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("The text of a bullet cannot be empty".to_string());
    }
    if text.contains('\n') || text.contains('\r') {
        return Err("A bullet is added one line at a time".to_string());
    }
    Ok(text)
}

fn answer_added(config: &AgendaConfig, file: OutlinedFile, at: usize) -> Result<BulletRef, String> {
    let address = format!("{}:{}", file.filename(), at + 1);
    file.commit(&config.source)?;
    bullet_by_address(config, &address)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outlined(text: &str) -> OutlinedFile {
        OutlinedFile::from_lines("f.md", text.lines().map(String::from).collect())
    }

    /// Two-space and four-space nesting in one file, a continuation line, a
    /// blank line and a fenced block containing something bullet-shaped — the
    /// walk sees exactly the bullets the web parser sees.
    const FILE: &str = "\
# heading
- root one
  - child a
    still child a
    - grand a1

    - grand a2
      ```
      - not a bullet
      ```
  - child b
- root two
- root three";

    #[test]
    fn top_level_children_are_the_roots() {
        assert_eq!(outlined(FILE).outline().children(None), vec![1, 11, 12]);
    }

    #[test]
    fn children_skip_continuation_blank_and_code_lines() {
        let file = outlined(FILE);
        let outline = file.outline();
        assert_eq!(outline.children(Some(1)), vec![2, 10]);
        assert_eq!(outline.children(Some(2)), vec![4, 6]);
        assert_eq!(outline.children(Some(4)), Vec::<usize>::new());
    }

    #[test]
    fn a_path_walks_down_and_reads_back_up() {
        let file = outlined(FILE);
        let outline = file.outline();
        assert_eq!(outline.walk(None, &[0, 0, 1]), Some(6));
        assert_eq!(outline.walk(Some(1), &[1]), Some(10));
        assert_eq!(outline.walk(None, &[]), None);
        assert_eq!(outline.walk(Some(1), &[]), Some(1));
        assert_eq!(outline.walk(None, &[0, 5]), None);

        assert_eq!(outline.path(6), "0.0.1");
        assert_eq!(outline.path(10), "0.1");
        assert_eq!(outline.path(12), "2");
    }

    #[test]
    fn a_path_is_dotted_numbers_or_nothing() {
        assert_eq!(parse_path("3.1").unwrap(), vec![3, 1]);
        assert_eq!(parse_path("").unwrap(), Vec::<usize>::new());
        assert!(parse_path("a.b").is_err());
        assert!(parse_path("1..2").is_err());
    }
}
