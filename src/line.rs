use once_cell::sync::Lazy;
use regex::Regex;
use std::ops::Range;

/// The property whose value is a task's durable identity.
pub(crate) const ID_PROPERTY: &str = "id";

static TAG_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"#(\w|-)+").unwrap());
static PROP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"@(\w+)\(([^)]*)\)").unwrap());
static MARKDOWN_LINK_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"!?\[([^\]]*)\]\(\s*(<[^>]*>|[^)\s]+)(?:\s+"[^"]*")?\s*\)"#).unwrap()
});
static WIKILINK_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"!?\[\[([^\]]*)\]\]").unwrap());
static HEADING_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[ \t]*#{1,6}[ \t]").unwrap());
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

#[derive(Clone, Copy)]
pub(crate) enum Target<'a> {
    Markdown(&'a str),
    Wiki(&'a str),
}

/// One link as written on a line. `name` is the part naming the file — a
/// wikilink's name before any `|alias` or `#heading`, a markdown link's
/// destination — and `whole` the link itself, both byte ranges into the line.
pub(crate) struct WrittenLink<'a> {
    pub(crate) whole: Range<usize>,
    pub(crate) name: Range<usize>,
    pub(crate) target: Target<'a>,
}

/// Every link on a line of prose, with where it sits. Inline code is not
/// prose: it is blanked out before reading, byte for byte, so the ranges still
/// index the line as written.
pub(crate) fn links(line: &str) -> Vec<WrittenLink<'_>> {
    let prose = prose(line);

    let mut found: Vec<WrittenLink> = Vec::new();
    for captures in WIKILINK_RE.captures_iter(&prose) {
        let (Some(whole), Some(inner)) = (captures.get(0), captures.get(1)) else {
            continue;
        };
        let written = &line[inner.range()];
        let before_suffix = written.split(['|', '#']).next().unwrap_or("");
        let leading = before_suffix.len() - before_suffix.trim_start().len();
        let start = inner.start() + leading;
        found.push(WrittenLink {
            whole: whole.range(),
            name: start..start + before_suffix.trim().len(),
            target: Target::Wiki(written),
        });
    }
    for captures in MARKDOWN_LINK_RE.captures_iter(&prose) {
        let (Some(whole), Some(destination)) = (captures.get(0), captures.get(2)) else {
            continue;
        };
        let overlaps_a_wikilink = found
            .iter()
            .any(|wiki| wiki.whole.start < whole.end() && whole.start() < wiki.whole.end);
        if overlaps_a_wikilink {
            continue;
        }
        found.push(WrittenLink {
            whole: whole.range(),
            name: destination.range(),
            target: Target::Markdown(&line[destination.range()]),
        });
    }
    found.sort_by_key(|link| link.whole.start);
    found
}

/// The targets of the links on a line of prose, in the order they are written.
pub(crate) fn targets(line: &str) -> Vec<Target<'_>> {
    links(line).into_iter().map(|link| link.target).collect()
}

/// Where each link sits in the prose, label and target alike: a tag is never read inside one
/// (D125), so `[see #x](u)`, `[[note #x]]` and a `#heading` anchor are text.
fn link_ranges(prose: &str) -> Vec<Range<usize>> {
    WIKILINK_RE
        .find_iter(prose)
        .chain(MARKDOWN_LINK_RE.find_iter(prose))
        .map(|link| link.range())
        .collect()
}

/// The word written right after a bullet's marker and its one space: where a task's state
/// sits, `* TODO title`. Whatever it says — it is a state only when the vocabulary knows it.
pub(crate) struct LeadWord<'a> {
    pub(crate) range: Range<usize>,
    pub(crate) name: &'a str,
}

pub(crate) fn lead_word(line: &str) -> Option<LeadWord<'_>> {
    let start = state_slot(line)?;
    let rest = &line[start..];
    let length = rest.find(char::is_whitespace).unwrap_or(rest.len());
    (length > 0).then(|| LeadWord {
        range: start..start + length,
        name: &rest[..length],
    })
}

