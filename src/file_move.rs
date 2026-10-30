//! Moving a file, and every link in the vault that landed on it with it.
//!
//! Links are rewritten here rather than by a client because where a link lands
//! is core's rule (`links.rs`), and both clients rename files.

use crate::code_block::code_lines;
use crate::config::AgendaConfig;
use crate::files::resolve_vault_path;
use crate::fs_utils::write_atomic;
use crate::line;
use crate::links::{Lookup, rewritten};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::ops::Range;
use std::path::Path;

/// One link rewritten: `file` is where the line is once the move is done, and
/// `line` is 1-based. `from` and `to` are the whole link, as written before and
/// after.
#[derive(Debug, Serialize, PartialEq)]
pub struct LinkEdit {
    pub file: String,
    pub line: usize,
    pub from: String,
    pub to: String,
}

struct Replacement {
    range: Range<usize>,
    text: String,
}

/// The rewrites planned for one file, by 0-based line.
struct FileEdits {
    file: String,
    lines: BTreeMap<usize, Vec<Replacement>>,
}

/// Moves `from` to `to` and rewrites every link that should still land where it
/// did: each one that landed on `from`, links inside the moved file whose base
/// moved with it, and any `[[name]]` elsewhere whose match the new name would
/// have taken over. Answers the edits; `dry_run` answers them without writing.
///
/// The new file is written before any link points at it, and the old one is
/// removed last, so a failure part-way leaves the content in both places,
/// never in neither.
pub fn file_move(
    config: &AgendaConfig,
    from: &str,
    to: &str,
    dry_run: bool,
) -> Result<Vec<LinkEdit>, String> {
    let from_full = resolve_vault_path(config, from)?;
    let to_full = resolve_vault_path(config, to)?;
    let from = clean(from);
    let to = clean(to);
    if from_full.is_dir() {
        return Err(format!("{from} is a folder; only a file can be moved"));
    }
    if !from_full.is_file() {
        return Err(format!("No file at {from}"));
    }
    if to.is_empty() || from == to || to_full.exists() {
        return Err(format!("{to} already exists"));
    }

    let moves = [(from.clone(), to.clone())];
    let planned = plan(config, &moves);
    let edits = planned
        .iter()
        .flat_map(|file| described(config, &moves, file))
        .collect();
    if dry_run {
        return Ok(edits);
    }

    let content = fs::read(&from_full).map_err(|e| format!("Cannot read {from}: {e}"))?;
    let content = match planned.iter().find(|file| file.file == from) {
        Some(moved) => applied(&content, &moved.lines),
        None => content,
    };
    write_new(&to_full, &content).map_err(|e| format!("Cannot write {to}: {e}"))?;

    for file in planned.iter().filter(|file| file.file != from) {
        let full = config.vault_dir.join(&file.file);
        let content = fs::read(&full).map_err(|e| format!("Cannot read {}: {e}", file.file))?;
        write_atomic(&full, &applied(&content, &file.lines))
            .map_err(|e| format!("Cannot write {}: {e}", file.file))?;
    }

    fs::remove_file(&from_full).map_err(|e| format!("Cannot remove {from}: {e}"))?;
    Ok(edits)
}

/// Moves the folder `from` to `to` — every file in it, of every kind, and every
/// folder under it — and rewrites the links the way `file_move` does, as one
/// move of each file in it. The folder is renamed in one step before any link
/// is rewritten, so a failure part-way leaves links stale, never content lost.
pub fn dir_move(
    config: &AgendaConfig,
    from: &str,
    to: &str,
    dry_run: bool,
) -> Result<Vec<LinkEdit>, String> {
    let from_full = resolve_vault_path(config, from)?;
    let to_full = resolve_vault_path(config, to)?;
    let from = clean(from);
    let to = clean(to);
    if !from_full.is_dir() || from.is_empty() {
        return Err(format!("No folder at {from}"));
    }
    if to.is_empty() || from == to || to_full.exists() {
        return Err(format!("{to} already exists"));
    }
    if to.starts_with(&format!("{from}/")) {
        return Err(format!("{from} cannot move inside itself"));
    }

    let moves: Vec<(String, String)> = files_under(&from_full, &from)
        .into_iter()
        .map(|file| {
            let moved = format!("{to}{}", &file[from.len()..]);
            (file, moved)
        })
        .collect();
    let planned = plan(config, &moves);
    let edits = planned
        .iter()
        .flat_map(|file| described(config, &moves, file))
        .collect();
    if dry_run {
        return Ok(edits);
    }

    if let Some(parent) = to_full.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot make {to}: {e}"))?;
    }
    fs::rename(&from_full, &to_full).map_err(|e| format!("Cannot move {from}: {e}"))?;

    for file in &planned {
        let lives_at = where_it_lives(&file.file, &moves);
        let full = config.vault_dir.join(lives_at);
        let content = fs::read(&full).map_err(|e| format!("Cannot read {lives_at}: {e}"))?;
        write_atomic(&full, &applied(&content, &file.lines))
            .map_err(|e| format!("Cannot write {lives_at}: {e}"))?;
    }
    Ok(edits)
}

