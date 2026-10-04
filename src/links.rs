//! How the vault's notes point at each other: every markdown link and
//! wikilink between files, and the tags each file carries.
//!
//! A link is read the way Obsidian reads one, because that is where most
//! vaults were written: `[label](path.md)` is relative to the file it is in,
//! `[[name]]` is a path from the vault root or, failing that, the shortest path
//! ending in that name. A portal (`![[id:7]]`) names a bullet, not a file, so
//! anything with a scheme — `https:`, `mailto:`, `id:` — is not a link here.

use crate::bullet::{
    BulletRef, bullet_line_by_uid, bullet_path, bullet_text, is_node, parent_bullet_line,
    resolve as bullet_at,
};
use crate::bullet_search::{TrailStep, without_id};
use crate::code_block::code_lines;
use crate::config::AgendaConfig;
use crate::search::{TextMatch, search_bullet_links};
use crate::task::{TAG_RE, Task, body_end, compute_line_indent};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::Serialize;
use std::collections::BTreeSet;
use std::ops::Range;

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

/// A bullet pointing at the file or bullet asked about: the bullet with its
/// subtree, and the ancestors it sits under, outermost first. `portal` when
/// the bullet is nothing but an embed of the bullet asked about.
#[derive(Debug, Serialize, PartialEq)]
pub struct Backlink {
    pub file: String,
    #[serde(flatten)]
    pub bullet: BulletRef,
    pub trail: Vec<TrailStep>,
    pub portal: bool,
}

#[derive(Clone, Copy)]
enum Target<'a> {
    Markdown(&'a str),
    Wiki(&'a str),
}

/// What a link is resolved against: the vault's notes, and whether a path
/// holds a file. A move is asked about before it happens, so a lookup can also
/// answer for the vault as it will be once each `from` is at its `to`.
pub(crate) struct Lookup<'a> {
    config: &'a AgendaConfig,
    files: Vec<String>,
    moved: &'a [(String, String)],
}

impl<'a> Lookup<'a> {
    pub(crate) fn of(config: &'a AgendaConfig) -> Self {
        Lookup {
            config,
            files: config.source.list_files(),
            moved: &[],
        }
    }

    pub(crate) fn after_moves(config: &'a AgendaConfig, moved: &'a [(String, String)]) -> Self {
        let mut files: Vec<String> = config
            .source
            .list_files()
            .into_iter()
            .filter(|file| !moved.iter().any(|(from, _)| from == file))
            .collect();
        files.extend(
            moved
                .iter()
                .filter(|(_, to)| to.ends_with(".md"))
                .map(|(_, to)| to.clone()),
        );
        files.sort();
        Lookup {
            config,
            files,
            moved,
        }
    }

    pub(crate) fn files(&self) -> &[String] {
        &self.files
    }

    fn exists(&self, path: &str) -> bool {
        if self.moved.iter().any(|(_, to)| to == path) {
            return true;
        }
        if self.moved.iter().any(|(from, _)| from == path) {
            return false;
        }
        self.files.iter().any(|file| file == path) || self.config.source.contains(path)
    }
}

