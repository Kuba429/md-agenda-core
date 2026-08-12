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
use std::path::{Path, PathBuf};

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

/// Where the last id handed out for a vault is remembered between runs.
///
/// A **hint, never the truth.** The authority is the vault itself: every id in
/// it is collected before anything is handed out, and a candidate that is taken
/// is skipped. Losing this file, or running against a vault it knows nothing
/// about, costs a slower first allocation and nothing else.
///
/// Keyed by the vault's path so two vaults do not push each other's numbering
/// up, and kept in the temp directory because it is a cache: it must never be
/// something a user has to back up, sync or reason about.
fn sequence_cache_path(vault_dir: &Path) -> PathBuf {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    vault_dir.hash(&mut hasher);
    std::env::temp_dir().join(format!("agenda-core-ids-{:016x}", hasher.finish()))
}

fn read_last_id(path: &Path) -> u64 {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0)
}

/// Best-effort: a cache that cannot be written costs the next run one scan
/// upward, which is not a reason to fail an index that already succeeded.
fn write_last_id(path: &Path, last: u64) {
    let _ = std::fs::write(path, last.to_string());
}

/// Hands out the next free id in the sequence.
///
/// Ids count upward rather than being random, so they stay short and are the
/// same shape everywhere. Two rules make that safe:
///
/// - **A number already in the vault is skipped**, however it got there — a
///   hand-typed id, a copied line, or a vault indexed by a build that numbered
///   differently. `taken` holds every id found in the *whole* vault before the
///   first one is handed out, which is why indexing reads everything first: a
///   candidate must be checked against ids further down the vault, not only
///   against the ones already passed.
/// - **The counter never goes backwards.** It starts past the highest id the
///   vault holds and past the cached last one, so deleting a task does not put
///   its number back into circulation — a number that meant one task last week
///   must not silently come to mean another.
struct IdSequence {
    next: u64,
    taken: HashSet<String>,
}

impl IdSequence {
    fn new(taken: HashSet<String>, cached_last: u64) -> Self {
        // Past anything the vault already uses, so an unindexed vault carrying
        // hand-written numbers does not spend the first allocations colliding.
        let highest = taken
            .iter()
            .filter_map(|id| id.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        IdSequence {
            next: highest.max(cached_last) + 1,
            taken,
        }
    }

    fn allocate(&mut self) -> String {
        loop {
            let candidate = self.next.to_string();
            self.next += 1;
            if self.taken.insert(candidate.clone()) {
                return candidate;
            }
        }
    }

    /// The last id handed out, for the cache.
    fn last(&self) -> u64 {
        self.next.saturating_sub(1)
    }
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

    // Read once, keep the lines: the whole vault has to be known before the
    // first id is handed out, or a sequential candidate could be given to one
    // task while an existing task further down already wears it.
    let mut files: Vec<(String, Vec<String>)> = Vec::new();
    for filename in config.source.list_files() {
        if let Some(lines) = config.source.read_lines(&filename) {
            files.push((filename, lines));
        }
    }

    let mut report = IndexReport::default();
    let mut taken: HashSet<String> = HashSet::new();
    // Which task lines must be rewritten, as (file index, line index). A line
    // is here because it has no id, or because a task above it already had the
    // same one — the first claim keeps it, so the answer never depends on the
    // order files happen to be read in.
    let mut needs_id: Vec<(usize, usize)> = Vec::new();

    for (file_index, (_, lines)) in files.iter().enumerate() {
        for (line_index, line) in lines.iter().enumerate() {
            if !is_task_line(line) {
                continue;
            }
            report.tasks += 1;

            match Task::from_string(line, "").uid {
                Some(uid) if taken.insert(uid.clone()) => continue,
                Some(_) => report.reassigned += 1,
                None => report.written += 1,
            }
            needs_id.push((file_index, line_index));
        }
    }

    if needs_id.is_empty() {
        return Ok(report);
    }

    let cache = sequence_cache_path(&config.vault_dir);
    let mut sequence = IdSequence::new(taken, read_last_id(&cache));

    let mut touched: HashSet<usize> = HashSet::new();
    for (file_index, line_index) in needs_id {
        let fresh = sequence.allocate();
        let line = &mut files[file_index].1[line_index];
        *line = line_with_id(line, &fresh);
        touched.insert(file_index);
    }

    for file_index in 0..files.len() {
        if !touched.contains(&file_index) {
            continue;
        }
        let (filename, lines) = &files[file_index];
        let path = config.vault_dir.join(filename);
        file_lines_write(path.to_string_lossy().as_ref(), lines)
            .map_err(|e| format!("Cannot write {}: {}", filename, e))?;
        report.files += 1;
    }

    write_last_id(&cache, sequence.last());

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

    /// Ids count upward, so they stay short and read the same everywhere.
    #[test]
    fn ids_are_handed_out_in_order() {
        let mut sequence = IdSequence::new(HashSet::new(), 0);

        assert_eq!(sequence.allocate(), "1");
        assert_eq!(sequence.allocate(), "2");
        assert_eq!(sequence.allocate(), "3");
        assert_eq!(sequence.last(), 3);
    }

    /// A number already worn by a task further down the vault is skipped, not
    /// handed to a second task.
    #[test]
    fn a_taken_number_is_skipped() {
        let taken: HashSet<String> = ["2".to_string(), "3".to_string()].into_iter().collect();
        let mut sequence = IdSequence::new(taken, 0);

        // The counter starts past the highest number the vault already holds.
        assert_eq!(sequence.allocate(), "4");
    }

    /// Ids of deleted tasks are not put back into circulation: a number that
    /// meant one task last week must not quietly come to mean another.
    #[test]
    fn the_cache_stops_the_sequence_going_backwards() {
        let mut sequence = IdSequence::new(HashSet::new(), 40);

        assert_eq!(sequence.allocate(), "41");
    }

    /// The cache is a hint. A vault it knows nothing about must still be given
    /// ids that do not collide with the ones already in it.
    #[test]
    fn the_vault_outranks_a_stale_cache() {
        let taken: HashSet<String> = ["9".to_string()].into_iter().collect();
        let mut sequence = IdSequence::new(taken, 2);

        assert_eq!(sequence.allocate(), "10");
    }

    /// Ids that are not numbers at all — hand-written, or from an older build —
    /// are still respected as taken.
    #[test]
    fn a_non_numeric_id_is_still_taken() {
        let taken: HashSet<String> = ["kdy6wpkcq8".to_string(), "1".to_string()]
            .into_iter()
            .collect();
        let mut sequence = IdSequence::new(taken, 0);

        assert_eq!(sequence.allocate(), "2");
    }

    #[test]
    fn the_cache_is_keyed_by_vault() {
        assert_ne!(
            sequence_cache_path(Path::new("/one/vault")),
            sequence_cache_path(Path::new("/another/vault"))
        );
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
