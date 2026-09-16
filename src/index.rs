//! Giving every task a durable identity.
//!
//! A task's address is `path:line`. Insert one line at the top of a file and
//! every address below it changes, so an address answers "reach this task now"
//! and cannot answer "is this the same task as that one" — which is the question
//! any comparison of two versions of a vault has to ask first.
//!
//! So a task carries an `@id(...)`, written into its line. Two things write one,
//! and never a read: reads run concurrently and must not write, and a vault that
//! gains ids as a side effect of being looked at is a vault whose history is
//! full of edits nobody made.
//!
//! - `index_vault` — the pass over the whole vault, which renumbers from the
//!   smallest free id and reissues duplicates.
//! - `mint_id` — one id for one task being created, so a captured task is
//!   identifiable straight away rather than at the next pass. It answers `None`
//!   for a vault that has **no** ids at all: a vault whose owner has never asked
//!   to be indexed does not start growing identities because they typed a task
//!   (D2).
//!
//! Running it twice changes nothing, which is what makes it safe to offer as a
//! button. Two lines carrying the same id — the normal result of copying a task
//! line — are not the same task, so every repeat after the first is reissued.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::code_block::code_lines;
use crate::config::AgendaConfig;
use crate::fs_utils::file_lines_write;
use crate::task::{ID_PROPERTY, Task, has_state, is_line_bullet};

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

/// Read by the incremental path (`mint_id`). An index pass deliberately ignores
/// this file and deletes it.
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

/// Thrown away at the start of an index pass. An index rebuilds the numbering
/// from the vault itself, so a remembered high-water mark would only stop it
/// filling the gaps it is there to fill — and a pass that dies half way through
/// must not leave a number behind that the next one would trust.
fn forget_last_id(path: &Path) {
    let _ = std::fs::remove_file(path);
}

/// The digits an id is written in: `1`-`9` then `a`-`z`, and **no zero**.
///
/// Thirty-five symbols with no zero makes this bijective numeration: every
/// number has exactly one spelling and no spelling has a leading zero to lose,
/// so `9` is followed by `a`, `z` by `11`, and there is never an `id(01)` that
/// might or might not be `id(1)`.
const ID_DIGITS: &[u8] = b"123456789abcdefghijklmnopqrstuvwxyz";