pub fn vault_links(config: &AgendaConfig) -> VaultLinks {
    let lookup = Lookup::of(config);
    let mut notes = Vec::new();
    let mut links = BTreeSet::new();

    for path in lookup.files() {
        let lines = config.source.read_lines(path).unwrap_or_default();
        let in_code = code_lines(&lines);
        let mut tags = BTreeSet::new();

        for (line, is_code) in lines.iter().zip(in_code) {
            if is_code {
                continue;
            }
            let prose = INLINE_CODE_RE.replace_all(line, " ");
            for target in targets(&prose) {
                if let Some(link) = resolve(&lookup, path, target)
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
    let target = targets(written).into_iter().next()?;
    resolve(&Lookup::of(config), from, target)
}

/// Every bullet outside `target` that links to it.
pub fn backlinks(config: &AgendaConfig, target: &str) -> Vec<Backlink> {
    let lookup = Lookup::of(config);
    let files: Vec<&String> = lookup
        .files()
        .iter()
        .filter(|file| *file != target)
        .collect();
    referring_bullets(config, &files, |file, _, prose| {
        targets(prose)
            .into_iter()
            .filter_map(|each| resolve(&lookup, file, each))
            .any(|link| link.to == target)
    })
}

/// Every bullet outside bullet `uid`'s own subtree whose text holds
/// `[[id:uid]]` — a link, the older inline `![[id:uid]]`, or a portal.
pub fn bullet_backlinks(config: &AgendaConfig, uid: &str) -> Vec<Backlink> {
    let needle = format!("[[id:{uid}]]");
    let portal = format!("!{needle}");
    let source = bullet_line_by_uid(config, uid).and_then(|(file, index)| {
        let lines = config.source.read_lines(&file)?;
        let end = body_end(&lines, index + 1, compute_line_indent(&lines[index]));
        Some((file, index..end))
    });
    let files = config.source.list_files();
    let files: Vec<&String> = files.iter().collect();

    let mut found = referring_bullets(config, &files, |file, index, prose| {
        let inside_source = source
            .as_ref()
            .is_some_and(|(at, lines)| at == file && lines.contains(&index));
        !inside_source && prose.contains(&needle)
    });
    for each in &mut found {
        each.portal = each.bullet.text.trim() == portal;
    }
    found
}

/// The bullets in `files` that `refers` answers yes for, asked with the file,
/// the line and the bullet's own text outside inline code.
///
/// A bullet under one already answered is not answered again: it is in that
/// bullet's body, and drawing it twice would show one line as two references.
fn referring_bullets(
    config: &AgendaConfig,
    files: &[&String],
    refers: impl Fn(&str, usize, &str) -> bool,
) -> Vec<Backlink> {
    let mut found = Vec::new();
    for file in files {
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
            if !refers(file, index, &prose) {
                index += 1;
                continue;
            }
            found.push(Backlink {
                file: file.to_string(),
                trail: trail_of(config, &lines, &code, index),
                bullet,
                portal: false,
            });
            index = body_end(&lines, index + 1, compute_line_indent(&lines[index]));
        }
    }
    found
}

/// One file linking to the file asked about, and the bullets in it that do —
/// none when the link is in prose.
#[derive(Debug, Serialize, PartialEq)]
pub struct LinkingFile {
    pub file: String,
    pub bullets: Vec<Backlink>,
}

/// A bullet in the file asked about that other files show, and every line
/// elsewhere that does: a portal (`![[id:7]]`) or a reference inside a sentence.
#[derive(Debug, Serialize, PartialEq)]
pub struct ReferencedBullet {
    pub uid: String,
    pub text: String,
    pub references: Vec<TextMatch>,
}

/// Everything elsewhere in the vault that points into `path`: what deleting it
/// would break.
#[derive(Debug, Serialize, PartialEq)]
pub struct FileReferences {
    pub path: String,
    pub files: Vec<LinkingFile>,
    pub portals: Vec<ReferencedBullet>,
}

pub fn file_references(config: &AgendaConfig, path: &str) -> FileReferences {
    let mut bullets = backlinks(config, path);
    let files = vault_links(config)
        .links
        .into_iter()
        .filter(|link| link.to == path)
        .map(|link| LinkingFile {
            bullets: bullets.extract_if(.., |b| b.file == link.from).collect(),
            file: link.from,
        })
        .collect();

    let lines = config.source.read_lines(path).unwrap_or_default();
    let code = code_lines(&lines);
    let identified: Vec<(usize, String)> = (0..lines.len())
        .filter(|&index| is_node(&lines, &code, index))
        .filter_map(|index| Some((index, Task::from_string(config, &lines[index], "").uid?)))
        .collect();
    let uids = identified.iter().map(|(_, uid)| uid.clone()).collect();
    let referring = search_bullet_links(config, &uids);
    let own = format!("{path}:");
    let portals = identified
        .into_iter()
        .filter_map(|(index, uid)| {
            let references: Vec<TextMatch> = referring
                .get(&uid)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|found| !found.address.starts_with(&own))
                .collect();
            match references.is_empty() {
                true => None,
                false => Some(ReferencedBullet {
                    uid,
                    text: without_id(&bullet_text(&lines[index])),
                    references,
                }),
            }
        })
        .collect();

    FileReferences {
        path: path.to_string(),
        files,
        portals,
    }
}

/// One link as written on a line. `name` is the part naming the file — a
/// wikilink's name before any `|alias` or `#heading`, a markdown link's
/// destination — and `whole` the link itself, both byte ranges into the line.
pub(crate) struct WrittenLink<'a> {
    pub(crate) whole: Range<usize>,
    pub(crate) name: Range<usize>,
    target: Target<'a>,
}

