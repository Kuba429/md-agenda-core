use once_cell::sync::Lazy;
use regex::Regex;

static INLINE_CODE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"`[^`]*`").unwrap());

/// How many columns a tab counts as when indentation is measured. `AgendaConfig::tab_width`
/// is a different thing: how far a body indents when one is written.
const TAB_WIDTH: usize = 2;

/// The line's leading whitespace in columns: a space is one, a tab is `TAB_WIDTH`.
pub(crate) fn indent(line: &str) -> usize {
    let mut columns = 0;
    for c in line.chars() {
        match c {
            ' ' => columns += 1,
            '\t' => columns += TAB_WIDTH,
            _ => break,
        }
    }
    columns
}

/// The line split into its leading whitespace and the rest, at a byte boundary.
pub(crate) fn split_indent(line: &str) -> (&str, &str) {
    line.split_at(line.len() - line.trim_start().len())
}

/// The line with its inline code blanked byte for byte: what an annotation or a
/// link is read from, so `` `#x` `` and `` `@k(v)` `` stay text and every range
/// found still indexes the line as written.
pub(crate) fn prose(line: &str) -> String {
    let mut prose = line.to_string();
    for code in INLINE_CODE_RE.find_iter(line) {
        prose.replace_range(code.range(), &" ".repeat(code.len()));
    }
    prose
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spaces_count_one_column_each() {
        assert_eq!(indent("  hello"), 2);
        assert_eq!(indent("    hello"), 4);
        assert_eq!(indent("hello"), 0);
    }

    #[test]
    fn a_tab_counts_two_columns() {
        assert_eq!(indent("\thello"), 2);
        assert_eq!(indent("\t\thello"), 4);
    }

    #[test]
    fn spaces_and_tabs_mix() {
        assert_eq!(indent(" \thello"), 3);
    }

    #[test]
    fn split_indent_cuts_at_the_first_non_whitespace() {
        assert_eq!(split_indent("\t  - a"), ("\t  ", "- a"));
        assert_eq!(split_indent("- a"), ("", "- a"));
        assert_eq!(split_indent("   "), ("   ", ""));
        assert_eq!(split_indent("ż"), ("", "ż"));
        assert_eq!(split_indent("\u{a0}- a"), ("\u{a0}", "- a"));
    }

    #[test]
    fn code_is_blanked_byte_for_byte() {
        let line = "- a `#x` b `@k(v)` c";
        let blanked = prose(line);
        assert_eq!(blanked.len(), line.len());
        assert_eq!(blanked, "- a      b         c");
    }

    #[test]
    fn multibyte_text_around_code_keeps_its_ranges() {
        let line = "żółć `ą` ę";
        let blanked = prose(line);
        assert_eq!(blanked.len(), line.len());
        assert!(blanked.starts_with("żółć "));
        assert!(blanked.ends_with(" ę"));
        assert!(!blanked.contains('ą'));
    }

    #[test]
    fn an_unmatched_backtick_is_text() {
        assert_eq!(prose("- a `b"), "- a `b");
    }

    #[test]
    fn adjacent_spans_are_each_blanked() {
        assert_eq!(prose("`a``b`"), "      ");
    }

    #[test]
    fn a_line_without_code_is_unchanged() {
        assert_eq!(prose("- plain #tag"), "- plain #tag");
    }
}
