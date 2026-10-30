//! Searching every bullet in the vault by the words in it.
//!
//! A bullet is its line and its continuation lines; every word of the query must
//! occur in it, in any order, case-insensitively and with the letters as written
//! (`zolw` does not find `żółw`). A line outside any bullet is a match of its own
//! with an empty trail, since a file that is not an outline is still text somebody
//! wrote. Fenced code and the `@id(...)` are never matched.
//!
//! A bullet's text is what `bullet` answers as its text — its line and the lines
//! up to its first child — and its path and trail are `outline.rs`'s.

use std::collections::HashSet;
use std::process::Command;
use std::sync::Arc;

use rayon::prelude::*;
use serde::Serialize;

use crate::config::AgendaConfig;
use crate::line;
use crate::outline::Outline;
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

/// A bullet with its text, or a line outside any bullet's text.
struct Unit {
    line: usize,
    text: String,
    /// Where the unit's own line ends in `text`, in UTF-16 units.
    first_line_units: usize,
    bullet: bool,
}

/// A unit that matched, with what building its answer needs.
struct Found {
    rank: usize,
    file: String,
    lines: Arc<Vec<String>>,
    outline: Arc<Outline>,
    line: usize,
    path: String,
    text: String,
    bullet: bool,
    hits: Vec<[usize; 2]>,
}

/// The bullet at `index` and its text: the lines up to its first child,
/// blank lines and fenced code left out.
fn bullet_unit(lines: &[String], outline: &Outline, index: usize) -> Unit {
    let mut text = without_id(&line::bullet_text(&lines[index]));
    let first_line_units = text.encode_utf16().count();
    let text_lines = index + 1..outline.text_end(index);
    for (at, continuation) in lines
        .iter()
        .enumerate()
        .take(text_lines.end)
        .skip(text_lines.start)
    {
        if outline.code()[at] || continuation.trim().is_empty() {
            continue;
        }
        text.push('\n');
        text.push_str(&without_id(continuation.trim()));
    }
    Unit {
        line: index,
        text,
        first_line_units,
        bullet: true,
    }
}

/// One pass over the file's outline: a bullet with its text is one unit, any
/// other line outside code is a unit of its own. A unit's place — path and
/// trail — is worked out only when it matched.
fn search_file(config: &AgendaConfig, file: &str, needles: &[String], phrase: &str) -> Vec<Found> {
    let Some(lines) = config.source.read_lines(file) else {
        return Vec::new();
    };
    let outline = Arc::new(Outline::of(&lines));
    let lines = Arc::new(lines);
    let mut found = Vec::new();
    let mut read_until = 0;

    for i in 0..lines.len() {
        if i < read_until || outline.code()[i] || lines[i].trim().is_empty() {
            continue;
        }
        let unit = if outline.is_bullet(i) {
            read_until = outline.text_end(i);
            bullet_unit(&lines, &outline, i)
        } else {
            Unit {
                line: i,
                text: without_id(lines[i].trim()),
                first_line_units: usize::MAX,
                bullet: false,
            }
        };
        let Some((hits, phrase_at)) = find_hits(&unit.text, needles, phrase) else {
            continue;
        };
        found.push(Found {
            rank: rank_of(&unit, &hits, phrase_at),
            file: file.to_string(),
            lines: Arc::clone(&lines),
            outline: Arc::clone(&outline),
            line: unit.line,
            path: match unit.bullet {
                true => outline.path(unit.line),
                false => String::new(),
            },
            text: unit.text,
            bullet: unit.bullet,
            hits,
        });
    }
    found
}

/// The bullets above the one at `index`, outermost first.
pub(crate) fn trail_of(outline: &Outline, lines: &[String], index: usize) -> Vec<TrailStep> {
    let mut trail: Vec<TrailStep> = outline
        .ancestors(index)
        .map(|at| TrailStep {
            text: without_id(&line::bullet_text(&lines[at])),
            uid: line::uid(&lines[at]).map(String::from),
            path: outline.path(at),
        })
        .collect();
    trail.reverse();
    trail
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
    let trail = match found.bullet {
        true => trail_of(&found.outline, lines, found.line),
        false => Vec::new(),
    };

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