impl WrittenLink<'_> {
    pub(crate) fn resolve(&self, lookup: &Lookup, from: &str) -> Option<Link> {
        resolve(lookup, from, self.target)
    }
}

/// Every link on a line of prose, with where it sits. Inline code is not
/// prose: it is blanked out before reading, byte for byte, so the ranges still
/// index the line as written.
pub(crate) fn written_links(line: &str) -> Vec<WrittenLink<'_>> {
    let mut prose = line.to_string();
    for code in INLINE_CODE_RE.find_iter(line) {
        prose.replace_range(code.range(), &" ".repeat(code.len()));
    }

    let mut found: Vec<WrittenLink> = Vec::new();
    for captures in WIKILINK_RE.captures_iter(&prose) {
        let (Some(whole), Some(inner)) = (captures.get(0), captures.get(1)) else {
            continue;
        };
        let written = &line[inner.range()];
        let before_suffix = written.split(['|', '#']).next().unwrap_or("");
        let leading = before_suffix.len() - before_suffix.trim_start().len();
        let start = inner.start() + leading;
        found.push(WrittenLink {
            whole: whole.range(),
            name: start..start + before_suffix.trim().len(),
            target: Target::Wiki(written),
        });
    }
    for captures in MARKDOWN_LINK_RE.captures_iter(&prose) {
        let (Some(whole), Some(destination)) = (captures.get(0), captures.get(2)) else {
            continue;
        };
        let overlaps_a_wikilink = found
            .iter()
            .any(|wiki| wiki.whole.start < whole.end() && whole.start() < wiki.whole.end);
        if overlaps_a_wikilink {
            continue;
        }
        found.push(WrittenLink {
            whole: whole.range(),
            name: destination.range(),
            target: Target::Markdown(&line[destination.range()]),
        });
    }
    found.sort_by_key(|link| link.whole.start);
    found
}

/// How `link`'s name should read, written in `from` in the vault `lookup`
/// describes, to land on `target` — in the link's own style: the shortest
/// wikilink name that still lands there, a markdown path relative to `from`
/// (or to the root, if it was), `.md` left off if it was. `None` when no way
/// of writing it lands there.
pub(crate) fn rewritten(
    lookup: &Lookup,
    from: &str,
    line: &str,
    link: &WrittenLink,
    target: &str,
) -> Option<String> {
    let written = &line[link.name.clone()];
    match link.target {
        Target::Wiki(_) => {
            let alias_and_heading = &line[link.name.end..link.whole.end - "]]".len()];
            wiki_name_for(lookup, from, written, alias_and_heading, target)
        }
        Target::Markdown(_) => markdown_destination_for(lookup, from, written, target),
    }
}

fn wiki_name_for(
    lookup: &Lookup,
    from: &str,
    written: &str,
    suffix: &str,
    target: &str,
) -> Option<String> {
    let keeps_extension = has_extension(written.trim_start_matches('/'));
    let parts: Vec<&str> = target.split('/').collect();
    for taken in 1..=parts.len() {
        let path = parts[parts.len() - taken..].join("/");
        let mut forms = Vec::new();
        if !keeps_extension && let Some(bare) = path.strip_suffix(".md") {
            forms.push(bare.to_string());
        }
        forms.push(path);
        for name in forms {
            let lands = resolve_wikilink(lookup, from, &format!("{name}{suffix}"));
            if lands.as_deref() == Some(target) {
                return Some(name);
            }
        }
    }
    None
}

fn markdown_destination_for(
    lookup: &Lookup,
    from: &str,
    written: &str,
    target: &str,
) -> Option<String> {
    let bracketed = written.starts_with('<');
    let inner = written.trim_start_matches('<').trim_end_matches('>');
    let path_end = inner.find(['#', '?']).unwrap_or(inner.len());
    let (path, anchor) = inner.split_at(path_end);

    let located = match path.starts_with('/') {
        true => format!("/{target}"),
        false => relative_path(parent_dir(from), target),
    };
    let mut forms = Vec::new();
    if !has_extension(path)
        && let Some(bare) = located.strip_suffix(".md")
    {
        forms.push(bare.to_string());
    }
    forms.push(located);

    for form in forms {
        let destination = match bracketed {
            true => format!("<{form}{anchor}>"),
            false => format!("{}{anchor}", percent_encode(&form)),
        };
        if resolve_markdown(lookup, from, &destination).as_deref() == Some(target) {
            return Some(destination);
        }
    }
    None
}

