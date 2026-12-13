//! Which lines of a markdown file sit inside a fenced code block.
//!
//! Code is not outline. A blank line in a snippet has no indentation, a pasted
//! snippet can sit flush left under a deeply nested bullet, and its text can
//! look like a heading (`# comment`) or a task (`- TODO example`). Every scan
//! that reads structure out of indentation has to step over these lines, or a
//! code block ends its task's subtree early and hides every subtask below it.

use crate::line;

/// For each line, whether it is inside a fenced code block — its content and
/// its closing fence.
///
/// The opening fence is not: it may be a bullet (`- ```ts`) and it sits in the
/// outline where it was written. A fence nobody closed is not a fence, so a
/// stray run of backticks hides nothing.
pub fn code_lines<S: AsRef<str>>(lines: &[S]) -> Vec<bool> {
    let mut inside = vec![false; lines.len()];
    // Per marker, the shortest fence a search found no closer for: nothing
    // later closes one as long or longer either, so it is not searched again,
    // which kept a file of unclosed fences from being read once per fence.
    let mut never_closed: Vec<(char, usize)> = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let Some(fence) = opening_fence(lines[i].as_ref()) else {
            i += 1;
            continue;
        };
        let known_unclosed = never_closed
            .iter()
            .any(|&(marker, length)| marker == fence.marker && fence.length >= length);
        let close = match known_unclosed {
            true => None,
            false => (i + 1..lines.len()).find(|&j| fence.is_closed_by(lines[j].as_ref())),
        };
        let Some(close) = close else {
            if !known_unclosed {
                never_closed.retain(|&(marker, _)| marker != fence.marker);
                never_closed.push((fence.marker, fence.length));
            }
            i += 1;
            continue;
        };

        for flag in &mut inside[i + 1..=close] {
            *flag = true;
        }
        i = close + 1;
    }

    inside
}

struct Fence {
    marker: char,
    length: usize,
}

impl Fence {
    /// A closing fence is the same marker, at least as long, and nothing else.
    fn is_closed_by(&self, line: &str) -> bool {
        let trimmed = line.trim();
        let length = trimmed.chars().take_while(|c| *c == self.marker).count();
        length >= self.length && length == trimmed.chars().count()
    }
}

/// The fence a line opens: three or more backticks or tildes, written on their
/// own or as the text of a list item.
fn opening_fence(line: &str) -> Option<Fence> {
    let mut rest = line.trim_start();
    while let Some(item_text) = strip_list_marker(rest) {
        rest = item_text.trim_start();
    }

    let marker = rest.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let length = rest.chars().take_while(|c| *c == marker).count();
    if length < 3 {
        return None;
    }

    // ```foo``` at the start of a line is inline code, not a fence.
    let info = &rest[length..];
    if marker == '`' && info.contains('`') {
        return None;
    }

    Some(Fence { marker, length })
}

fn strip_list_marker(line: &str) -> Option<&str> {
    if let Some(marker) = line::bullet_marker(line) {
        let rest = &line.trim_start()[marker.len()..];
        return Some(rest.strip_prefix(' ').unwrap_or(rest));
    }

    let digits = line.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    let after_digits = &line[digits..];
    after_digits
        .strip_prefix(". ")
        .or_else(|| after_digits.strip_prefix(") "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked(text: &str) -> Vec<bool> {
        let lines: Vec<&str> = text.split('\n').collect();
        code_lines(&lines)
    }

    #[test]
    fn a_file_without_fences_has_no_code() {
        assert_eq!(marked("- a\n  - b\n\n# heading"), vec![false; 4]);
    }

    #[test]
    fn content_and_closing_fence_are_code_but_the_opening_fence_is_not() {
        assert_eq!(
            marked("text\n```\ncode\n```\nafter"),
            vec![false, false, true, true, false]
        );
    }

    #[test]
    fn a_fence_can_open_as_the_text_of_a_bullet() {
        assert_eq!(
            marked("- ```ts\n  const a = 1;\n  ```\n- next"),
            vec![false, true, true, false]
        );
        assert_eq!(
            marked("    * ```\n      x\n      ```"),
            vec![false, true, true]
        );
        assert_eq!(marked("+ ~~~\nx\n~~~"), vec![false, true, true]);
    }

    #[test]
    fn a_fence_can_open_as_the_text_of_an_ordered_item() {
        assert_eq!(marked("1. ```\nx\n```"), vec![false, true, true]);
        assert_eq!(marked("12) ```\nx\n```"), vec![false, true, true]);
    }

    #[test]
    fn blank_and_whitespace_only_lines_inside_are_code() {
        assert_eq!(
            marked("```\n\n   \n\t\n```"),
            vec![false, true, true, true, true]
        );
    }

    #[test]
    fn indentation_does_not_decide_where_a_block_ends() {
        assert_eq!(
            marked(
                "        - ```\nflush left\n  - TODO looks like a task\n# looks like a heading\n```\n- after"
            ),
            vec![false, true, true, true, true, false]
        );
    }

    #[test]
    fn tildes_open_and_close_like_backticks() {
        assert_eq!(marked("~~~python\nx\n~~~"), vec![false, true, true]);
    }

    #[test]
    fn the_other_marker_does_not_close_a_block() {
        assert_eq!(
            marked("```\n~~~\nx\n```\nafter"),
            vec![false, true, true, true, false]
        );
        assert_eq!(
            marked("~~~\n```\nx\n~~~\nafter"),
            vec![false, true, true, true, false]
        );
    }

    #[test]
    fn a_shorter_fence_does_not_close_a_longer_one() {
        assert_eq!(
            marked("````md\n```\ninner\n```\n````\nafter"),
            vec![false, true, true, true, true, false]
        );
    }

    #[test]
    fn a_longer_fence_closes_a_shorter_one() {
        assert_eq!(
            marked("```\nx\n`````\nafter"),
            vec![false, true, true, false]
        );
    }

    #[test]
    fn a_fence_with_text_after_it_does_not_close() {
        assert_eq!(
            marked("```\n```ts\nx\n```\nafter"),
            vec![false, true, true, true, false]
        );
    }

    #[test]
    fn two_backticks_are_not_a_fence() {
        assert_eq!(marked("``\nx\n``"), vec![false, false, false]);
    }

    #[test]
    fn inline_code_at_the_start_of_a_line_is_not_a_fence() {
        assert_eq!(
            marked("```foo``` bar\nnot code\n```"),
            vec![false, false, false]
        );
    }

    #[test]
    fn an_unclosed_fence_hides_nothing() {
        assert_eq!(
            marked("- TODO a\n  ```\n  - TODO b\n  - TODO c"),
            vec![false; 4]
        );
    }

    #[test]
    fn an_unclosed_fence_does_not_swallow_a_later_block() {
        assert_eq!(
            marked("````\nx\n```\ncode\n```\nafter"),
            vec![false, false, false, true, true, false]
        );
    }

    #[test]
    fn an_open_fence_of_one_marker_leaves_the_other_marker_closable() {
        assert_eq!(
            marked("~~~\n```\ncode\n```\n~~~~ rust\nlater"),
            vec![false, false, true, true, false, false]
        );
    }

    #[test]
    fn blocks_back_to_back_are_each_their_own() {
        assert_eq!(
            marked("```\na\n```\n```\nb\n```"),
            vec![false, true, true, false, true, true]
        );
    }

    #[test]
    fn a_closing_fence_may_be_indented_differently_from_the_opening_one() {
        assert_eq!(
            marked("      ```\nx\n```\n  ```\ny\n            ```"),
            vec![false, true, true, false, true, true]
        );
    }
}