/// Every file under `dir`, as vault paths starting with `prefix`; links are
/// not followed — a move takes what is in the folder, not what it points at.
fn files_under(dir: &Path, prefix: &str) -> Vec<String> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = format!("{prefix}/{}", entry.file_name().to_string_lossy());
        if kind.is_dir() {
            found.extend(files_under(&entry.path(), &path));
        } else if kind.is_file() {
            found.push(path);
        }
    }
    found
}

fn plan(config: &AgendaConfig, moves: &[(String, String)]) -> Vec<FileEdits> {
    let before = Lookup::of(config);
    let after = Lookup::after_moves(config, moves);
    let mut planned = Vec::new();

    for file in before.files() {
        let lives_at = where_it_lives(file, moves);
        let lines = config.source.read_lines(file).unwrap_or_default();
        let code = code_lines(&lines);
        let mut edits = BTreeMap::new();

        for (index, line) in lines.iter().enumerate() {
            if code[index] {
                continue;
            }
            let mut replacements = Vec::new();
            for link in line::links(line) {
                let Some(landed) = link.resolve(&before, file) else {
                    continue;
                };
                let wanted = match moves.iter().find(|(from, _)| *from == landed.to) {
                    Some((_, to)) => to.clone(),
                    None => landed.to,
                };
                let lands = link.resolve(&after, lives_at).map(|now| now.to);
                if lands.as_deref() == Some(wanted.as_str()) {
                    continue;
                }
                if let Some(text) = rewritten(&after, lives_at, line, &link, &wanted) {
                    replacements.push(Replacement {
                        range: link.name.clone(),
                        text,
                    });
                }
            }
            if !replacements.is_empty() {
                edits.insert(index, replacements);
            }
        }

        if !edits.is_empty() {
            planned.push(FileEdits {
                file: file.clone(),
                lines: edits,
            });
        }
    }
    planned
}

/// Where `file` is once the moves are made.
fn where_it_lives<'a>(file: &'a str, moves: &'a [(String, String)]) -> &'a str {
    match moves.iter().find(|(from, _)| from == file) {
        Some((_, to)) => to,
        None => file,
    }
}

fn described(config: &AgendaConfig, moves: &[(String, String)], file: &FileEdits) -> Vec<LinkEdit> {
    let lines = config.source.read_lines(&file.file).unwrap_or_default();
    let mut described = Vec::new();
    for (&index, replacements) in &file.lines {
        let line = &lines[index];
        for link in line::links(line) {
            let Some(replacement) = replacements.iter().find(|r| r.range == link.name) else {
                continue;
            };
            let whole = &line[link.whole.clone()];
            let start = link.name.start - link.whole.start;
            let end = link.name.end - link.whole.start;
            described.push(LinkEdit {
                file: where_it_lives(&file.file, moves).to_string(),
                line: index + 1,
                from: whole.to_string(),
                to: format!("{}{}{}", &whole[..start], replacement.text, &whole[end..]),
            });
        }
    }
    described
}

/// `content` with the replacements made on their lines, and every other byte —
/// line endings, a missing last newline — as it was.
fn applied(content: &[u8], edits: &BTreeMap<usize, Vec<Replacement>>) -> Vec<u8> {
    let mut out = Vec::with_capacity(content.len());
    for (index, segment) in content.split(|byte| *byte == b'\n').enumerate() {
        if index > 0 {
            out.push(b'\n');
        }
        let Some(replacements) = edits.get(&index) else {
            out.extend_from_slice(segment);
            continue;
        };
        let (body, ending) = match segment.strip_suffix(b"\r") {
            Some(body) => (body, "\r"),
            None => (segment, ""),
        };
        let mut line = String::from_utf8_lossy(body).into_owned();
        for replacement in replacements.iter().rev() {
            line.replace_range(replacement.range.clone(), &replacement.text);
        }
        out.extend_from_slice(line.as_bytes());
        out.extend_from_slice(ending.as_bytes());
    }
    out
}

fn write_new(path: &Path, content: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(content)
}

/// A vault-relative path as the vault lists it: no `./`, no doubled `/`.
fn clean(path: &str) -> String {
    path.split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect::<Vec<_>>()
        .join("/")
}
