//! Giving every task a durable identity.
//!
//! A task's address is `path:line`. Insert one line at the top of a file and
//! every address below it changes, so an address answers "reach this task now"
//! and cannot answer "is this the same task as that one" — which is the question
//! any comparison of two versions of a vault has to ask first.
//!
//! So a task carries an `@id(...)`, written into its line. This is the only
//! thing that writes one. It is deliberately **not** done by the commands that
//! create tasks, and never by a read: reads run concurrently and must not write,
//! and a vault that gains ids as a side effect of being looked at is a vault
//! whose history is full of edits nobody made.
//!
//! Running it twice changes nothing, which is what makes it safe to offer as a
//! button. Two lines carrying the same id — the normal result of copying a task
//! line — are not the same task, so every repeat after the first is reissued.

use std::collections::HashSet;

use crate::config::AgendaConfig;
use crate::fs_utils::file_lines_write;
use crate::task::{has_state, is_line_bullet, Task, ID_PROPERTY};

/// How much an index pass changed.
#[derive(Debug, Default, PartialEq)]
pub struct IndexReport {
    /// Tasks that had no id and were given one.
    pub written: usize,
    /// Tasks whose id was already in use by an earlier task, and was replaced.
    pub reassigned: usize,
    /// Every task seen.
    pub tasks: usize,
    /// Files rewritten.
    pub files: usize,
}

impl IndexReport {
    /// Whether anything about the vault changed. The caller commits on this and
    /// nothing else — an index that found nothing to do must not produce a
    /// commit, or the history fills with empty save points.
    pub fn changed(&self) -> bool {
        self.written > 0 || self.reassigned > 0
    }
}

/// A new identity: ten base36 characters, which is short enough to sit in a
/// line a human reads and wide enough that a vault will not see a collision.
/// Generated ids are checked against the ones already seen regardless, since
/// that check has to exist for copy-pasted lines anyway.
fn new_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};

    // Seeded from the clock and the address of a fresh allocation: enough
    // spread for ids minted in one pass, with no dependency added for it.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let boxed = Box::new(0u8);
    let addr = (&*boxed as *const u8) as u64;

    let mut state = nanos ^ addr.rotate_left(17) ^ 0x9E3779B97F4A7C15;
    let mut id = String::with_capacity(10);
    for _ in 0..10 {
        // xorshift64*, enough for identifiers that are checked for collision.
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        let digit = (state.wrapping_mul(0x2545F4914F6CDD1D) >> 33) % 36;
        id.push(char::from_digit(digit as u32, 36).unwrap_or('0'));
    }
    id
}

/// Whether a line is a task line — a bullet carrying a state.
fn is_task_line(line: &str) -> bool {
    is_line_bullet(line) && has_state(line)
}

/// Rewrites a task line with the given identity, leaving everything else on it
/// alone. Deliberately a text edit rather than a re-render: re-rendering would
/// also reorder properties and normalise spacing on every task in the vault,
/// turning an index pass into a reformat of the user's notes.
fn line_with_id(line: &str, uid: &str) -> String {
    let stamp = format!("@{}({})", ID_PROPERTY, uid);
    let existing = format!("@{}(", ID_PROPERTY);

    let Some(start) = line.find(&existing) else {
        return format!("{} {}", line.trim_end(), stamp);
    };
    let Some(end) = line[start..].find(')') else {
        return format!("{} {}", line.trim_end(), stamp);
    };
    format!("{}{}{}", &line[..start], stamp, &line[start + end + 1..])
}

/// Walks the vault, giving every task an id and reissuing duplicates.
///
/// Files are visited in sorted order and lines top to bottom, so which of two
/// tasks sharing an id keeps it is the same answer every run: the first one.
pub fn index_vault(config: &AgendaConfig) -> Result<IndexReport, String> {
    if !config.source.is_writable() {
        return Err("the vault cannot be written to".to_string());
    }

    let mut report = IndexReport::default();
    let mut seen: HashSet<String> = HashSet::new();

    for filename in config.source.list_files() {
        let Some(mut lines) = config.source.read_lines(&filename) else {
            continue;
        };
        let mut touched = false;

        for line in lines.iter_mut() {
            if !is_task_line(line) {
                continue;
            }
            report.tasks += 1;

            match Task::from_string(line, "").uid {
                // First claim on an id keeps it; every repeat is a different
                // task wearing a copied line.
                Some(uid) if seen.insert(uid.clone()) => continue,
                Some(_) => report.reassigned += 1,
                None => report.written += 1,
            }

            let fresh = loop {
                let candidate = new_id();
                if seen.insert(candidate.clone()) {
                    break candidate;
                }
            };
            *line = line_with_id(line, &fresh);
            touched = true;
        }

        if touched {
            let path = config.vault_dir.join(&filename);
            file_lines_write(path.to_string_lossy().as_ref(), &lines)
                .map_err(|e| format!("Cannot write {}: {}", filename, e))?;
            report.files += 1;
        }
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_appended_when_the_line_has_none() {
        assert_eq!(
            line_with_id("- Buy milk #TODO @priority(A)", "abc123"),
            "- Buy milk #TODO @priority(A) @id(abc123)"
        );
    }

    /// Reissuing replaces in place, so a duplicate does not also move the id to
    /// the end of the line and produce a second kind of diff.
    #[test]
    fn an_existing_id_is_replaced_where_it_stands() {
        assert_eq!(
            line_with_id("- Buy milk #TODO @id(old) @priority(A)", "new999"),
            "- Buy milk #TODO @id(new999) @priority(A)"
        );
    }

    /// Everything else on the line is text, not something to re-render: an
    /// index pass must not reorder properties or restyle the user's notes.
    #[test]
    fn nothing_else_on_the_line_is_touched() {
        let line = "    + Odd   spacing #TODO @z(1) @a(2) #tag";

        assert_eq!(
            line_with_id(line, "x"),
            "    + Odd   spacing #TODO @z(1) @a(2) #tag @id(x)"
        );
    }

    #[test]
    fn generated_ids_are_ten_base36_characters() {
        for _ in 0..50 {
            let id = new_id();
            assert_eq!(id.len(), 10, "{}", id);
            assert!(id.chars().all(|c| c.is_ascii_alphanumeric()), "{}", id);
        }
    }

    #[test]
    fn nothing_changed_means_nothing_to_commit() {
        assert!(!IndexReport::default().changed());
        assert!(IndexReport {
            written: 1,
            ..Default::default()
        }
        .changed());
        assert!(IndexReport {
            reassigned: 1,
            ..Default::default()
        }
        .changed());
    }
}