/// The `n`th id, counting from 1.
fn encode_id(mut n: u64) -> String {
    let base = ID_DIGITS.len() as u64;
    let mut out = Vec::new();
    while n > 0 {
        // Bijective: the digit set has no zero, so the remainder is taken of
        // `n - 1` and the carry divides `n - 1` too.
        let index = ((n - 1) % base) as usize;
        out.push(ID_DIGITS[index]);
        n = (n - 1) / base;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// Which number an id spells, or `None` for one this alphabet cannot express —
/// a hand-written word, or an id from a build that numbered differently. Such an
/// id is still **taken**; it just cannot say where the sequence has got to.
fn decode_id(id: &str) -> Option<u64> {
    if id.is_empty() {
        return None;
    }
    let base = ID_DIGITS.len() as u64;
    let mut value: u64 = 0;
    for byte in id.bytes() {
        let index = ID_DIGITS.iter().position(|d| *d == byte)?;
        value = value.checked_mul(base)?.checked_add(index as u64 + 1)?;
    }
    Some(value)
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
/// - **An index pass starts from the smallest free number.** `1` if `1` is free,
///   then upward, skipping whatever is taken — so the numbering stays dense and
///   a vault of forty tasks does not carry four-character ids because of tasks
///   that were deleted years ago. The cost is deliberate and worth naming: a
///   number freed by a deleted task can be handed to a different task, so two
///   *commits* either side of an index can disagree about which task an id
///   names. Within one diff (stored version against working tree) that only
///   bites when the reuse happened in between.
struct IdSequence {
    next: u64,
    taken: HashSet<String>,
}

impl IdSequence {
    /// From the smallest free number upward — what an index pass uses. Gaps in
    /// the numbering are filled rather than stepped over.
    fn from_start(taken: HashSet<String>) -> Self {
        IdSequence { next: 1, taken }
    }

    /// Continuing past everything already handed out — for adding one task to a
    /// vault that is already indexed, where re-deriving the whole numbering
    /// would be absurd and the remembered high-water mark is the point.
    ///
    /// Used by `mint_id`, which is what a capture calls: it must never hand out
    /// a number an index pass already gave to something, so it starts above
    /// everything rather than in a gap the pass left on purpose.
    fn resuming(taken: HashSet<String>, cached_last: u64) -> Self {
        let highest = taken
            .iter()
            .filter_map(|id| decode_id(id))
            .max()
            .unwrap_or(0);
        IdSequence {
            next: highest.max(cached_last) + 1,
            taken,
        }
    }

    /// The highest number anything in the vault now spells — what an index pass
    /// leaves in the cache, so an incremental add starts above everything rather
    /// than walking into a gap the index deliberately left alone.
    fn high_water(&self) -> u64 {
        self.taken
            .iter()
            .filter_map(|id| decode_id(id))
            .max()
            .unwrap_or(0)
    }

    fn allocate(&mut self) -> String {
        loop {
            let candidate = encode_id(self.next);
            self.next += 1;
            if self.taken.insert(candidate.clone()) {
                return candidate;
            }
        }
    }

    /// The last id handed out. What the *incremental* path leaves in the cache;
    /// an index pass leaves `high_water` instead, which is about the whole vault
    /// rather than about one allocation.
    fn last(&self) -> u64 {
        self.next.saturating_sub(1)
    }
}

/// Every id the vault currently wears — on any bullet, task or not.
///
/// Read in full, always: a candidate must be checked against ids *below* the
/// task being written as well as above it, and the cache is a hint that a
/// hand-edit can already have overtaken. A plain bullet can carry an id too
/// (a portal source), and one the pass did not count is one it would hand out
/// a second time.
fn taken_ids(config: &AgendaConfig) -> HashSet<String> {
    let mut taken = HashSet::new();
    for filename in config.source.list_files() {
        let Some(lines) = config.source.read_lines(&filename) else {
            continue;
        };
        let code = code_lines(&lines);
        for (line, is_code) in lines.iter().zip(code) {
            if is_code || !is_line_bullet(line) {
                continue;
            }
            if let Some(uid) = Task::from_string(config, line, "").uid {
                taken.insert(uid);
            }
        }
    }
    taken
}

/// One id for one task about to be written, or `None` when this vault should not
/// be given ids at all yet.
///
/// **`None` for a vault with no ids in it** (D2). Indexing rewrites every file
/// and is offered behind a confirmation for exactly that reason; a capture must
/// not be the thing that quietly starts writing identities into notes whose
/// owner never asked. Once a vault has been indexed even once, every task made
/// afterwards gets one, which is the case that matters — a diff can then pair a
/// task created since the last commit.
///
/// The number lands **above** everything the vault already spells, rather than
/// in a gap: gaps belong to the index pass, which fills them deliberately after
/// reading everything. A collision is still possible in principle — a hand-typed
/// id further down could equal the candidate — so the whole vault's ids are read
/// first and taken ones are skipped.
pub fn mint_id(config: &AgendaConfig) -> Option<String> {
    if !config.source.is_writable() {
        return None;
    }

    let taken = taken_ids(config);
    if taken.is_empty() {
        return None;
    }

    let cache = sequence_cache_path(&config.vault_dir);
    let mut sequence = IdSequence::resuming(taken, read_last_id(&cache));
    let fresh = sequence.allocate();
    write_last_id(&cache, sequence.last());
    Some(fresh)
}

/// Whether a line is a task line — a bullet carrying a state the vault knows.
fn is_task_line(config: &AgendaConfig, line: &str) -> bool {
    is_line_bullet(line) && has_state(config, line)
}

/// Rewrites a task line with the given identity, leaving everything else on it
/// alone. Deliberately a text edit rather than a re-render: re-rendering would
/// also reorder properties and normalise spacing on every task in the vault,
/// turning an index pass into a reformat of the user's notes.
pub(crate) fn line_with_id(line: &str, uid: &str) -> String {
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

/// What giving one bullet an id came to.
pub struct TaskIndexReport {
    /// The id the bullet now wears — the one it already had, or the fresh one.
    pub uid: String,
    /// Whether anything was written. False when the bullet already had an id.
    pub written: bool,
    /// Where the bullet was found, as `path:line`.
    pub address: String,
    /// The line reached, indent and marker stripped — what a client checks
    /// against the bullet it *meant* before trusting the id.
    pub text: String,
}

/// Where a walk to a bullet starts.
pub enum IndexRoot {
    /// A `path:line` address — the bullet itself, or the root of a path.
    Address(String),
    /// The bullet wearing this id, wherever it is.
    Uid(String),
    /// A vault file's top level; needs a path.
    File(String),
}

/// One bullet, named by a root and the child-index path down from it.
pub struct IndexTarget {
    pub root: IndexRoot,
    pub path: Vec<usize>,
}

impl IndexTarget {
    pub fn address(address: &str) -> Self {
        IndexTarget {
            root: IndexRoot::Address(address.to_string()),
            path: Vec::new(),
        }
    }
}

/// The line's text as a client sees it: indent and bullet marker gone, the
/// rest — `@id` included — as written.
fn bullet_text(line: &str) -> String {
    let trimmed = line.trim_start();
    trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .or_else(|| trimmed.strip_prefix("+ "))
        .unwrap_or(trimmed)
        .trim_end()
        .to_string()
}

/// Gives **one** bullet an id, and writes one line of one file.
///
/// The whole-vault pass is the right answer to "make this vault comparable"; it
/// is an absurd answer to "I want to record an hour against this task", or "I
/// want to point at this bullet from another note" — which is what asking for
/// it there amounted to: rewriting every file in the vault, and asking
/// permission first.
///
/// Any bullet line, task or not: a portal's source is whatever the user was
/// looking at. The id is the smallest free one, exactly as a pass would hand
/// out: the vault is read to see what is taken, and only the target line is
/// rewritten. A bullet that already has an id is left alone and answers with
/// it, so calling this twice is the same as calling it once.
///
/// Unlike `mint_id`, this **does** give the first id in a vault that has none:
/// it is not a side effect of typing a task, it is somebody asking for this
/// bullet to be identifiable.
pub fn index_task(config: &AgendaConfig, target: &IndexTarget) -> Result<TaskIndexReport, String> {
    if !config.source.is_writable() {
        return Err("the vault cannot be written to".to_string());
    }

    let (filename, start) = match &target.root {
        IndexRoot::Address(address) => {
            let (filename, line_number) = split_address(address)?;
            let index = line_number
                .checked_sub(1)
                .ok_or_else(|| format!("No bullet at {}", address))?;
            (filename, Some(index))
        }
        IndexRoot::Uid(uid) => crate::bullet::bullet_line_by_uid(config, uid)
            .map(|(filename, index)| (filename, Some(index)))
            .ok_or_else(|| format!("No bullet with id {}", uid))?,
        IndexRoot::File(filename) => {
            if target.path.is_empty() {
                return Err("--file needs --path".to_string());
            }
            (filename.clone(), None)
        }
    };

    let Some(mut lines) = config.source.read_lines(&filename) else {
        return Err(format!("No such file: {}", filename));
    };
    if let Some(index) = start
        && index >= lines.len()
    {
        return Err(format!("No bullet at {}:{}", filename, index + 1));
    }

    let Some(index) = crate::bullet::walk_path(&lines, start, &target.path) else {
        return Err(format!("No bullet at that path in {}", filename));
    };
    let address = format!("{}:{}", filename, index + 1);
    let line = &lines[index];
    if code_lines(&lines)[index] || !is_line_bullet(line) {
        return Err(format!("No bullet at {}", address));
    }

    if let Some(uid) = Task::from_string(config, line, "").uid {
        return Ok(TaskIndexReport {
            uid,
            written: false,
            address,
            text: bullet_text(line),
        });
    }

    // The vault is the authority for what is taken, the same as in a pass —
    // the cache is only a hint about where to start looking.
    let cache = sequence_cache_path(&config.vault_dir);
    let mut sequence = IdSequence::from_start(taken_ids(config));
    let fresh = sequence.allocate();

    lines[index] = line_with_id(&lines[index], &fresh);
    let text = bullet_text(&lines[index]);
    let path = config.vault_dir.join(&filename);
    file_lines_write(path.to_string_lossy().as_ref(), &lines)
        .map_err(|e| format!("Cannot write {}: {}", filename, e))?;

    // Kept as a hint for the incremental path, exactly as a pass leaves it.
    write_last_id(&cache, sequence.high_water());

    Ok(TaskIndexReport {
        uid: fresh,
        written: true,
        address,
        text,
    })
}

/// `path/to/file.md:12` split into its two halves.
fn split_address(address: &str) -> Result<(String, usize), String> {
    let (path, line) = address
        .rsplit_once(':')
        .ok_or_else(|| format!("{} is not a task address", address))?;
    let number: usize = line
        .parse()
        .map_err(|_| format!("{} is not a task address", address))?;
    Ok((path.to_string(), number))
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
        let code = code_lines(lines);
        for (line_index, line) in lines.iter().enumerate() {
            if code[line_index] || !is_line_bullet(line) {
                continue;
            }
            let is_task = is_task_line(config, line);
            if is_task {
                report.tasks += 1;
            }

            // A plain bullet is a source of identity too: a duplicate on one is
            // reissued exactly as on a task, but a plain bullet *without* an id
            // is left alone — stamping every note in the vault is not what a
            // pass means.
            match Task::from_string(config, line, "").uid {
                Some(uid) if taken.insert(uid.clone()) => continue,
                Some(_) => report.reassigned += 1,
                None if is_task => report.written += 1,
                None => continue,
            }
            needs_id.push((file_index, line_index));
        }
    }

    if needs_id.is_empty() {
        return Ok(report);
    }

    // The vault is the only authority for an index pass: the cache goes first,
    // so the numbering is rebuilt from what is actually there.
    let cache = sequence_cache_path(&config.vault_dir);
    forget_last_id(&cache);
    let mut sequence = IdSequence::from_start(taken);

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

    write_last_id(&cache, sequence.high_water());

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
        let mut sequence = IdSequence::from_start(HashSet::new());

        assert_eq!(sequence.allocate(), "1");
        assert_eq!(sequence.allocate(), "2");
        assert_eq!(sequence.allocate(), "3");
    }

    /// Digits run out at 9 and letters carry on from there; `z` is the last
    /// single character, and the next id is two characters, not `10`.
    #[test]
    fn the_alphabet_runs_one_to_nine_then_a_to_z() {
        let cases = [
            (1, "1"),
            (9, "9"),
            (10, "a"),
            (11, "b"),
            (35, "z"),
            (36, "11"),
            (37, "12"),
            (44, "19"),
            (45, "1a"),
            (70, "1z"),
            (71, "21"),
        ];

        for (n, expected) in cases {
            assert_eq!(encode_id(n), expected, "encode({})", n);
        }
    }

    /// Every id spells exactly one number, which is what lets the sequence
    /// resume from whatever the vault already holds.
    #[test]
    fn an_id_reads_back_as_the_number_it_spells() {
        for n in 1..2000u64 {
            assert_eq!(decode_id(&encode_id(n)), Some(n), "round trip {}", n);
        }
    }

    /// No zero in the alphabet, so there is no second spelling of a number and
    /// nothing to strip: `01` is not an id at all.
    #[test]
    fn an_id_this_alphabet_cannot_spell_is_not_a_number() {
        assert_eq!(decode_id("01"), None);
        assert_eq!(decode_id("a b"), None);
        assert_eq!(decode_id(""), None);
    }

    /// An index pass starts at the smallest free number and fills the gaps,
    /// skipping whatever is already worn — so a vault does not grow long ids
    /// because of tasks that no longer exist.
    #[test]
    fn an_index_pass_fills_the_gaps_from_the_smallest() {
        let taken: HashSet<String> = ["2".to_string(), "3".to_string()].into_iter().collect();
        let mut sequence = IdSequence::from_start(taken);

        assert_eq!(sequence.allocate(), "1");
        assert_eq!(sequence.allocate(), "4");
        assert_eq!(sequence.allocate(), "5");
    }

    /// The cache belongs to the incremental path: adding one task to an indexed
    /// vault continues past everything rather than re-deriving the numbering.
    #[test]
    fn resuming_continues_past_the_remembered_mark() {
        let mut sequence = IdSequence::resuming(HashSet::new(), 40);

        assert_eq!(sequence.allocate(), encode_id(41));
    }

    /// The cache is a hint. A vault it knows nothing about must still be given
    /// ids that do not collide with the ones already in it.
    #[test]
    fn the_vault_outranks_a_stale_cache() {
        let taken: HashSet<String> = ["9".to_string()].into_iter().collect();
        let mut sequence = IdSequence::resuming(taken, 2);

        // Ten is `a`, not `10` — the vault's own `9` is what sets the floor.
        assert_eq!(sequence.allocate(), "a");
    }

    /// Ids that are not numbers at all — hand-written, or from an older build —
    /// are still respected as taken.
    /// A hand-written id this alphabet cannot spell still holds its place: it
    /// cannot say where the sequence has got to, but it must not be handed out
    /// to somebody else either.
    #[test]
    fn an_unspellable_id_is_still_taken() {
        let taken: HashSet<String> = ["notes-2024".to_string(), "1".to_string()]
            .into_iter()
            .collect();
        let mut sequence = IdSequence::from_start(taken);

        assert_eq!(sequence.allocate(), "2");
    }

    /// What an index leaves behind is the whole vault's high-water mark, not
    /// the last number this pass happened to hand out — an incremental add must
    /// start above everything, not in a gap the index chose to leave.
    #[test]
    fn the_cache_is_left_at_the_vaults_high_water_mark() {
        let taken: HashSet<String> = ["9".to_string()].into_iter().collect();
        let mut sequence = IdSequence::from_start(taken);

        assert_eq!(sequence.allocate(), "1");
        assert_eq!(sequence.high_water(), 9);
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
        assert!(
            IndexReport {
                written: 1,
                ..Default::default()
            }
            .changed()
        );
        assert!(
            IndexReport {
                reassigned: 1,
                ..Default::default()
            }
            .changed()
        );
    }
}
