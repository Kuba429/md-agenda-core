use crate::fs_utils::{BOM, lines_content, split_lines_lossy};
use crate::line;
use crate::outline::Outline;
use crate::source::VaultSource;

/// Where among a bullet's children a new one goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChildPosition {
    First,
    Last,
}

/// One file's lines with their outline, for the length of one command: read once, asked
/// many times, edited by verbs that keep the outline valid, written once by `commit`.
pub(crate) struct OutlinedFile {
    filename: String,
    lines: Vec<String>,
    outline: Outline,
    /// The file opened with a byte-order mark, which `lines` leave out.
    bom: bool,
}

impl OutlinedFile {
    pub(crate) fn from_lines(filename: &str, lines: Vec<String>) -> OutlinedFile {
        OutlinedFile {
            filename: filename.to_string(),
            outline: Outline::of(&lines),
            lines,
            bom: false,
        }
    }

    /// `None` when the source has no such file.
    pub(crate) fn read(source: &VaultSource, filename: &str) -> Option<OutlinedFile> {
        OutlinedFile::read_content(source, filename).map(|(file, _)| file)
    }

    /// `read`, and the content it was read from: what a write is compared against.
    pub(crate) fn read_content(
        source: &VaultSource,
        filename: &str,
    ) -> Option<(OutlinedFile, String)> {
        let content = source.read_string(filename)?;
        let mut file = OutlinedFile::from_lines(filename, split_lines_lossy(content.as_bytes()));
        file.bom = content.starts_with(BOM);
        Some((file, content))
    }

    /// A file that does not exist yet loads as an empty one: a write creates it.
    pub(crate) fn load(source: &VaultSource, filename: &str) -> OutlinedFile {
        OutlinedFile::read(source, filename)
            .unwrap_or_else(|| OutlinedFile::from_lines(filename, vec![]))
    }

    pub(crate) fn filename(&self) -> &str {
        &self.filename
    }

    pub(crate) fn lines(&self) -> &[String] {
        &self.lines
    }

    pub(crate) fn line(&self, index: usize) -> &str {
        &self.lines[index]
    }

    pub(crate) fn outline(&self) -> &Outline {
        &self.outline
    }

    /// The indent of the first child; `parent indent + subtask_indent` when there is none.
    pub(crate) fn child_indent(&self, index: usize, subtask_indent: usize) -> usize {
        match self.outline.children(Some(index)).first() {
            Some(&child) => line::indent(&self.lines[child]),
            None => line::indent(&self.lines[index]) + subtask_indent,
        }
    }

    pub(crate) fn replace_line(&mut self, index: usize, text: String) {
        self.lines[index] = text;
        self.rebuild();
    }

    /// The lines under `index` become `body` (split on `\n`), every non-blank one at
    /// `task indent + tab_width`. An empty body leaves none.
    pub(crate) fn set_body_at_tab_width(&mut self, index: usize, body: &str, tab_width: usize) {
        let indent = " ".repeat(line::indent(&self.lines[index]) + tab_width);
        let new_lines: Vec<String> = if body.is_empty() {
            vec![]
        } else {
            body.split('\n')
                .map(|text| {
                    if text.is_empty() {
                        String::new()
                    } else {
                        format!("{}{}", indent, text)
                    }
                })
                .collect()
        };
        let end = self.outline.end(index);
        self.lines.splice(index + 1..end, new_lines);
        self.rebuild();
    }

