//! The outline of one markdown file: which bullet each line hangs under, and
//! which lines each line's subtree covers. The one rule (C10) every reader of
//! structure asks — a task's parent, children and body, where a subtask is
//! inserted, a bullet's path, text and body, search's trails:
//!
//! - a bullet closes every open bullet at its indent or deeper;
//! - any other line — prose, a heading, code, a blank line, at any indent —
//!   closes nothing: it belongs to the nearest open bullet, as its text or its
//!   body.
//!
//! A line before the file's first bullet belongs to no bullet. A subtree ends
//! after its last line of content: blank lines after it belong to the file.
//! A file with an unbulleted line at column 0 after a bullet is no outline to
//! the clients (D122); core still reads it this way.

use crate::code_block::code_lines;
use crate::line;

pub(crate) struct Outline {
    code: Vec<bool>,
    bullet: Vec<bool>,
    parent: Vec<Option<usize>>,
    /// A bullet's index among its siblings — the file's top level counts as one
    /// set of siblings.
    position: Vec<usize>,
    /// Exclusive end of each line's subtree.
    end: Vec<usize>,
}

struct Open {
    line: usize,
    indent: usize,
}

impl Outline {
    pub(crate) fn of<S: AsRef<str>>(lines: &[S]) -> Outline {
        let count = lines.len();
        let mut outline = Outline {
            code: code_lines(lines),
            bullet: vec![false; count],
            parent: vec![None; count],
            position: vec![0; count],
            end: (1..=count).collect(),
        };
        let mut children_seen = vec![0; count];
        let mut roots_seen = 0;
        let mut open: Vec<Open> = Vec::new();
        let mut content_end = 0;

        for (i, text) in lines.iter().enumerate() {
            let text = text.as_ref();
            if outline.code[i] {
                content_end = i + 1;
                continue;
            }
            if text.trim().is_empty() {
                continue;
            }

            if !line::is_bullet(text) {
                outline.parent[i] = open.last().map(|each| each.line);
                content_end = i + 1;
                continue;
            }

            let indent = line::indent(text);
            while let Some(top) = open.last() {
                if top.indent < indent {
                    break;
                }
                outline.end[top.line] = content_end;
                open.pop();
            }

            let parent = open.last().map(|each| each.line);
            outline.parent[i] = parent;
            outline.bullet[i] = true;
            let siblings_before = match parent {
                Some(at) => &mut children_seen[at],
                None => &mut roots_seen,
            };
            outline.position[i] = *siblings_before;
            *siblings_before += 1;

            open.push(Open { line: i, indent });
            content_end = i + 1;
        }
        for each in open {
            outline.end[each.line] = content_end;
        }
        outline
    }

    /// For each line, whether it sits inside a fenced code block.
    pub(crate) fn code(&self) -> &[bool] {
        &self.code
    }

    /// Whether line `i` is a node of the outline: a bullet outside code.
    pub(crate) fn is_bullet(&self, i: usize) -> bool {
        self.bullet[i]
    }

    /// Exclusive end of the lines line `i`'s subtree covers: its own line, its
    /// text, its children and theirs, without the blank lines after the last.
    pub(crate) fn end(&self, i: usize) -> usize {
        self.end[i]
    }

    /// The bullets one level under `parent`, top to bottom; `None` is the
    /// file's top level.
    pub(crate) fn children(&self, parent: Option<usize>) -> Vec<usize> {
        let lines = match parent {
            Some(at) => at + 1..self.end[at],
            None => 0..self.bullet.len(),
        };
        lines
            .filter(|&i| self.bullet[i] && self.parent[i] == parent)
            .collect()
    }

    /// The bullets above line `i`, nearest first.
    pub(crate) fn ancestors(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.parent[i], |&at| self.parent[at])
    }

    /// The child-index path from the file's top level to the bullet at `i`,
    /// written `3.1`.
    pub(crate) fn path(&self, i: usize) -> String {
        let mut steps: Vec<String> = std::iter::once(i)
            .chain(self.ancestors(i))
            .map(|at| self.position[at].to_string())
            .collect();
        steps.reverse();
        steps.join(".")
    }

    /// The bullet reached by following `path` (child indexes) down from
    /// `start` — a bullet, or `None` for the top level.
    pub(crate) fn walk(&self, start: Option<usize>, path: &[usize]) -> Option<usize> {
        let mut at = start;
        for step in path {
            at = Some(*self.children(at).get(*step)?);
        }
        at
    }

    /// Exclusive end of the bullet's own text: its continuation lines run up to
    /// its first child, or to the end of its subtree.
    pub(crate) fn text_end(&self, i: usize) -> usize {
        (i + 1..self.end[i])
            .find(|&at| self.bullet[at])
            .unwrap_or(self.end[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outline(text: &str) -> Outline {
        let lines: Vec<&str> = text.split('\n').collect();
        Outline::of(&lines)
    }

    impl Outline {
        fn parent(&self, i: usize) -> Option<usize> {
            self.ancestors(i).next()
        }
    }

    #[test]
    fn a_bullet_hangs_under_the_nearest_shallower_bullet() {
        let tree = outline("- a\n  - b\n    - c\n  - d\n- e");
        assert_eq!(
            (0..5).map(|i| tree.parent(i)).collect::<Vec<_>>(),
            vec![None, Some(0), Some(1), Some(0), None]
        );
        assert_eq!(tree.children(None), vec![0, 4]);
        assert_eq!(tree.children(Some(0)), vec![1, 3]);
        assert_eq!(tree.path(2), "0.0.0");
        assert_eq!(tree.path(3), "0.1");
        assert_eq!(tree.walk(None, &[0, 1]), Some(3));
    }

    #[test]
    fn prose_at_any_indent_closes_nothing() {
        let tree = outline("- a\n  - b\n  prose\n    - c\nflush\n  - d");
        assert_eq!(tree.parent(2), Some(1));
        assert_eq!(tree.parent(3), Some(1));
        assert_eq!(tree.parent(4), Some(3));
        assert_eq!(tree.parent(5), Some(0));
        assert_eq!(tree.end(1), 5);
        assert_eq!(tree.end(0), 6);
    }

    #[test]
    fn a_heading_at_any_level_is_the_bullets_text() {
        let tree = outline("- a\n  #later\n  - b\n## h\n    - c\n- d");
        assert_eq!(tree.parent(2), Some(0));
        assert_eq!(tree.parent(3), Some(2));
        assert_eq!(tree.parent(4), Some(2));
        assert_eq!(tree.path(4), "0.0.0");
        assert_eq!(tree.end(0), 5);
        assert_eq!(tree.path(5), "1");
    }

    #[test]
    fn text_before_the_first_bullet_is_nobodys() {
        let tree = outline("# Title\nintro\n- a\n  - b");
        assert_eq!(tree.parent(1), None);
        assert_eq!(tree.path(2), "0");
        assert_eq!(tree.children(None), vec![2]);
    }

    #[test]
    fn blank_lines_and_code_close_nothing() {
        let tree = outline("- a\n  ```\n# not a heading\n  ```\n\n  - b\n\n- c");
        assert_eq!(tree.parent(5), Some(0));
        assert_eq!(tree.end(0), 6);
        assert!(tree.code()[2]);
    }

    #[test]
    fn a_bullets_text_runs_to_its_first_child() {
        let tree = outline("- a\n  one\n\n  two\n  - b\n  after\n- c");
        assert_eq!(tree.text_end(0), 4);
        assert_eq!(tree.text_end(4), 6);
        assert_eq!(tree.end(4), 6);
        assert_eq!(tree.end(0), 6);
    }
}
