//! How the vault's notes point at each other: every markdown link and
//! wikilink between files, and the tags each file carries.
//!
//! A link is read the way Obsidian reads one, because that is where most
//! vaults were written: `[label](path.md)` is relative to the file it is in,
//! `[[name]]` is a path from the vault root or, failing that, the shortest path
//! ending in that name. A portal (`![[id:7]]`) names a bullet, not a file, so
//! anything with a scheme — `https:`, `mailto:`, `id:` — is not a link here.

use crate::bullet::{BulletRef, bullet_path, bullet_text, is_node, parent_bullet_line, resolve as bullet_at};
use crate::bullet_search::{TrailStep, without_id};
use crate::code_block::code_lines;
use crate::config::AgendaConfig;
use crate::task::{TAG_RE, Task, body_end, compute_line_indent};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::Serialize;
use std::collections::BTreeSet;

static MARKDOWN_LINK_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"!?\[([^\]]*)\]\(\s*(<[^>]*>|[^)\s]+)(?:\s+"[^"]*")?\s*\)"#).unwrap()
});
static WIKILINK_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"!?\[\[([^\]]*)\]\]").unwrap());
static INLINE_CODE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"`[^`]*`").unwrap());
static SCHEME_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[a-zA-Z][a-zA-Z0-9+.-]*:").unwrap());

#[derive(Debug, Serialize, PartialEq)]
pub struct Note {
    pub path: String,
    pub tags: Vec<String>,
}

/// One file pointing at another. `to` is a vault-relative path; when nothing
/// is there (`resolved: false`) it is where the link *would* land, so two
/// notes linking to the same missing page name the same place.
#[derive(Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Link {
    pub from: String,
    pub to: String,
    pub resolved: bool,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct VaultLinks {
    pub notes: Vec<Note>,
    pub links: Vec<Link>,
}

/// A bullet in another file that links to the one asked about: the bullet with
/// its subtree, and the ancestors it sits under, outermost first.
#[derive(Debug, Serialize, PartialEq)]
pub struct Backlink {
    pub file: String,
    #[serde(flatten)]
    pub bullet: BulletRef,
    pub trail: Vec<TrailStep>,
}

enum Target<'a> {
    Markdown(&'a str),
    Wiki(&'a str),
}

pub fn vault_links(config: &AgendaConfig) -> VaultLinks {
    let files = config.source.list_files();
    let mut notes = Vec::new();
    let mut links = BTreeSet::new();

    for path in &files {
        let lines = config.source.read_lines(path).unwrap_or_default();
        let in_code = code_lines(&lines);
        let mut tags = BTreeSet::new();

        for (line, is_code) in lines.iter().zip(in_code) {
            if is_code {
                continue;
            }
            let prose = INLINE_CODE_RE.replace_all(line, " ");
            for target in targets(&prose) {
                if let Some(link) = resolve(config, &files, path, target)
                    && link.to != *path
                {
                    links.insert(link);
                }
            }
            tags.extend(line_tags(config, &prose));
        }

        notes.push(Note {
            path: path.clone(),
            tags: tags.into_iter().collect(),
        });
    }

    VaultLinks {
        notes,
        links: links.into_iter().collect(),
    }
}

/// Where one link, as written in `from`, lands — `[[name|alias]]` or
/// `[label](path)`. `None` for what is not a link to a file: a web address, a
/// portal, text that is not a link at all.
pub fn resolve_link(config: &AgendaConfig, from: &str, written: &str) -> Option<Link> {
    let files = config.source.list_files();
    let target = targets(written).into_iter().next()?;
    resolve(config, &files, from, target)
}

/// Every bullet outside `target` that links to it.
///
/// A bullet under one already answered is not answered again: it is in that
/// bullet's body, and drawing it twice would show one line as two references.
pub fn backlinks(config: &AgendaConfig, target: &str) -> Vec<Backlink> {
    let files = config.source.list_files();
    let mut found = Vec::new();

    for file in files.iter().filter(|file| *file != target) {
        let lines = config.source.read_lines(file).unwrap_or_default();
        let code = code_lines(&lines);
        let mut index = 0;
        while index < lines.len() {
            if !is_node(&lines, &code, index) {
                index += 1;
                continue;
            }
            let bullet = bullet_at(config, file, &lines, index);
            let prose = INLINE_CODE_RE.replace_all(&bullet.text, " ");
            let links_here = targets(&prose)
                .into_iter()
                .filter_map(|each| resolve(config, &files, file, each))
                .any(|link| link.to == target);
            if !links_here {
                index += 1;
                continue;
            }
            found.push(Backlink {
                file: file.clone(),
                trail: trail_of(config, &lines, &code, index),
                bullet,
            });
            index = body_end(&lines, index + 1, compute_line_indent(&lines[index]));
        }
    }
    found
}

fn trail_of(config: &AgendaConfig, lines: &[String], code: &[bool], index: usize) -> Vec<TrailStep> {
    let mut trail = Vec::new();
    let mut at = index;
    while let Some(parent) = parent_bullet_line(lines, code, at) {
        let line = &lines[parent];
        trail.push(TrailStep {
            text: without_id(&bullet_text(line)),
            uid: Task::from_string(config, line, "").uid,
            path: bullet_path(lines, parent),
        });
        at = parent;
    }
    trail.reverse();
    trail
}

fn targets(line: &str) -> Vec<Target<'_>> {
    let mut found = Vec::new();
    for captures in WIKILINK_RE.captures_iter(line) {
        if let Some(inner) = captures.get(1) {
            found.push(Target::Wiki(inner.as_str()));
        }
    }
    for captures in MARKDOWN_LINK_RE.captures_iter(line) {
        if let Some(target) = captures.get(2) {
            found.push(Target::Markdown(target.as_str()));
        }
    }
    found
}

