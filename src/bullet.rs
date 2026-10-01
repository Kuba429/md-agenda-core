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
//! The walk here must agree with the web client's parser
//! (`web/frontend/src/utils/markdown.ts::parseMarkdownIntoTree`): only bullet
//! lines outside fenced code are nodes, a node's parent is the nearest earlier
//! node with a strictly smaller indent, and blank or continuation lines are
//! nobody's children.

use serde::Serialize;

use crate::code_block::code_lines;
use crate::config::AgendaConfig;
use crate::files::resolve_vault_path;
use crate::fs_utils::file_lines_write;
use crate::index::line_with_id;
use crate::task::{
    Task, body_end, child_indent, compute_line_indent, dedent_lines, has_state, is_line_bullet,
    task_get_by_id,
};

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

/// The bullet's own text and its subtree, split where the first child bullet
/// begins. Both are dedented with the rule a task body uses.
fn split_text_and_body(lines: &[String], index: usize) -> (String, String) {
    let code = code_lines(lines);
    let indent = compute_line_indent(&lines[index]);
    let end = body_end(lines, index + 1, indent);

    let first_child = (index + 1..end)
        .find(|&i| is_node(lines, &code, i))
        .unwrap_or(end);

    let continuation = dedent_lines(
        &lines[index + 1..first_child],
        &code[index + 1..first_child],
    );
    let body = dedent_lines(&lines[first_child..end], &code[first_child..end]);

    let own = bullet_text(&lines[index]);
    let text = if continuation.trim().is_empty() {
        own
    } else {
        format!("{}\n{}", own, continuation.trim_end())
    };
    (text, body)
}

/// The line's text as a client sees it: indent and bullet marker gone, the
/// rest — `@id` included — as written.
pub(crate) fn bullet_text(line: &str) -> String {
    let trimmed = line.trim_start();
    trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .or_else(|| trimmed.strip_prefix("+ "))
        .unwrap_or(trimmed)
        .trim_end()
        .to_string()
}

pub(crate) fn resolve(
    config: &AgendaConfig,
    filename: &str,
    lines: &[String],
    index: usize,
) -> BulletRef {
    let address = format!("{}:{}", filename, index + 1);
    let line = &lines[index];
    let (text, body) = split_text_and_body(lines, index);
    let task = if has_state(config, line) {
        Some(task_get_by_id(config, &address))
    } else {
        None
    };

    BulletRef {
        uid: Task::from_string(config, line, "").uid,
        path: bullet_path(lines, index),
        address,
        text,
        body,
        task,
    }
}

/// The bullet at a `path:line` address, or why there is none there.
pub fn bullet_by_address(config: &AgendaConfig, address: &str) -> Result<BulletRef, String> {
    let (filename, line) = address
        .rsplit_once(':')
        .ok_or_else(|| format!("{} is not a bullet address", address))?;
    let line_number: usize = line
        .parse()
        .map_err(|_| format!("{} is not a bullet address", address))?;
    let Some(lines) = config.source.read_lines(filename) else {
        return Err(format!("No such file: {}", filename));
    };
    let index = line_number
        .checked_sub(1)
        .filter(|&i| i < lines.len())
        .ok_or_else(|| format!("No bullet at {}", address))?;
    if !is_node(&lines, &code_lines(&lines), index) {
        return Err(format!("No bullet at {}", address));
    }
    Ok(resolve(config, filename, &lines, index))
}

/// The bullet wearing `uid`, wherever it has moved to — or `None`. A source
/// that no longer exists is an *answer*: a portal draws it as removed.
pub fn bullet_by_uid(config: &AgendaConfig, uid: &str) -> Option<BulletRef> {
    let (filename, index) = bullet_line_by_uid(config, uid)?;
    let lines = config.source.read_lines(&filename)?;
    Some(resolve(config, &filename, &lines, index))
}

/// The file and 0-based line of the bullet wearing `uid`, anywhere in the
/// vault. Files are visited in sorted order and lines top to bottom, so two
/// bullets sharing an id (a copied line, until the next index pass) answer the
/// same one every time.
pub fn bullet_line_by_uid(config: &AgendaConfig, uid: &str) -> Option<(String, usize)> {
    for filename in config.source.list_files() {
        let Some(lines) = config.source.read_lines(&filename) else {
            continue;
        };
        let code = code_lines(&lines);
        for i in 0..lines.len() {
            if !is_node(&lines, &code, i) {
                continue;
            }
            if Task::from_string(config, &lines[i], "").uid.as_deref() == Some(uid) {
                return Some((filename, i));
            }
        }
    }
    None
}

/// Whether line `i` is a node of the outline: a bullet, and not inside a fence.
pub(crate) fn is_node(lines: &[String], code: &[bool], i: usize) -> bool {
    !code[i] && is_line_bullet(&lines[i])
}

