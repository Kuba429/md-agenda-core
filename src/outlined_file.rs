use crate::fs_utils::lines_content;
use crate::line;
use crate::outline::Outline;
use crate::source::VaultSource;

/// One file's lines with their outline, for the length of one command: read once, asked
/// many times, edited by verbs that keep the outline valid, written once by `commit`.
pub(crate) struct OutlinedFile {
    filename: String,
    lines: Vec<String>,
    outline: Outline,
}

impl OutlinedFile {
    pub(crate) fn from_lines(filename: &str, lines: Vec<String>) -> OutlinedFile {
        OutlinedFile {
            filename: filename.to_string(),
            outline: Outline::of(&lines),
            lines,
        }
    }

    /// `None` when the source has no such file.
    pub(crate) fn read(source: &VaultSource, filename: &str) -> Option<OutlinedFile> {
        Some(OutlinedFile::from_lines(
            filename,
            source.read_lines(filename)?,
        ))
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

    /// Where the subtree under `index` stops, exclusive.
    pub(crate) fn subtree_end(&self, index: usize) -> usize {
        self.outline.end(index)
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
        source.write_file(&self.filename, &lines_content(&self.lines))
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
        assert_eq!(f.subtree_end(0), 4);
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
        assert_eq!(f.subtree_end(0), 2);
        assert_eq!(f.subtree_end(2), 3);
    }

    #[test]
    fn child_indent_copies_a_child_or_falls_back() {
        let f = file(&["* a", "    * b", "* c"]);
        assert_eq!(f.child_indent(0, 2), 4);
        assert_eq!(f.child_indent(2, 2), 2);
    }

    #[test]
    fn append_returns_the_new_line() {
        let mut f = file(&["* a"]);
        assert_eq!(f.append_line("* b".to_string()), 1);
        assert_eq!(lines_of(&f), ["* a", "* b"]);
    }
}
