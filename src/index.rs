//! A `path:line` address moves when a line above it is inserted, so a task
//! carries an `@id(...)` to stay recognisable across versions. Only
//! `index_vault`, `mint_id` and `index_task` write one, never a read.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use crate::code_block::code_lines;
use crate::config::AgendaConfig;
use crate::fs_utils::{BOM, lines_content};
use crate::line;
use crate::outlined_file::OutlinedFile;
use crate::scan::scan_every;
use crate::task::has_state;

#[derive(Debug, Default, PartialEq)]
pub struct IndexReport {
    pub written: usize,
    /// Ids already worn by an earlier task, replaced.
    pub reassigned: usize,
    pub tasks: usize,
    pub files: usize,
}

impl IndexReport {
    #[cfg(test)]
    /// The caller commits on this alone, so a no-op index makes no empty commit.
    pub fn changed(&self) -> bool {
        self.written > 0 || self.reassigned > 0
    }
}

/// A hint, never the truth: every id in the vault is read before one is handed
/// out. Kept in the temp directory so no user ever has to back it up.
pub(crate) fn sequence_cache_path(vault_dir: &Path) -> PathBuf {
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

fn write_last_id(config: &AgendaConfig, path: &Path, last: u64) {
    if config.source.may_remember() {
        let _ = std::fs::write(path, last.to_string());
    }
}

/// An index pass rebuilds the numbering from the vault; a remembered mark would
/// stop it filling gaps.
fn forget_last_id(config: &AgendaConfig, path: &Path) {
    if config.source.may_remember() {
        let _ = std::fs::remove_file(path);
    }
}

/// No zero: bijective numeration, so every number has exactly one spelling and
/// there is never an `id(01)` that might be `id(1)`.
const ID_DIGITS: &[u8] = b"123456789abcdefghijklmnopqrstuvwxyz";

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

/// `None` for an id this alphabet cannot spell, which is still taken.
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

/// `taken` holds every id in the whole vault, so a candidate is checked against
/// ids further down too. Filling gaps keeps ids short, at a known cost: a number
/// freed by a deleted task can name a different task in commits either side of
/// an index.
struct IdSequence {
    next: u64,
    taken: HashSet<String>,
}

impl IdSequence {
    fn from_start(taken: HashSet<String>) -> Self {
        IdSequence { next: 1, taken }
    }

    /// Starts above everything, never in a gap an index pass left on purpose.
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

    fn last(&self) -> u64 {
        self.next.saturating_sub(1)
    }
}

/// A bullet wearing an `@id(...)`: where it is now, and whether it is a task.
pub struct Wearer {
    pub file: String,
    /// 0-based.
    pub index: usize,
    pub uid: String,
    pub task: bool,
}

/// The bullets in `file` wearing an id whose line spells `spelled`, top to
/// bottom. A line that does not spell it is never parsed, and a file with no
/// such line has no outline built — which is what makes a lookup by id cheap.
fn wearers_in(config: &AgendaConfig, file: &str, spelled: &str) -> Vec<Wearer> {
    let Some(lines) = config.source.read_lines(file) else {
        return Vec::new();
    };
    let candidates: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i].contains(spelled))
        .collect();
    if candidates.is_empty() {
        return Vec::new();
    }
    let file = OutlinedFile::from_lines(file, lines);
    candidates
        .into_iter()
        .filter(|&i| file.outline().is_bullet(i))
        .filter_map(|i| {
            let lines = file.lines();
            let uid = line::uid(&lines[i])?.to_string();
            Some(Wearer {
                file: file.filename().to_string(),
                index: i,
                uid,
                task: has_state(config, &lines[i]),
            })
        })
        .collect()
}

/// Where the bullet wearing `uid` is now: the first, in vault order (files
/// sorted, lines top to bottom), that `accepts` lets through — so two bullets
/// sharing an id until the next index pass answer the same one every time.
/// The one way in for "where is this id now"; files are read in parallel.
fn first_wearer(
    config: &AgendaConfig,
    uid: &str,
    accepts: impl Fn(&Wearer) -> bool + Sync,
) -> Option<Wearer> {
    let spelled = format!("@{}({})", line::ID_PROPERTY, uid);
    config
        .source
        .list_files()
        .par_iter()
        .find_map_first(|file| {
            wearers_in(config, file, &spelled)
                .into_iter()
                .find(|wearer| wearer.uid == uid && accepts(wearer))
        })
}

/// The file and 0-based line of the bullet wearing `uid`, task or not.
pub fn bullet_wearing(config: &AgendaConfig, uid: &str) -> Option<(String, usize)> {
    first_wearer(config, uid, |_| true).map(|wearer| (wearer.file, wearer.index))
}