    /// Rewrites what hangs under `index`: the continuation lines (before the first child
    /// bullet) and the body (from it on) each become the given lines, or stay when `None`.
    /// New lines are written at the first child's indent, `parent indent + subtask_indent`
    /// when there is none; a blank one stays blank, and a body keeps its own nesting.
    pub(crate) fn set_body_like_children(
        &mut self,
        index: usize,
        continuation: Option<&[&str]>,
        body: Option<&str>,
        subtask_indent: usize,
    ) {
        let base = " ".repeat(self.child_indent(index, subtask_indent));
        let end = self.outline.end(index);
        let first_child = self.outline.text_end(index);
        let indented = |text: &str| {
            if text.trim().is_empty() {
                String::new()
            } else {
                format!("{}{}", base, text)
            }
        };
        let new_body: Option<Vec<String>> = body.map(|body| {
            if body.trim().is_empty() {
                vec![]
            } else {
                body.split('\n').map(indented).collect()
            }
        });
        if let Some(new_body) = new_body {
            self.lines.splice(first_child..end, new_body);
        }
        if let Some(continuation) = continuation {
            let new_continuation: Vec<String> = continuation.iter().map(|t| indented(t)).collect();
            self.lines.splice(index + 1..first_child, new_continuation);
        }
        self.rebuild();
    }

    /// Puts a bullet line, with the parent's marker (`-` when it has none), under `index`
    /// as its first or last child at the children's indent; returns its 0-based line.
    pub(crate) fn insert_child(
        &mut self,
        index: usize,
        position: ChildPosition,
        text: &str,
        subtask_indent: usize,
    ) -> usize {
        let base = " ".repeat(self.child_indent(index, subtask_indent));
        let marker = line::bullet_marker(&self.lines[index]).unwrap_or("-");
        let new_line = format!("{}{} {}", base, marker, text);
        let at = match position {
            ChildPosition::Last => self.outline.end(index),
            ChildPosition::First => self.outline.text_end(index),
        };
        self.lines.insert(at, new_line);
        self.rebuild();
        at
    }

    /// A top-level `- text` bullet right after the last non-blank line; returns its line.
    pub(crate) fn append_bullet_after_content(&mut self, text: &str) -> usize {
        let at = self
            .lines
            .iter()
            .rposition(|line| !line.trim().is_empty())
            .map_or(0, |last| last + 1);
        self.lines.insert(at, format!("- {}", text));
        self.rebuild();
        at
    }

    /// Inserts right after the last line of the subtree at `index`; returns its 0-based line.
    pub(crate) fn insert_after_subtree(&mut self, index: usize, text: String) -> usize {
        let at = self.outline.end(index);
        self.lines.insert(at, text);
        self.rebuild();
        at
    }

    /// Returns the 0-based line it lands on.
    pub(crate) fn append_line(&mut self, text: String) -> usize {
        self.lines.push(text);
        self.rebuild();
        self.lines.len() - 1
    }

    pub(crate) fn commit(self, source: &VaultSource) -> Result<(), String> {
        let content = lines_content(&self.lines);
        match self.bom {
            true => source.write_file(&self.filename, &format!("{BOM}{content}")),
            false => source.write_file(&self.filename, &content),
        }
    }

