//! Searching every bullet in the vault by the words in it.
//!
//! A bullet is its line and its continuation lines; every word of the query must
//! occur in it, in any order, case-insensitively and with the letters as written
//! (`zolw` does not find `żółw`). A line outside any bullet is a match of its own
//! with an empty trail, since a file that is not an outline is still text somebody
//! wrote. Fenced code and the `@id(...)` are never matched.
//!
//! The walk is the one `bullet.rs` makes — a node's parent is the nearest earlier
//! bullet with a smaller indent — kept as a stack, so the path and the trail of
//! every match cost nothing beyond the one pass over the file.

use std::collections::HashSet;
use std::process::Command;
use std::sync::Arc;

use rayon::prelude::*;
use serde::Serialize;

use crate::bullet::bullet_path;

use crate::code_block::code_lines;
use crate::config::AgendaConfig;
use crate::line;
use crate::source::VaultSource;
use crate::task::{Task, has_state};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TrailStep {
    /// The ancestor's own line as `bullet` reports it, without its `@id`.
    pub text: String,
    pub uid: Option<String>,
    /// Its place in the file's outline, `bullet`'s `path` — where a client goes
    /// when the step is pressed.
    pub path: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MatchTask {
    pub id: String,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct BulletMatch {
    /// `path:line`, 1-based — the bullet's own line.
    pub address: String,
    pub file: String,
    /// The child-index path from the file's top level (`bullet`'s), `""` for a
    /// line outside any bullet.
    pub path: String,
    pub uid: Option<String>,
    /// The line and its continuation lines, joined with `\n`, without the marker,
    /// the indent or the `@id`.
    pub text: String,
    /// The ancestors, outermost first.
    pub trail: Vec<TrailStep>,
    pub task: Option<MatchTask>,
    /// Where the words occur in `text`, as `[start, end)` in UTF-16 units — what
    /// a browser counts in — sorted by start.
    pub hits: Vec<[usize; 2]>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BulletSearch {
    pub query: String,
    /// The query is under the vault's minimum length, so nothing was read.
    pub too_short: bool,
    /// More matched than `limit`; the best `limit` are answered.
    pub truncated: bool,
    pub matches: Vec<BulletMatch>,
}

/// Every bullet matching `query`: the exact phrase before the words scattered,
/// a match on the bullet's own line before one on a continuation, then vault
/// order — and at most `limit` of them.
pub fn search_bullets(
    config: &AgendaConfig,
    query: &str,
    limit: usize,
) -> Result<BulletSearch, String> {
    let words = query_words(query);
    let length: usize = words.iter().map(|word| word.chars().count()).sum();
    if length < config.search_min_length.max(1) {
        return Ok(BulletSearch {
            query: query.to_string(),
            too_short: true,
            truncated: false,
            matches: Vec::new(),
        });
    }

    let needles: Vec<String> = words.iter().map(|word| word.to_lowercase()).collect();
    let phrase = words.join(" ").to_lowercase();
    let files = candidate_files(config, &words)?;

    let mut ranked: Vec<Found> = files
        .par_iter()
        .map(|file| search_file(config, file, &needles, &phrase))
        .collect::<Vec<_>>()
        .into_iter()
        .flatten()
        .collect();
    // Stable, and the files arrive in vault order with their lines in order, so
    // within a rank the vault's own order stands.
    ranked.sort_by_key(|found| found.rank);

    // Only what is answered is built: a query found on every line of a large
    // vault would otherwise parse a task and a trail for each of them.
    let truncated = ranked.len() > limit;
    let matches = ranked
        .into_iter()
        .take(limit)
        .map(|found| to_match(config, found))
        .collect();
    Ok(BulletSearch {
        query: query.to_string(),
        too_short: false,
        truncated,
        matches,
    })
}

/// The query's words: split on whitespace, a `"quoted phrase"` kept as one.
fn query_words(query: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in query.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                push_word(&mut words, &mut current);
            }
            c if c.is_whitespace() && !quoted => push_word(&mut words, &mut current),
            c => current.push(c),
        }
    }
    push_word(&mut words, &mut current);
    words
}

fn push_word(words: &mut Vec<String>, current: &mut String) {
    let word = current.trim();
    if !word.is_empty() {
        words.push(word.to_string());
    }
    current.clear();
}

/// The files worth opening: those holding the longest word, the most selective
/// one a prefilter can ask for alone. Only the vault's markdown files, sorted —
/// the order a match's rank falls back on.
fn candidate_files(config: &AgendaConfig, words: &[String]) -> Result<Vec<String>, String> {
    let longest = words
        .iter()
        .max_by_key(|word| word.chars().count())
        .cloned()
        .unwrap_or_default();
    let markdown: Vec<String> = config.source.list_files();
    let needle = longest.to_lowercase();
    let holds_needle = |file: &String| {
        config
            .source
            .read_string(file)
            .is_some_and(|content| content.to_lowercase().contains(&needle))
    };

    if let VaultSource::Memory(_) = &config.source {
        return Ok(markdown.into_iter().filter(holds_needle).collect());
    }

    // An overlaid file's disk copy is stale, so it is never asked of `rg`.
    let output = Command::new("rg")
        .args(["-i", "-F", "-l", "--", &longest, "."])
        .current_dir(&config.vault_dir)
        .output()
        .map_err(|e| format!("Cannot run rg: {}", e))?;
    let found: HashSet<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| line.strip_prefix("./").unwrap_or(line).to_string())
        .collect();
    Ok(markdown
        .into_iter()
        .filter(|file| {
            if config.source.is_overlaid(file) {
                holds_needle(file)
            } else {
                found.contains(file)
            }
        })
        .collect())
}

