//! How the vault's notes point at each other: every markdown link and
//! wikilink between files, and the tags each file carries.
//!
//! A link is read the way Obsidian reads one, because that is where most
//! vaults were written: `[label](path.md)` is relative to the file it is in,
//! `[[name]]` is a path from the vault root or, failing that, the shortest path
//! ending in that name. A portal (`![[id:7]]`) names a bullet, not a file, so
//! anything with a scheme — `https:`, `mailto:`, `id:` — is not a link here.

use crate::bullet::{BulletRef, own_text, resolve as bullet_at};
use crate::bullet_search::{TrailStep, trail_of, without_id};
use crate::code_block::code_lines;
use crate::config::AgendaConfig;
use crate::index::bullet_wearing;
use crate::line::{self, Target, WrittenLink, prose};
use crate::outline::Outline;
use crate::scan::scan_every;
use crate::search::{TextMatch, search_bullet_links};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet};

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

/// What a link is resolved against: the vault's notes, and whether a path
/// holds a file. A move is asked about before it happens, so a lookup can also
/// answer for the vault as it will be once each `from` is at its `to`.
///
/// Built once and asked per link, so every question is a hash lookup: a scan of
/// the file list per link made `links` quadratic in the vault's size.
pub(crate) struct Lookup<'a> {
    config: &'a AgendaConfig,
    files: Vec<String>,
    listed: HashSet<String>,
    /// File name → every path ending in it, shortest first, then by name: the
    /// order `[[name]]` picks its match in.
    by_name: HashMap<String, Vec<String>>,
    moved_from: HashSet<&'a str>,
    moved_to: HashSet<&'a str>,
}

impl<'a> Lookup<'a> {
    pub(crate) fn of(config: &'a AgendaConfig) -> Self {
        Lookup::over(config, config.source.list_files(), &[])
    }

    pub(crate) fn after_moves(config: &'a AgendaConfig, moved: &'a [(String, String)]) -> Self {
        let moved_from: HashSet<&str> = moved.iter().map(|(from, _)| from.as_str()).collect();
        let mut files: Vec<String> = config
            .source
            .list_files()
            .into_iter()
            .filter(|file| !moved_from.contains(file.as_str()))
            .collect();
        files.extend(
            moved
                .iter()
                .filter(|(_, to)| to.ends_with(".md"))
                .map(|(_, to)| to.clone()),
        );
        files.sort();
        Lookup::over(config, files, moved)
    }

    fn over(config: &'a AgendaConfig, files: Vec<String>, moved: &'a [(String, String)]) -> Self {
        let mut by_name: HashMap<String, Vec<String>> = HashMap::new();
        for file in &files {
            let name = file.rsplit('/').next().unwrap_or(file);
            by_name
                .entry(name.to_string())
                .or_default()
                .push(file.clone());
        }
        for paths in by_name.values_mut() {
            paths.sort_by(|a, b| (a.len(), a).cmp(&(b.len(), b)));
        }
        Lookup {
            config,
            listed: files.iter().cloned().collect(),
            files,
            by_name,
            moved_from: moved.iter().map(|(from, _)| from.as_str()).collect(),
            moved_to: moved.iter().map(|(_, to)| to.as_str()).collect(),
        }
    }

    pub(crate) fn files(&self) -> &[String] {
        &self.files
    }

    fn exists(&self, path: &str) -> bool {
        if self.moved_to.contains(path) {
            return true;
        }
        if self.moved_from.contains(path) {
            return false;
        }
        self.listed.contains(path) || self.config.source.contains(path)
    }

    /// The shortest listed path ending in `/name`, ties broken by the path.
    fn shortest_ending_in(&self, name: &str) -> Option<&String> {
        let file_name = name.rsplit('/').next().unwrap_or(name);
        let suffix = format!("/{name}");
        self.by_name
            .get(file_name)?
            .iter()
            .find(|file| file.ends_with(&suffix))
    }
}