/// The 0-based indexes of the bullet lines that are direct children of the
/// bullet at `parent` — deeper, and with no bullet between them and the parent
/// that is at the parent's level or shallower. `None` is the file's top level:
/// every bullet with no shallower bullet before it.
pub fn child_bullet_lines(lines: &[String], parent: Option<usize>) -> Vec<usize> {
    let code = code_lines(lines);
    let mut children = Vec::new();

    let (start, parent_indent) = match parent {
        Some(index) => (index + 1, Some(compute_line_indent(&lines[index]))),
        None => (0, None),
    };

    // The indent of the shallowest bullet seen since the parent that is still
    // deeper than it: a bullet is a direct child only while nothing between it
    // and the parent is at its level or above.
    let mut child_indent: Option<usize> = None;

    for i in start..lines.len() {
        if !is_node(lines, &code, i) {
            continue;
        }
        let indent = compute_line_indent(&lines[i]);

        if let Some(limit) = parent_indent
            && indent <= limit
        {
            break;
        }

        match child_indent {
            Some(level) if indent > level => continue,
            _ => {
                child_indent = Some(indent);
                children.push(i);
            }
        }
    }

    children
}

/// Follows `path` (child indexes) from `start` — a line index, or `None` for the
/// file's top level — and answers the line reached, or `None` when a step does
/// not exist.
pub fn walk_path(lines: &[String], start: Option<usize>, path: &[usize]) -> Option<usize> {
    let mut at = start;
    for step in path {
        let children = child_bullet_lines(lines, at);
        at = Some(*children.get(*step)?);
    }
    at
}

/// The bullet one level out from the one at `index`, or `None` at the top.
pub(crate) fn parent_bullet_line(lines: &[String], code: &[bool], index: usize) -> Option<usize> {
    let indent = compute_line_indent(&lines[index]);
    (0..index)
        .rev()
        .find(|&i| is_node(lines, code, i) && compute_line_indent(&lines[i]) < indent)
}

/// The inverse of `walk_path`: the child-index path from the file's top level
/// to the bullet at `index`, written `3.1`. What the web client turns into the
/// positional bullet id `b3.1`.
pub fn bullet_path(lines: &[String], index: usize) -> String {
    let code = code_lines(lines);
    let mut steps: Vec<usize> = Vec::new();
    let mut at = index;

    loop {
        let parent = parent_bullet_line(lines, &code, at);
        let siblings = child_bullet_lines(lines, parent);
        let Some(position) = siblings.iter().position(|&i| i == at) else {
            return String::new();
        };
        steps.push(position);
        match parent {
            Some(p) => at = p,
            None => break,
        }
    }

    steps.reverse();
    steps
        .iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>()
        .join(".")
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

/// The bullet marker a line was written with, so a rewrite keeps it.
fn marker_of(line: &str) -> &'static str {
    let trimmed = line.trim_start();
    if trimmed.starts_with("* ") {
        "*"
    } else if trimmed.starts_with("+ ") {
        "+"
    } else {
        "-"
    }
}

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
    if !config.source.is_writable() {
        return Err("the vault cannot be written to".to_string());
    }
    let (filename, index) =
        bullet_line_by_uid(config, uid).ok_or_else(|| format!("No bullet with id {}", uid))?;
    let Some(mut lines) = config.source.read_lines(&filename) else {
        return Err(format!("No such file: {}", filename));
    };

    let line = lines[index].clone();
    let indent = compute_line_indent(&line);
    let indent_text: String = line.chars().take_while(|c| c.is_whitespace()).collect();
    let marker = marker_of(&line);
    // Read before the subtree is drained — it is the subtree that says how deep
    // a child sits in this file.
    let base = " ".repeat(child_indent(&lines, index, indent, config));

    let code = code_lines(&lines);
    let end = body_end(&lines, index + 1, indent);
    let first_child = (index + 1..end)
        .find(|&i| is_node(&lines, &code, i))
        .unwrap_or(end);
    let kept_continuation: Vec<String> = lines[index + 1..first_child].to_vec();
    let kept_body: Vec<String> = lines[first_child..end].to_vec();
    lines.drain(index + 1..end);

    let mut inserted: Vec<String> = Vec::new();
    match text {
        Some(text) => {
            let mut parts = text.split('\n');
            let first = parts.next().unwrap_or("").trim();
            let own = format!("{}{} {}", indent_text, marker, first);
            lines[index] = line_with_id(&own, uid);
            for continuation in parts {
                inserted.push(indent_child_line(&base, continuation));
            }
        }
        None => inserted.extend(kept_continuation),
    }
    match body {
        Some(body) => {
            if !body.trim().is_empty() {
                for body_line in body.split('\n') {
                    inserted.push(indent_child_line(&base, body_line));
                }
            }
        }
        None => inserted.extend(kept_body),
    }
    for (offset, inserted_line) in inserted.into_iter().enumerate() {
        lines.insert(index + 1 + offset, inserted_line);
    }

    let path = config.vault_dir.join(&filename);
    file_lines_write(path.to_string_lossy().as_ref(), &lines)
        .map_err(|e| format!("Cannot write {}: {}", filename, e))?;

    bullet_by_address(config, &format!("{}:{}", filename, index + 1))
}