    fn rebuild(&mut self) {
        self.outline = Outline::of(&self.lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(text: &[&str]) -> OutlinedFile {
        OutlinedFile::from_lines("f.md", text.iter().map(|l| l.to_string()).collect())
    }

    fn lines_of(file: &OutlinedFile) -> Vec<&str> {
        file.lines().iter().map(String::as_str).collect()
    }

    #[test]
    fn replace_line_with_a_fence_opener_keeps_the_outline_true() {
        let mut f = file(&["- a", "- b", "- c"]);
        f.replace_line(0, "- ```".to_string());
        f.replace_line(2, "  ```".to_string());
        assert_eq!(f.outline().end(0), 3);
    }

    #[test]
    fn replace_line_changes_only_that_line() {
        let mut f = file(&["* TODO a", "  body", "* TODO b"]);
        f.replace_line(0, "* DONE a".to_string());
        assert_eq!(lines_of(&f), ["* DONE a", "  body", "* TODO b"]);
    }

    #[test]
    fn body_replaces_the_whole_subtree_at_tab_width() {
        let mut f = file(&["* TODO a", "  old", "  * TODO child", "* TODO b"]);
        f.set_body_at_tab_width(0, "new\n\nmore", 4);
        assert_eq!(
            lines_of(&f),
            ["* TODO a", "    new", "", "    more", "* TODO b"]
        );
        assert_eq!(f.outline().end(0), 4);
    }

    #[test]
    fn empty_body_removes_the_subtree() {
        let mut f = file(&["* TODO a", "  old", "* TODO b"]);
        f.set_body_at_tab_width(0, "", 4);
        assert_eq!(lines_of(&f), ["* TODO a", "* TODO b"]);
    }

    #[test]
    fn body_indent_follows_the_task_indent() {
        let mut f = file(&["* TODO a", "  * TODO b"]);
        f.set_body_at_tab_width(1, "x", 4);
        assert_eq!(lines_of(&f), ["* TODO a", "  * TODO b", "      x"]);
    }

    #[test]
    fn insert_after_subtree_lands_past_the_last_descendant() {
        let mut f = file(&["* a", "  * b", "    text", "* c"]);
        assert_eq!(f.insert_after_subtree(0, "  * new".to_string()), 3);
        assert_eq!(lines_of(&f), ["* a", "  * b", "    text", "  * new", "* c"]);
    }

    #[test]
    fn the_outline_is_valid_after_an_edit() {
        let mut f = file(&["* a", "* b"]);
        f.insert_after_subtree(0, "  * x".to_string());
        assert_eq!(f.outline().end(0), 2);
        assert_eq!(f.outline().end(2), 3);
    }

    #[test]
    fn child_indent_copies_a_child_or_falls_back() {
        let f = file(&["* a", "    * b", "* c"]);
        assert_eq!(f.child_indent(0, 2), 4);
        assert_eq!(f.child_indent(2, 2), 2);
    }

    #[test]
    fn body_like_children_copies_the_child_indent_and_keeps_nesting() {
        let mut f = file(&["- a", "    - old", "- b"]);
        f.set_body_like_children(0, None, Some("x\n  y\n\nz"), 2);
        assert_eq!(
            lines_of(&f),
            ["- a", "    x", "      y", "", "    z", "- b"]
        );
    }

    #[test]
    fn body_like_children_falls_back_and_keeps_what_is_not_given() {
        let mut f = file(&["- a", "  note", "  - kid", "- b"]);
        f.set_body_like_children(0, Some(&["one", "two"]), None, 2);
        assert_eq!(lines_of(&f), ["- a", "  one", "  two", "  - kid", "- b"]);
        f.set_body_like_children(0, None, Some(" "), 2);
        assert_eq!(lines_of(&f), ["- a", "  one", "  two", "- b"]);
    }

    #[test]
    fn insert_child_first_and_last_with_the_parent_marker() {
        let mut f = file(&["* a", "  * k1", "    note", "  * k2", "* b"]);
        assert_eq!(f.insert_child(0, ChildPosition::First, "n", 2), 1);
        assert_eq!(f.insert_child(0, ChildPosition::Last, "z", 2), 5);
        assert_eq!(
            lines_of(&f),
            [
                "* a", "  * n", "  * k1", "    note", "  * k2", "  * z", "* b"
            ]
        );
    }

    #[test]
    fn append_bullet_goes_after_the_last_non_blank_line() {
        let mut f = file(&["- a", "", ""]);
        assert_eq!(f.append_bullet_after_content("b"), 1);
        assert_eq!(lines_of(&f), ["- a", "- b", "", ""]);
    }

    #[test]
    fn child_indent_ignores_prose_siblings_grandchildren_and_code() {
        let f = file(&["* TODO p", "    prose", "* TODO s"]);
        assert_eq!(f.child_indent(0, 2), 2);
        let f = file(&["  * p", "    * c", "      * g"]);
        assert_eq!(f.child_indent(0, 2), 4);
        let f = file(&["- p", "    ```", "        - fake", "    ```", "    - real"]);
        assert_eq!(f.child_indent(0, 2), 4);
        let f = file(&["* TODO parent", "   * TODO existing"]);
        assert_eq!(f.child_indent(0, 2), 3);
    }

    #[test]
    fn append_returns_the_new_line() {
        let mut f = file(&["* a"]);
        assert_eq!(f.append_line("* b".to_string()), 1);
        assert_eq!(lines_of(&f), ["* a", "* b"]);
    }
}