/// Where a bullet's state is written: just past its marker and the space after it.
pub(crate) fn state_slot(line: &str) -> Option<usize> {
    let marker = bullet_marker(line)?;
    Some(line.len() - line.trim_start().len() + marker.len() + 1)
}

/// A heading of any level, `#` to `######` and a space; it ends the outline above it.
/// A line opening with a tag (`#later`) is not one.
pub(crate) fn is_heading(line: &str) -> bool {
    HEADING_RE.is_match(line)
}

/// The durable `@id(...)` a line carries, outside inline code; the last one when it carries
/// several, which is the one `properties` reads.
pub(crate) fn uid(line: &str) -> Option<&str> {
    properties(line)
        .into_iter()
        .rfind(|property| property.key == ID_PROPERTY)
        .map(|property| property.value)
}

/// The line stamped with `@id(uid)`: the one `uid` reads replaced where it stands, else the
/// stamp appended after the line's trailing space is trimmed. A text edit, not a re-render:
/// re-rendering would reformat every task an index pass touches.
pub(crate) fn with_uid(line: &str, uid: &str) -> String {
    let stamp = format!("@{}({})", ID_PROPERTY, uid);
    let read = properties(line)
        .into_iter()
        .rfind(|property| property.key == ID_PROPERTY);
    match read {
        Some(found) => format!(
            "{}{}{}",
            &line[..found.range.start],
            stamp,
            &line[found.range.end..]
        ),
        None => format!("{} {}", line.trim_end(), stamp),
    }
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
/// `` `#x` `` is text, nor inside a link. Both are blanked byte for byte, so the
/// ranges still index the line as written.
pub(crate) fn tags(line: &str) -> Vec<WrittenTag<'_>> {
    let prose = prose(line);
    let links = link_ranges(&prose);
    tag_ranges(&prose)
        .into_iter()
        .filter(|tag| !links.iter().any(|link| link.contains(&tag.start)))
        .map(|range| WrittenTag {
            name: &line[range.start + 1..range.end],
            range,
        })
        .collect()
}

/// The line without these tokens, each with one space: the one before it, or
/// the one after it when it opens the line or follows other whitespace. A
/// token glued to a word goes alone, or the word would be glued to what
/// follows. Every other space stays.
fn without_tokens(line: &str, tokens: impl Iterator<Item = std::ops::Range<usize>>) -> String {
    let mut kept = String::new();
    let mut from = 0;
    for found in tokens {
        let before = &line[from..found.start];
        let (start, end) = if before.ends_with(' ') {
            (found.start - 1, found.end)
        } else if opens_a_word(&kept, before) && line[found.end..].starts_with(' ') {
            (found.start, found.end + 1)
        } else {
            (found.start, found.end)
        };
        kept.push_str(&line[from..start]);
        from = end;
    }
    kept.push_str(&line[from..]);
    kept
}

/// Whether what is kept so far, followed by `before`, ends where a word may
/// start: nothing yet, or whitespace.
fn opens_a_word(kept: &str, before: &str) -> bool {
    let preceding = if before.is_empty() { kept } else { before };
    preceding.is_empty() || preceding.ends_with(char::is_whitespace)
}

pub(crate) fn carries_tag(line: &str, tag: &str) -> bool {
    tags(line).iter().any(|written| written.name == tag)
}

pub(crate) fn with_tag(line: &str, tag: &str) -> String {
    if carries_tag(line, tag) {
        return line.to_string();
    }
    if line.ends_with(' ') {
        return format!("{}#{}", line, tag);
    }
    format!("{} #{}", line, tag)
}

/// Every `#tag` written as this tag, whole — `#work` is not in `#work-life` —
/// with one space beside it.
pub(crate) fn without_tag(line: &str, tag: &str) -> String {
    let named = tags(line)
        .into_iter()
        .filter(|written| written.name == tag)
        .map(|written| written.range);
    without_tokens(line, named)
}