/// A bullet with its continuation, or a line outside any bullet, while its
/// text is still being read.
struct Unit {
    line: usize,
    indent: usize,
    text: String,
    /// Where the unit's own line ends in `text`, in UTF-16 units.
    first_line_units: usize,
    bullet: bool,
}

/// A bullet on the walk's stack: an ancestor of what comes next, or the unit
/// being read.
struct Open {
    indent: usize,
    line: usize,
    /// Its index among its siblings.
    step: usize,
    children: usize,
}

/// A unit that matched, with what building its answer needs.
struct Found {
    rank: usize,
    file: String,
    lines: Arc<Vec<String>>,
    line: usize,
    /// Indexes of the ancestors, outermost first.
    ancestors: Vec<usize>,
    path: String,
    text: String,
    bullet: bool,
    hits: Vec<[usize; 2]>,
}

/// What one file holds for the query.
struct FileSearch<'a> {
    file: &'a str,
    lines: Arc<Vec<String>>,
    needles: &'a [String],
    phrase: &'a str,
    found: Vec<Found>,
}

impl FileSearch<'_> {
    /// A unit has been read whole; it is matched now, and its place — path and
    /// trail — is worked out only when it matched. For a bullet the stack's top
    /// is the bullet itself.
    fn settle(&mut self, unit: Unit, stack: &[Open]) {
        let Some((hits, phrase_at)) = find_hits(&unit.text, self.needles, self.phrase) else {
            return;
        };
        let (ancestors, path) = if unit.bullet {
            let ancestors = stack[..stack.len() - 1]
                .iter()
                .map(|open| open.line)
                .collect();
            let path = stack
                .iter()
                .map(|open| open.step.to_string())
                .collect::<Vec<_>>()
                .join(".");
            (ancestors, path)
        } else {
            (Vec::new(), String::new())
        };
        self.found.push(Found {
            rank: rank_of(&unit, &hits, phrase_at),
            file: self.file.to_string(),
            lines: Arc::clone(&self.lines),
            line: unit.line,
            ancestors,
            path,
            text: unit.text,
            bullet: unit.bullet,
            hits,
        });
    }
}

/// One pass over the file, as `bullet.rs` walks it: a node's parent is the
/// nearest earlier bullet with a smaller indent; a deeper non-bullet line right
/// after a bullet is its continuation; any other line is a unit of its own.
fn search_file(config: &AgendaConfig, file: &str, needles: &[String], phrase: &str) -> Vec<Found> {
    let Some(lines) = config.source.read_lines(file) else {
        return Vec::new();
    };
    let lines = Arc::new(lines);
    let code = code_lines(&lines);
    let mut search = FileSearch {
        file,
        lines: Arc::clone(&lines),
        needles,
        phrase,
        found: Vec::new(),
    };
    let mut stack: Vec<Open> = Vec::new();
    let mut roots = 0;
    let mut reading: Option<Unit> = None;

    for (i, line) in lines.iter().enumerate() {
        if code[i] || line.trim().is_empty() {
            if let Some(unit) = reading.take() {
                search.settle(unit, &stack);
            }
            continue;
        }
        let indent = line::indent(line);

        if !line::is_bullet(line) {
            if let Some(unit) = reading.as_mut()
                && unit.bullet
                && indent > unit.indent
            {
                unit.text.push('\n');
                unit.text.push_str(&without_id(line.trim()));
                continue;
            }
            if let Some(unit) = reading.take() {
                search.settle(unit, &stack);
            }
            reading = Some(Unit {
                line: i,
                indent,
                first_line_units: usize::MAX,
                text: without_id(line.trim()),
                bullet: false,
            });
            continue;
        }

        if let Some(unit) = reading.take() {
            search.settle(unit, &stack);
        }
        while stack.last().is_some_and(|open| open.indent >= indent) {
            stack.pop();
        }
        let step = match stack.last_mut() {
            Some(parent) => {
                parent.children += 1;
                parent.children - 1
            }
            None => {
                roots += 1;
                roots - 1
            }
        };
        stack.push(Open {
            indent,
            line: i,
            step,
            children: 0,
        });
        let text = without_id(&line::bullet_text(line));
        reading = Some(Unit {
            line: i,
            indent,
            first_line_units: text.encode_utf16().count(),
            text,
            bullet: true,
        });
    }
    if let Some(unit) = reading.take() {
        search.settle(unit, &stack);
    }
    search.found
}

pub(crate) fn without_id(text: &str) -> String {
    if !text.contains("@id(") {
        return text.trim_end().to_string();
    }
    line::without_property(text, line::ID_PROPERTY)
        .trim_end()
        .to_string()
}

