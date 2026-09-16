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

use crate::code_block::code_lines;
use crate::config::AgendaConfig;
use crate::task::{Task, compute_line_indent, is_line_bullet};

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
fn is_node(lines: &[String], code: &[bool], i: usize) -> bool {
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
fn parent_bullet_line(lines: &[String], code: &[bool], index: usize) -> Option<usize> {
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