/// The `path:line` address of the task wearing `uid`.
pub fn task_wearing(config: &AgendaConfig, uid: &str) -> Option<String> {
    first_wearer(config, uid, |wearer| wearer.task)
        .map(|wearer| format!("{}:{}", wearer.file, wearer.index + 1))
}

/// Plain bullets too (a portal source): an id the pass did not count is one it
/// would hand out twice. Every id is read on every call — no cache — so a
/// hand-typed one is seen.
fn taken_ids(config: &AgendaConfig) -> HashSet<String> {
    let spelled = format!("@{}(", line::ID_PROPERTY);
    config
        .source
        .list_files()
        .par_iter()
        .map(|file| wearers_in(config, file, &spelled))
        .flatten_iter()
        .map(|wearer| wearer.uid)
        .collect()
}

/// `None` for a vault with no ids (D2): a capture must not start writing ids
/// into notes whose owner never asked for an index.
pub fn mint_id(config: &AgendaConfig) -> Option<String> {
    let taken = taken_ids(config);
    if taken.is_empty() {
        return None;
    }

    let cache = sequence_cache_path(&config.vault_dir);
    let mut sequence = IdSequence::resuming(taken, read_last_id(&cache));
    let fresh = sequence.allocate();
    write_last_id(config, &cache, sequence.last());
    Some(fresh)
}

fn is_task_line(config: &AgendaConfig, line: &str) -> bool {
    line::is_bullet(line) && has_state(config, line)
}

pub struct TaskIndexReport {
    pub uid: String,
    pub written: bool,
    pub address: String,
    /// A client checks this against the bullet it meant before trusting the id.
    pub text: String,
}

pub enum IndexRoot {
    Address(String),
    Uid(String),
    File(String),
}

/// One bullet, named by a root and the child-index path down from it.
pub struct IndexTarget {
    pub root: IndexRoot,
    pub path: Vec<usize>,
}

impl IndexTarget {
    #[cfg(test)]
    pub fn address(address: &str) -> Self {
        IndexTarget {
            root: IndexRoot::Address(address.to_string()),
            path: Vec::new(),
        }
    }
}

/// Unlike `mint_id`, gives the first id in a vault that has none: somebody
/// asked for this bullet to be identifiable.
pub fn index_task(config: &AgendaConfig, target: &IndexTarget) -> Result<TaskIndexReport, String> {
    let (filename, start) = match &target.root {
        IndexRoot::Address(address) => {
            let (filename, line_number) = split_address(address)?;
            let index = line_number
                .checked_sub(1)
                .ok_or_else(|| format!("No bullet at {}", address))?;
            (filename, Some(index))
        }
        IndexRoot::Uid(uid) => bullet_wearing(config, uid)
            .map(|(filename, index)| (filename, Some(index)))
            .ok_or_else(|| format!("No bullet with id {}", uid))?,
        IndexRoot::File(filename) => {
            if target.path.is_empty() {
                return Err("--file needs --path".to_string());
            }
            (filename.clone(), None)
        }
    };

    let Some(mut file) = OutlinedFile::read(&config.source, &filename) else {
        return Err(format!("No such file: {}", filename));
    };
    if let Some(index) = start
        && index >= file.lines().len()
    {
        return Err(format!("No bullet at {}:{}", filename, index + 1));
    }

    let Some(index) = file.outline().walk(start, &target.path) else {
        return Err(format!("No bullet at that path in {}", filename));
    };
    let address = format!("{}:{}", filename, index + 1);
    let line = file.line(index);
    if !file.outline().is_bullet(index) {
        return Err(format!("No bullet at {}", address));
    }

    if let Some(uid) = line::uid(line).map(String::from) {
        return Ok(TaskIndexReport {
            uid,
            written: false,
            address,
            text: line::bullet_text(line),
        });
    }

    let cache = sequence_cache_path(&config.vault_dir);
    let mut sequence = IdSequence::from_start(taken_ids(config));
    let fresh = sequence.allocate();

    let tagged = line::with_uid(file.line(index), &fresh);
    let text = line::bullet_text(&tagged);
    file.replace_line(index, tagged);
    file.commit(&config.source)?;

    write_last_id(config, &cache, sequence.high_water());

    Ok(TaskIndexReport {
        uid: fresh,
        written: true,
        address,
        text,
    })
}