/// The tags written on a line, outside its links — a link's `#heading` is an
/// anchor, not a tag — and never a state, which is what a task *is* rather than
/// what it is about.
fn line_tags(config: &AgendaConfig, prose: &str) -> Vec<String> {
    let without_wikilinks = WIKILINK_RE.replace_all(prose, " ");
    let without_links = MARKDOWN_LINK_RE.replace_all(&without_wikilinks, "$1");
    TAG_RE
        .find_iter(&without_links)
        .map(|m| m.as_str()[1..].to_string())
        .filter(|tag| !config.is_valid_state(tag))
        .collect()
}

fn resolve(config: &AgendaConfig, files: &[String], from: &str, target: Target) -> Option<Link> {
    let to = match target {
        Target::Wiki(inner) => resolve_wikilink(config, files, from, inner)?,
        Target::Markdown(raw) => resolve_markdown(config, files, from, raw)?,
    };
    let resolved = exists(config, files, &to);
    Some(Link {
        from: from.to_string(),
        to,
        resolved,
    })
}

fn resolve_wikilink(
    config: &AgendaConfig,
    files: &[String],
    from: &str,
    inner: &str,
) -> Option<String> {
    let name = inner.split(['|', '#']).next().unwrap_or("").trim();
    if name.is_empty() || SCHEME_RE.is_match(name) {
        return None;
    }
    let name = with_note_extension(name.trim_start_matches('/'));

    let from_root = normalize("", &name)?;
    if exists(config, files, &from_root) {
        return Some(from_root);
    }
    if let Some(beside) = normalize(parent_dir(from), &name)
        && exists(config, files, &beside)
    {
        return Some(beside);
    }
    let suffix = format!("/{name}");
    let shortest = files
        .iter()
        .filter(|file| file.ends_with(&suffix))
        .min_by_key(|file| (file.len(), file.as_str()));
    match shortest {
        Some(file) => Some(file.clone()),
        None => Some(from_root),
    }
}

fn resolve_markdown(
    config: &AgendaConfig,
    files: &[String],
    from: &str,
    raw: &str,
) -> Option<String> {
    let unbracketed = raw.trim_start_matches('<').trim_end_matches('>');
    if SCHEME_RE.is_match(unbracketed) {
        return None;
    }
    let path = unbracketed.split(['#', '?']).next().unwrap_or("");
    if path.is_empty() {
        return None;
    }
    let decoded = percent_decode(path);

    let base = match decoded.strip_prefix('/') {
        Some(_) => "",
        None => parent_dir(from),
    };
    let exact = normalize(base, decoded.trim_start_matches('/'))?;
    if exists(config, files, &exact) || has_extension(&exact) {
        return Some(exact);
    }
    Some(with_note_extension(&exact))
}

fn exists(config: &AgendaConfig, files: &[String], path: &str) -> bool {
    files.iter().any(|file| file == path) || config.source.contains(path)
}

fn parent_dir(path: &str) -> &str {
    match path.rfind('/') {
        Some(index) => &path[..index],
        None => "",
    }
}

fn has_extension(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.contains('.')
}

fn with_note_extension(name: &str) -> String {
    match has_extension(name) {
        true => name.to_string(),
        false => format!("{name}.md"),
    }
}

/// `base` joined with `relative`, with `.` and `..` walked out. `None` when the
/// walk leaves the vault — a link out of it names nothing this vault holds.
fn normalize(base: &str, relative: &str) -> Option<String> {
    let mut parts: Vec<&str> = base.split('/').filter(|p| !p.is_empty()).collect();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    match parts.is_empty() {
        true => None,
        false => Some(parts.join("/")),
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = match bytes[i] == b'%' && i + 2 < bytes.len() {
            true => hex_value(bytes[i + 1]).zip(hex_value(bytes[i + 2])),
            false => None,
        };
        match escaped {
            Some((high, low)) => {
                out.push(high * 16 + low);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_value(digit: u8) -> Option<u8> {
    char::from(digit).to_digit(16).and_then(|value| u8::try_from(value).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_walks_dots_and_refuses_leaving_the_vault() {
        assert_eq!(normalize("notes", "../index.md"), Some("index.md".to_string()));
        assert_eq!(normalize("a/b", "./c.md"), Some("a/b/c.md".to_string()));
        assert_eq!(normalize("", "../outside.md"), None);
    }

    #[test]
    fn percent_escapes_are_decoded() {
        assert_eq!(percent_decode("My%20Note.md"), "My Note.md");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("50%zz.md"), "50%zz.md");
    }

    #[test]
    fn a_link_anchor_is_not_a_tag_and_a_state_is_not_one_either() {
        let config = AgendaConfig::new(std::path::PathBuf::from("."));
        let tags = line_tags(&config, "- [x](a.md#part) [[b#head]] #TODO #real");

        assert_eq!(tags, vec!["real"]);
    }
}
