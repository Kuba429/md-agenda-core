use once_cell::sync::Lazy;
use regex::Regex;

static INLINE_CODE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"`[^`]*`").unwrap());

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