pub fn vault_links(config: &AgendaConfig) -> VaultLinks {
    let lookup = Lookup::of(config);
    let mut notes = Vec::new();
    let mut links = BTreeSet::new();

    for scanned in scan_every(&config.source) {
        let path = &scanned.file;
        let in_code = scanned.code_mask();
        let lines = scanned.lines;
        let mut tags = BTreeSet::new();

        for (line, is_code) in lines.iter().zip(in_code) {
            if is_code {
                continue;
            }
            let prose = prose(line);
            for target in line::targets(&prose) {
                if let Some(link) = resolve(&lookup, path, target)
                    && link.to != *path
                {
                    links.insert(link);
                }
            }
            tags.extend(line_tags(&prose));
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
    let target = line::targets(written).into_iter().next()?;
    resolve(&Lookup::of(config), from, target)
}

/// Every bullet outside `target` that links to it.
pub fn backlinks(config: &AgendaConfig, target: &str) -> Vec<Backlink> {
    let lookup = Lookup::of(config);
    referring_bullets(
        config,
        |file| file != target,
        |file, _, prose| lands_on(&lookup, file, prose, target),
    )
}

/// Every bullet outside bullet `uid`'s own subtree whose text holds
/// `[[id:uid]]` — a link, the older inline `![[id:uid]]`, or a portal.
pub fn bullet_backlinks(config: &AgendaConfig, uid: &str) -> Vec<Backlink> {
    let needle = format!("[[id:{uid}]]");
    let portal = format!("!{needle}");
    let source = bullet_wearing(config, uid).and_then(|(file, index)| {
        let lines = config.source.read_lines(&file)?;
        Some((file, index..Outline::of(&lines).end(index)))
    });
    let mut found = referring_bullets(
        config,
        |_| true,
        |file, index, prose| {
            let inside_source = source
                .as_ref()
                .is_some_and(|(at, lines)| at == file && lines.contains(&index));
            !inside_source && prose.contains(&needle)
        },
    );
    for each in &mut found {
        each.portal = each.bullet.text.trim() == portal;
    }
    found
}

/// The bullets in `files` that `refers` answers yes for, asked with the file,
/// the line and the bullet's own text outside inline code.
fn referring_bullets(
    config: &AgendaConfig,
    wanted: impl Fn(&str) -> bool,
    refers: impl Fn(&str, usize, &str) -> bool,
) -> Vec<Backlink> {
    scan_every(&config.source)
        .into_iter()
        .filter(|scanned| wanted(&scanned.file))
        .flat_map(|scanned| referring_bullets_in(config, &scanned.file, &scanned.lines, &refers))
        .collect()
}

/// `referring_bullets` for one file's lines.
///
/// A bullet under one already answered is not answered again: it is in that
/// bullet's body, and drawing it twice would show one line as two references.
fn referring_bullets_in(
    config: &AgendaConfig,
    file: &str,
    lines: &[String],
    refers: impl Fn(&str, usize, &str) -> bool,
) -> Vec<Backlink> {
    let mut found = Vec::new();
    let outline = Outline::of(lines);
    let mut index = 0;
    while index < lines.len() {
        if !outline.is_bullet(index) {
            index += 1;
            continue;
        }
        let prose = prose(&own_text(&outline, lines, index));
        if !refers(file, index, &prose) {
            index += 1;
            continue;
        }
        found.push(Backlink {
            file: file.to_string(),
            trail: trail_of(&outline, lines, index),
            bullet: bullet_at(config, file, lines, &outline, index),
            portal: false,
        });
        index = outline.end(index);
    }
    found
}

/// Whether any line of `file` outside code links to `target` — what `links`
/// would list as a pair.
fn links_to(lookup: &Lookup, file: &str, lines: &[String], target: &str) -> bool {
    lines
        .iter()
        .zip(code_lines(lines))
        .filter(|(_, is_code)| !is_code)
        .any(|(line, _)| lands_on(lookup, file, &prose(line), target))
}

/// Whether a link in `prose`, written in `file`, lands on `target`.
fn lands_on(lookup: &Lookup, file: &str, prose: &str, target: &str) -> bool {
    line::targets(prose)
        .into_iter()
        .filter_map(|each| resolve(lookup, file, each))
        .any(|link| link.to == target)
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
    let lookup = Lookup::of(config);
    let refers = |file: &str, _: usize, prose: &str| lands_on(&lookup, file, prose, path);
    let files = scan_every(&config.source)
        .into_iter()
        .filter(|scanned| scanned.file != path)
        .filter(|scanned| links_to(&lookup, &scanned.file, &scanned.lines, path))
        .map(|scanned| LinkingFile {
            bullets: referring_bullets_in(config, &scanned.file, &scanned.lines, refers),
            file: scanned.file,
        })
        .collect();

    let lines = config.source.read_lines(path).unwrap_or_default();
    let outline = Outline::of(&lines);
    let identified: Vec<(usize, String)> = (0..lines.len())
        .filter(|&index| outline.is_bullet(index))
        .filter_map(|index| Some((index, line::uid(&lines[index]).map(String::from)?)))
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
                    text: without_id(&line::bullet_text(&lines[index])),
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

impl WrittenLink<'_> {
    pub(crate) fn resolve(&self, lookup: &Lookup, from: &str) -> Option<Link> {
        resolve(lookup, from, self.target)
    }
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

/// The tags written on a line, outside its links — a link's `#heading` is an
/// anchor, not a tag. A task's state is a word, not a tag, so it is never among them.
fn line_tags(prose: &str) -> Vec<String> {
    line::tags(prose)
        .into_iter()
        .map(|written| written.name.to_string())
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
    match lookup.shortest_ending_in(&name) {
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
    fn percent_escapes_are_decoded() {
        assert_eq!(percent_decode("My%20Note.md"), "My Note.md");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("50%zz.md"), "50%zz.md");
    }

    #[test]
    fn a_link_anchor_is_not_a_tag_and_a_state_is_not_one_either() {
        let tags = line_tags("- TODO [x](a.md#part) [[b#head]] #real");

        assert_eq!(tags, vec!["real"]);
    }
}