/// The line with `@key(value)` set: every `@key(...)` it carries rewritten in place, or the
/// property appended when it has none. The indent is not part of what is edited.
pub(crate) fn with_property(line: &str, key: &str, value: &str) -> String {
    let (indent, content) = split_indent(line);
    let written = format!("@{}({})", key, value);
    let carried = property_ranges(content, key);
    if carried.is_empty() {
        let separator = if content.ends_with(' ') { "" } else { " " };
        return format!("{indent}{content}{separator}{written}");
    }
    let mut edited = String::new();
    let mut from = 0;
    for range in &carried {
        edited.push_str(&content[from..range.start]);
        edited.push_str(&written);
        from = range.end;
    }
    edited.push_str(&content[from..]);
    format!("{indent}{edited}")
}

/// The line without every `@key(...)` it carries, each with one space beside it.
pub(crate) fn without_property(line: &str, key: &str) -> String {
    let (indent, content) = split_indent(line);
    let carried = property_ranges(content, key);
    format!("{indent}{}", without_tokens(content, carried.into_iter()))
}

fn property_ranges(content: &str, key: &str) -> Vec<Range<usize>> {
    properties(content)
        .into_iter()
        .filter(|written| written.key == key)
        .map(|written| written.range)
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
    fn the_lead_word_is_the_one_right_after_the_marker() {
        let lead = |line| lead_word(line).map(|word| (word.name, word.range));
        assert_eq!(lead("* TODO title"), Some(("TODO", 2..6)));
        assert_eq!(lead("\t- DONE"), Some(("DONE", 3..7)));
        assert_eq!(lead("  + NEXT\tthen"), Some(("NEXT", 4..8)));
        assert_eq!(lead("* `TODO` code"), Some(("`TODO`", 2..8)));
        assert_eq!(lead("*  TODO two spaces"), None);
        assert_eq!(lead("TODO not a bullet"), None);
        assert_eq!(lead("* "), None);
    }

    #[test]
    fn bullet_text_drops_indent_marker_and_trailing_space() {
        assert_eq!(bullet_text("\t- TODO a @id(1)  "), "TODO a @id(1)");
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
    fn a_tag_glued_to_a_link_is_text_and_one_after_a_space_is_a_tag() {
        let names = |line: &str| {
            tags(line)
                .into_iter()
                .map(|t| t.name.to_string())
                .collect::<Vec<_>>()
        };
        for glued in [
            "a [[b]]#x",
            "a #x[[b]]",
            "#x[y](u)",
            "[y](u)#x",
            "[see #x here](u)",
            "[[note #x]]",
        ] {
            assert_eq!(names(glued), Vec::<String>::new(), "{glued}");
        }
        assert_eq!(names("[y](u) #x"), vec!["x"]);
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
    fn inline_code_hides_a_link_but_keeps_the_offsets_of_the_rest() {
        let line = "`[[a]]` then [[b|x]] and [c](c.md#h)";
        let spans: Vec<&str> = links(line)
            .iter()
            .map(|link| &line[link.name.clone()])
            .collect();
        assert_eq!(spans, vec!["b", "c.md#h"]);
    }

    #[test]
    fn targets_are_the_links_in_written_order() {
        let found: Vec<String> = targets("[c](c.md) then [[b|x]]")
            .into_iter()
            .map(|target| match target {
                Target::Markdown(raw) => format!("md:{raw}"),
                Target::Wiki(raw) => format!("wiki:{raw}"),
            })
            .collect();
        assert_eq!(found, ["md:c.md", "wiki:b|x"]);
    }

    #[test]
    fn a_markdown_destination_holding_a_wikilink_is_one_link() {
        assert_eq!(targets("[x](<[[a]]>)").len(), 1);
    }

    #[test]
    fn a_heading_is_one_to_six_hashes_and_a_space() {
        assert!(is_heading("# a"));
        assert!(is_heading("  # a"));
        assert!(is_heading("## a"));
        assert!(is_heading("###### a"));
        assert!(!is_heading("####### a"));
        assert!(!is_heading("#a"));
        assert!(!is_heading("  #later follow up"));
    }

    #[test]
    fn a_uid_is_the_last_id_outside_code() {
        assert_eq!(uid("- TODO a @id(7)"), Some("7"));
        assert_eq!(uid("- a @id(5) b @id(1)"), Some("1"));
        assert_eq!(uid("- a `@id(x)`"), None);
        assert_eq!(uid("- a `@id(x)` @id(2)"), Some("2"));
        assert_eq!(uid("- a @identity(x)"), None);
    }

    #[test]
    fn a_removed_tag_takes_exactly_one_space_wherever_it_sits() {
        assert_eq!(without_tag("- TODO a #x b", "x"), "- TODO a b");
        assert_eq!(without_tag("- TODO a #x", "x"), "- TODO a");
        assert_eq!(without_tag("#x #x #TODO a", "x"), "#TODO a");
        assert_eq!(without_tag("- TODO a #x #x", "x"), "- TODO a");
        assert_eq!(without_tag("- TODO a#x", "x"), "- TODO a#x");
        assert_eq!(without_tag("- TODO a #xy", "x"), "- TODO a #xy");
    }

    #[test]
    fn an_added_tag_keeps_the_line_as_it_ends() {
        assert_eq!(with_tag("- TODO a", "x"), "- TODO a #x");
        assert_eq!(with_tag("- TODO a ", "x"), "- TODO a #x");
        assert_eq!(with_tag("- TODO a #xy", "x"), "- TODO a #xy #x");
        assert_eq!(with_tag("- TODO a #x", "x"), "- TODO a #x");
    }

    #[test]
    fn a_property_is_set_in_place_or_appended() {
        assert_eq!(with_property("- a @k(1) b", "k", "2"), "- a @k(2) b");
        assert_eq!(
            with_property("- a @k(1) @k(3)", "k", "2"),
            "- a @k(2) @k(2)"
        );
        assert_eq!(with_property("- a", "k", "2"), "- a @k(2)");
        assert_eq!(with_property("- a ", "k", "2"), "- a @k(2)");
        assert_eq!(
            with_property("\t- a `@k(1)`", "k", "2"),
            "\t- a `@k(1)` @k(2)"
        );
    }

    #[test]
    fn a_property_is_removed_with_one_space() {
        assert_eq!(without_property("\t- a @k(1) b", "k"), "\t- a b");
        assert_eq!(without_property("- a @k(1)", "k"), "- a");
        assert_eq!(without_property("  @k(1) b", "k"), "  b");
        assert_eq!(without_property("- a @other(1)", "k"), "- a @other(1)");
    }

    #[test]
    fn a_uid_is_appended_when_the_line_has_none() {
        assert_eq!(
            with_uid("- TODO Buy milk @priority(A)  ", "abc"),
            "- TODO Buy milk @priority(A) @id(abc)"
        );
    }

    #[test]
    fn a_uid_replaces_the_one_the_reader_sees() {
        assert_eq!(
            with_uid("- a @id(old) @priority(A)", "new"),
            "- a @id(new) @priority(A)"
        );
        assert_eq!(with_uid("- a @id(5) x @id(1)", "2"), "- a @id(5) x @id(2)");
    }

    #[test]
    fn a_uid_in_inline_code_is_not_replaced() {
        assert_eq!(
            with_uid("- TODO Run `@id(x)`", "1"),
            "- TODO Run `@id(x)` @id(1)"
        );
        assert_eq!(
            with_uid("- TODO `@id(x)` @id(7)", "1"),
            "- TODO `@id(x)` @id(1)"
        );
    }

    #[test]
    fn nothing_else_on_the_line_is_touched() {
        assert_eq!(
            with_uid("    + TODO Odd   spacing @z(1) @a(2) #tag", "x"),
            "    + TODO Odd   spacing @z(1) @a(2) #tag @id(x)"
        );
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