/// Every occurrence of every word in `text`, as UTF-16 ranges sorted by start,
/// and where the whole phrase begins — or `None` when a word is missing.
///
/// ASCII text lowercases in place, so its byte offsets are its UTF-16 offsets
/// and `str` search does the work. Anything else is folded a char at a time,
/// each lowered char remembering the original it came from, so a letter whose
/// lowercase is longer cannot shift a hit.
fn find_hits(
    text: &str,
    needles: &[String],
    phrase: &str,
) -> Option<(Vec<[usize; 2]>, Option<usize>)> {
    if text.is_ascii() {
        let lower = text.to_ascii_lowercase();
        let mut hits = Vec::new();
        for needle in needles {
            let before = hits.len();
            hits.extend(
                lower
                    .match_indices(needle.as_str())
                    .map(|(at, found)| [at, at + found.len()]),
            );
            if hits.len() == before {
                return None;
            }
        }
        hits.sort();
        hits.dedup();
        return Some((hits, lower.find(phrase)));
    }

    let mut folded: Vec<(char, usize, usize)> = Vec::new();
    let mut utf16 = 0;
    for c in text.chars() {
        let width = c.len_utf16();
        for lower in c.to_lowercase() {
            folded.push((lower, utf16, utf16 + width));
        }
        utf16 += width;
    }
    let occurrences = |needle: &str| -> Vec<[usize; 2]> {
        let needle: Vec<char> = needle.chars().collect();
        if needle.is_empty() || needle.len() > folded.len() {
            return Vec::new();
        }
        (0..=folded.len() - needle.len())
            .filter(|&start| {
                folded[start..start + needle.len()]
                    .iter()
                    .zip(&needle)
                    .all(|(f, n)| f.0 == *n)
            })
            .map(|start| [folded[start].1, folded[start + needle.len() - 1].2])
            .collect()
    };

    let mut hits = Vec::new();
    for needle in needles {
        let found = occurrences(needle);
        if found.is_empty() {
            return None;
        }
        hits.extend(found);
    }
    hits.sort();
    hits.dedup();
    let phrase_at = occurrences(phrase).first().map(|hit| hit[0]);
    Some((hits, phrase_at))
}

/// 0 for the phrase on the bullet's own line, 1 on a continuation, 2 for the
/// words apart on the own line, 3 apart anywhere.
fn rank_of(unit: &Unit, hits: &[[usize; 2]], phrase_at: Option<usize>) -> usize {
    let own_line = unit.first_line_units;
    match phrase_at {
        Some(start) if start < own_line => 0,
        Some(_) => 1,
        None if hits.iter().all(|hit| hit[1] <= own_line) => 2,
        None => 3,
    }
}

fn to_match(config: &AgendaConfig, found: Found) -> BulletMatch {
    let address = format!("{}:{}", found.file, found.line + 1);
    let lines = &found.lines;
    let line = &lines[found.line];
    let (uid, task) = if found.bullet {
        let parsed = Task::from_string(config, line, &address);
        let task = has_state(config, line).then(|| MatchTask {
            id: address.clone(),
            state: parsed.state.clone(),
        });
        (parsed.uid, task)
    } else {
        (None, None)
    };
    let trail = found
        .ancestors
        .iter()
        .map(|&index| TrailStep {
            text: without_id(&line::bullet_text(&lines[index])),
            uid: line::uid(&lines[index]).map(String::from),
            path: bullet_path(&lines, index),
        })
        .collect();

    BulletMatch {
        address,
        file: found.file,
        path: found.path,
        uid,
        text: found.text,
        trail,
        task,
        hits: found.hits,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_in_inline_code_stays_in_the_text() {
        assert_eq!(without_id("run `@id(x)` now @id(7)"), "run `@id(x)` now");
    }

    #[test]
    fn an_id_that_opens_the_text_takes_the_space_after_it() {
        assert_eq!(without_id("@id(1) text"), "text");
        assert_eq!(without_id("text @id(1)"), "text");
    }

    /// The budget from the plan: under 100 ms on 2 000 files of 100 lines.
    /// `cargo test --lib bullet_search -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn measure_a_large_vault() {
        let dir = tempfile::TempDir::new().unwrap();
        for file in 0..2000 {
            let mut content = String::new();
            for line in 0..100 {
                let indent = "  ".repeat(line % 4);
                content.push_str(&format!(
                    "{}- note {} of file {} about the orchard and the fence\n",
                    indent, line, file
                ));
            }
            if file % 100 == 0 {
                content.push_str("- the garden bed needs compost\n");
            }
            std::fs::write(dir.path().join(format!("f{}.md", file)), content).unwrap();
        }
        let config = AgendaConfig::new(dir.path().to_path_buf());

        for query in [
            "garden bed",
            "orchard fence",
            "compost",
            "orchard zzz",
            "the",
        ] {
            let started = std::time::Instant::now();
            let found = search_bullets(&config, query, 50).unwrap();
            println!(
                "{:>14}: {} matches, truncated {}, {:?}",
                query,
                found.matches.len(),
                found.truncated,
                started.elapsed()
            );
        }
    }
}
