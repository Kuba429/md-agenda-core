use once_cell::sync::Lazy;
use regex::Regex;

static TAG_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"#(\w|-)+").unwrap());
static PROP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"@(\w+)\(([^)]*)\)").unwrap());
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

/// The line without `columns` of its leading whitespace. A tab that would carry past
/// `columns` stays, so a dedent never eats more indent than it was asked to.
pub(crate) fn strip_indent(line: &str, columns: usize) -> &str {
    let mut removed = 0;
    for (at, c) in line.char_indices() {
        let width = match c {
            ' ' => 1,
            '\t' => TAB_WIDTH,
            _ => return &line[at..],
        };
        if removed + width > columns {
            return &line[at..];
        }
        removed += width;
        if removed == columns {
            return &line[at + c.len_utf8()..];
        }
    }
    ""
}

/// Whether the line is a bullet: `-`, `*` or `+` and a space, after any indent.
pub(crate) fn is_bullet(line: &str) -> bool {
    bullet_marker(line).is_some()
}

/// The bullet marker a line was written with, so a rewrite keeps it.
pub(crate) fn bullet_marker(line: &str) -> Option<&'static str> {
    let trimmed = line.trim_start();
    ["-", "*", "+"].into_iter().find(|marker| {
        trimmed
            .strip_prefix(marker)
            .is_some_and(|rest| rest.starts_with(' '))
    })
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

/// An `@key(value)` written on a line, outside inline code.
pub(crate) struct WrittenProperty<'a> {
    pub(crate) range: std::ops::Range<usize>,
    pub(crate) key: &'a str,
    pub(crate) value: &'a str,
}

/// Every property on a line, in order — never one inside inline code.
pub(crate) fn properties(line: &str) -> Vec<WrittenProperty<'_>> {
    let prose = prose(line);
    PROP_RE
        .captures_iter(&prose)
        .map(|found| {
            let whole = found.get(0).unwrap();
            let key = found.get(1).unwrap();
            let value = found.get(2).unwrap();
            WrittenProperty {
                range: whole.range(),
                key: &line[key.range()],
                value: &line[value.range()],
            }
        })
        .collect()
}

/// Where each `#tag` sits in `text`. A tag starts the line or follows whitespace, and ends
/// the line or meets whitespace or closing punctuation, so `x.org/#a` and `a#b` are text.
pub(crate) fn tag_ranges(text: &str) -> Vec<std::ops::Range<usize>> {
    TAG_RE
        .find_iter(text)
        .filter(|found| {
            let opens = text[..found.start()]
                .chars()
                .next_back()
                .is_none_or(char::is_whitespace);
            let closes = text[found.end()..]
                .chars()
                .next()
                .is_none_or(|c| c.is_whitespace() || ".,;:!?)]".contains(c));
            opens && closes
        })
        .map(|found| found.range())
        .collect()
}

/// A `#tag` written on a line: where it sits, and its name without the `#`.
pub(crate) struct WrittenTag<'a> {
    pub(crate) range: std::ops::Range<usize>,
    pub(crate) name: &'a str,
}

/// Every tag on a line, in order — never one inside inline code, where
/// `` `#x` `` is text. The code is blanked byte for byte, so the ranges still
/// index the line as written.
pub(crate) fn tags(line: &str) -> Vec<WrittenTag<'_>> {
    let prose = prose(line);
    tag_ranges(&prose)
        .into_iter()
        .map(|range| WrittenTag {
            name: &line[range.start + 1..range.end],
            range,
        })
        .collect()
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
    fn strip_indent_removes_columns() {
        assert_eq!(strip_indent("    a", 2), "  a");
        assert_eq!(strip_indent("\t\tb", 2), "\tb");
        assert_eq!(strip_indent("\t a", 3), "a");
        assert_eq!(strip_indent("  a", 0), "  a");
    }

    #[test]
    fn strip_indent_keeps_a_tab_that_would_overshoot() {
        assert_eq!(strip_indent("\ta", 1), "\ta");
        assert_eq!(strip_indent(" \ta", 2), "\ta");
    }

    #[test]
    fn strip_indent_stops_at_the_text() {
        assert_eq!(strip_indent(" a", 4), "a");
        assert_eq!(strip_indent("  ", 4), "");
    }

    #[test]
    fn a_bullet_is_a_marker_and_a_space() {
        for line in ["- a", "* a", "+ a", "\t- a", "  * a"] {
            assert!(is_bullet(line), "{line}");
        }
        for line in ["-a", "a - b", "#TODO", "", "-", "1. a"] {
            assert!(!is_bullet(line), "{line}");
        }
    }

    #[test]
    fn the_marker_is_the_one_written() {
        assert_eq!(bullet_marker("  * a"), Some("*"));
        assert_eq!(bullet_marker("+ a"), Some("+"));
        assert_eq!(bullet_marker("\t- a"), Some("-"));
        assert_eq!(bullet_marker("a"), None);
    }

    #[test]
    fn bullet_text_drops_indent_marker_and_trailing_space() {
        assert_eq!(bullet_text("\t- a #TODO @id(1)  "), "a #TODO @id(1)");
        assert_eq!(bullet_text("* b"), "b");
        assert_eq!(bullet_text("plain"), "plain");
    }

    #[test]
    fn tags_are_read_from_prose_only() {
        let line = "- a #one `#two` b #three-x. x.org/#no a#no";
        let names: Vec<&str> = tags(line).iter().map(|tag| tag.name).collect();
        assert_eq!(names, ["one", "three-x"]);
    }

    #[test]
    fn tag_ranges_index_the_line_as_written() {
        let line = "żółć `#x` #tag";
        let found = tags(line);
        assert_eq!(&line[found[0].range.clone()], "#tag");
    }

    #[test]
    fn properties_are_read_from_prose_only() {
        let line = "- a @k(v) `@c(d)` @e(f g)";
        let pairs: Vec<(&str, &str)> = properties(line).iter().map(|p| (p.key, p.value)).collect();
        assert_eq!(pairs, [("k", "v"), ("e", "f g")]);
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