fn split_address(address: &str) -> Result<(String, usize), String> {
    let (path, line) = address
        .rsplit_once(':')
        .ok_or_else(|| format!("{} is not a task address", address))?;
    let number: usize = line
        .parse()
        .map_err(|_| format!("{} is not a task address", address))?;
    Ok((path.to_string(), number))
}

/// Of two bullets sharing an id, the first in sorted file order keeps it.
pub fn index_vault(config: &AgendaConfig) -> Result<IndexReport, String> {
    config.source.accepts_whole_file(".")?;
    let mut files: Vec<(String, Vec<String>)> = scan_every(&config.source)
        .into_iter()
        .map(|scanned| (scanned.file, scanned.lines))
        .collect();

    let mut report = IndexReport::default();
    let mut taken: HashSet<String> = HashSet::new();
    let mut needs_id: Vec<(usize, usize)> = Vec::new();

    for (file_index, (_, lines)) in files.iter().enumerate() {
        let code = code_lines(lines);
        for (line_index, line) in lines.iter().enumerate() {
            if code[line_index] || !line::is_bullet(line) {
                continue;
            }
            let is_task = is_task_line(config, line);
            if is_task {
                report.tasks += 1;
            }

            // A plain bullet's duplicate is reissued; one without an id is left alone.
            match line::uid(line).map(String::from) {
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

    let cache = sequence_cache_path(&config.vault_dir);
    forget_last_id(config, &cache);
    let mut sequence = IdSequence::from_start(taken);

    let mut touched: HashSet<usize> = HashSet::new();
    for (file_index, line_index) in needs_id {
        let fresh = sequence.allocate();
        let line = &mut files[file_index].1[line_index];
        *line = line::with_uid(line, &fresh);
        touched.insert(file_index);
    }

    for (file_index, (filename, lines)) in files.iter().enumerate() {
        if !touched.contains(&file_index) {
            continue;
        }
        let bom = config
            .source
            .read_string(filename)
            .is_some_and(|content| content.starts_with(BOM));
        let content = lines_content(lines);
        let content = if bom {
            format!("{BOM}{content}")
        } else {
            content
        };
        config.source.write_whole(filename, &content)?;
        report.files += 1;
    }

    write_last_id(config, &cache, sequence.high_water());

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minting_an_id_in_a_bom_file_keeps_the_bom() {
        let vault =
            crate::test_support::TempVault::new(&[("a.md", "\u{feff}- TODO one\n- TODO two\n")]);

        index_vault(&vault.config).unwrap();

        let written = vault.read("a.md");
        assert!(written.starts_with(BOM), "{written:?}");
        assert!(written.contains("@id("), "{written:?}");
    }

    #[test]
    fn ids_are_handed_out_in_order() {
        let mut sequence = IdSequence::from_start(HashSet::new());

        assert_eq!(sequence.allocate(), "1");
        assert_eq!(sequence.allocate(), "2");
        assert_eq!(sequence.allocate(), "3");
    }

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

    #[test]
    fn an_id_reads_back_as_the_number_it_spells() {
        for n in 1..2000u64 {
            assert_eq!(decode_id(&encode_id(n)), Some(n), "round trip {}", n);
        }
    }

    #[test]
    fn an_id_this_alphabet_cannot_spell_is_not_a_number() {
        assert_eq!(decode_id("01"), None);
        assert_eq!(decode_id("a b"), None);
        assert_eq!(decode_id(""), None);
    }

    #[test]
    fn an_index_pass_fills_the_gaps_from_the_smallest() {
        let taken: HashSet<String> = ["2".to_string(), "3".to_string()].into_iter().collect();
        let mut sequence = IdSequence::from_start(taken);

        assert_eq!(sequence.allocate(), "1");
        assert_eq!(sequence.allocate(), "4");
        assert_eq!(sequence.allocate(), "5");
    }

    #[test]
    fn resuming_continues_past_the_remembered_mark() {
        let mut sequence = IdSequence::resuming(HashSet::new(), 40);

        assert_eq!(sequence.allocate(), encode_id(41));
    }

    #[test]
    fn the_vault_outranks_a_stale_cache() {
        let taken: HashSet<String> = ["9".to_string()].into_iter().collect();
        let mut sequence = IdSequence::resuming(taken, 2);

        // Ten is `a`, not `10` — the vault's own `9` is what sets the floor.
        assert_eq!(sequence.allocate(), "a");
    }

    #[test]
    fn an_unspellable_id_is_still_taken() {
        let taken: HashSet<String> = ["notes-2024".to_string(), "1".to_string()]
            .into_iter()
            .collect();
        let mut sequence = IdSequence::from_start(taken);

        assert_eq!(sequence.allocate(), "2");
    }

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