/// Where among a bullet's children a new one goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChildPosition {
    First,
    Last,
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
    let text = addable_text(config, text)?;
    let (filename, index) =
        bullet_line_by_uid(config, uid).ok_or_else(|| format!("No bullet with id {}", uid))?;
    let Some(lines) = config.source.read_lines(&filename) else {
        return Err(format!("No such file: {}", filename));
    };

    let line = &lines[index];
    let indent = compute_line_indent(line);
    let base = " ".repeat(child_indent(&lines, index, indent, config));
    let new_line = format!("{}{} {}", base, marker_of(line), text);

    let end = body_end(&lines, index + 1, indent);
    let at = match position {
        ChildPosition::Last => end,
        ChildPosition::First => {
            let code = code_lines(&lines);
            (index + 1..end)
                .find(|&i| is_node(&lines, &code, i))
                .unwrap_or(end)
        }
    };
    insert_and_answer(config, &filename, lines, at, new_line)
}

/// Puts one top-level bullet line at the end of `file` — after its last line
/// that is not blank — for a place that is a whole file rather than a bullet.
/// The file must exist. Answers the new bullet re-read from disk.
pub fn bullet_append_to_file(
    config: &AgendaConfig,
    file: &str,
    text: &str,
) -> Result<BulletRef, String> {
    let text = addable_text(config, text)?;
    resolve_vault_path(config, file)?;
    let Some(lines) = config.source.read_lines(file) else {
        return Err(format!("No such file: {}", file));
    };
    let at = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(0, |last| last + 1);
    insert_and_answer(config, file, lines, at, format!("- {}", text))
}

/// The text a new bullet line may carry — one line, not empty — once the vault
/// is known to take writes.
fn addable_text<'a>(config: &AgendaConfig, text: &'a str) -> Result<&'a str, String> {
    if !config.source.is_writable() {
        return Err("the vault cannot be written to".to_string());
    }
    let text = text.trim();
    if text.is_empty() {
        return Err("The text of a bullet cannot be empty".to_string());
    }
    if text.contains('\n') || text.contains('\r') {
        return Err("A bullet is added one line at a time".to_string());
    }
    Ok(text)
}

fn insert_and_answer(
    config: &AgendaConfig,
    filename: &str,
    mut lines: Vec<String>,
    at: usize,
    new_line: String,
) -> Result<BulletRef, String> {
    lines.insert(at, new_line);

    let path = config.vault_dir.join(filename);
    file_lines_write(path.to_string_lossy().as_ref(), &lines)
        .map_err(|e| format!("Cannot write {}: {}", filename, e))?;

    bullet_by_address(config, &format!("{}:{}", filename, at + 1))
}

/// A line of a subtree, indented under its bullet. Blank lines stay blank.
fn indent_child_line(base: &str, line: &str) -> String {
    if line.trim().is_empty() {
        String::new()
    } else {
        format!("{}{}", base, line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(String::from).collect()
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
        assert_eq!(child_bullet_lines(&lines(FILE), None), vec![1, 11, 12]);
    }

    #[test]
    fn children_skip_continuation_blank_and_code_lines() {
        let file = lines(FILE);
        assert_eq!(child_bullet_lines(&file, Some(1)), vec![2, 10]);
        assert_eq!(child_bullet_lines(&file, Some(2)), vec![4, 6]);
        assert_eq!(child_bullet_lines(&file, Some(4)), Vec::<usize>::new());
    }

    #[test]
    fn a_path_walks_down_and_reads_back_up() {
        let file = lines(FILE);
        assert_eq!(walk_path(&file, None, &[0, 0, 1]), Some(6));
        assert_eq!(walk_path(&file, Some(1), &[1]), Some(10));
        assert_eq!(walk_path(&file, None, &[]), None);
        assert_eq!(walk_path(&file, Some(1), &[]), Some(1));
        assert_eq!(walk_path(&file, None, &[0, 5]), None);

        assert_eq!(bullet_path(&file, 6), "0.0.1");
        assert_eq!(bullet_path(&file, 10), "0.1");
        assert_eq!(bullet_path(&file, 12), "2");
    }

    #[test]
    fn a_path_is_dotted_numbers_or_nothing() {
        assert_eq!(parse_path("3.1").unwrap(), vec![3, 1]);
        assert_eq!(parse_path("").unwrap(), Vec::<usize>::new());
        assert!(parse_path("a.b").is_err());
        assert!(parse_path("1..2").is_err());
    }
}