/// `target` as written from a file in `base`, both vault-relative.
fn relative_path(base: &str, target: &str) -> String {
    let base: Vec<&str> = base.split('/').filter(|p| !p.is_empty()).collect();
    let target: Vec<&str> = target.split('/').collect();
    let shared = base.iter().zip(&target).take_while(|(a, b)| a == b).count();
    let mut parts = vec![".."; base.len() - shared];
    parts.extend(&target[shared..]);
    parts.join("/")
}

/// What a markdown destination cannot hold bare: a space or a parenthesis ends
/// it, and a `%` would be read as an escape.
fn percent_encode(path: &str) -> String {
    path.replace('%', "%25")
        .replace(' ', "%20")
        .replace('(', "%28")
        .replace(')', "%29")
}

fn trail_of(
    config: &AgendaConfig,
    lines: &[String],
    code: &[bool],
    index: usize,
) -> Vec<TrailStep> {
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

fn resolve(lookup: &Lookup, from: &str, target: Target) -> Option<Link> {
    let to = match target {
        Target::Wiki(inner) => resolve_wikilink(lookup, from, inner)?,
        Target::Markdown(raw) => resolve_markdown(lookup, from, raw)?,
    };
    let resolved = lookup.exists(&to);
    Some(Link {
        from: from.to_string(),
        to,
        resolved,
    })
}

fn resolve_wikilink(lookup: &Lookup, from: &str, inner: &str) -> Option<String> {
    let name = inner.split(['|', '#']).next().unwrap_or("").trim();
    if name.is_empty() || SCHEME_RE.is_match(name) {
        return None;
    }
    let name = with_note_extension(name.trim_start_matches('/'));

    let from_root = normalize("", &name)?;
    if lookup.exists(&from_root) {
        return Some(from_root);
    }
    if let Some(beside) = normalize(parent_dir(from), &name)
        && lookup.exists(&beside)
    {
        return Some(beside);
    }
    let suffix = format!("/{name}");
    let shortest = lookup
        .files
        .iter()
        .filter(|file| file.ends_with(&suffix))
        .min_by_key(|file| (file.len(), file.as_str()));
    match shortest {
        Some(file) => Some(file.clone()),
        None => Some(from_root),
    }
}

fn resolve_markdown(lookup: &Lookup, from: &str, raw: &str) -> Option<String> {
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
    if lookup.exists(&exact) || has_extension(&exact) {
        return Some(exact);
    }
    Some(with_note_extension(&exact))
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
    char::from(digit)
        .to_digit(16)
        .and_then(|value| u8::try_from(value).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_walks_dots_and_refuses_leaving_the_vault() {
        assert_eq!(
            normalize("notes", "../index.md"),
            Some("index.md".to_string())
        );
        assert_eq!(normalize("a/b", "./c.md"), Some("a/b/c.md".to_string()));
        assert_eq!(normalize("", "../outside.md"), None);
    }

    #[test]
    fn a_relative_path_climbs_only_out_of_what_is_not_shared() {
        assert_eq!(relative_path("", "notes/a.md"), "notes/a.md");
        assert_eq!(relative_path("notes", "notes/a.md"), "a.md");
        assert_eq!(
            relative_path("notes/deep", "archive/a.md"),
            "../../archive/a.md"
        );
    }

    #[test]
    fn a_written_path_escapes_what_would_end_or_decode_it() {
        let path = "My Notes (old) 100%.md";
        assert_eq!(percent_encode(path), "My%20Notes%20%28old%29%20100%25.md");
        assert_eq!(percent_decode(&percent_encode(path)), path);
    }

    #[test]
    fn inline_code_hides_a_link_but_keeps_the_offsets_of_the_rest() {
        let line = "`[[a]]` then [[b|x]] and [c](c.md#h)";
        let spans: Vec<&str> = written_links(line)
            .iter()
            .map(|link| &line[link.name.clone()])
            .collect();
        assert_eq!(spans, vec!["b", "c.md#h"]);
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
