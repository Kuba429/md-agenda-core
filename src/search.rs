//! A literal text search over the vault.
//!
//! The one question this answers is "which lines contain exactly this text" —
//! for a client that needs a reverse lookup it has the literal for, such as
//! every `![[id:7]]` before the bullet wearing `@id(7)` is deleted. Core learns
//! nothing about what the text means. Lines inside fenced code are skipped: a
//! reference in a snippet is not one.

use once_cell::sync::Lazy;
use regex::Regex;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

use crate::config::AgendaConfig;
use crate::scan::scan;

static BULLET_LINK_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[\[id:([^\]]+)\]\]").unwrap());

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TextMatch {
    /// `path:line`, 1-based.
    pub address: String,
    /// The line as written.
    pub text: String,
}

/// Every non-code line containing `needle`, in vault order. An empty needle
/// matches nothing — it would match everything, which no caller means.
pub fn search_text(config: &AgendaConfig, needle: &str) -> Vec<TextMatch> {
    if needle.is_empty() {
        return Vec::new();
    }

    let Ok(needle_re) = regex::RegexBuilder::new(&regex::escape(needle))
        .size_limit(1 << 30)
        .build()
    else {
        return Vec::new();
    };
    let mut matches = Vec::new();
    for scanned in scan(&config.source, &needle_re) {
        let code = scanned.code_mask();
        for i in scanned.matching_lines(&needle_re) {
            if code[i] {
                continue;
            }
            matches.push(TextMatch {
                address: format!("{}:{}", scanned.file, i + 1),
                text: scanned.lines[i].clone(),
            });
        }
    }
    matches
}

/// For each of `uids`, every non-code line holding `[[id:<uid>]]` — a link or a
/// portal to it — in vault order: what `search_text` answers for each, in one pass
/// over the vault rather than one per id.
pub fn search_bullet_links(
    config: &AgendaConfig,
    uids: &HashSet<String>,
) -> HashMap<String, Vec<TextMatch>> {
    let mut found: HashMap<String, Vec<TextMatch>> = HashMap::new();
    if uids.is_empty() {
        return found;
    }
    for scanned in scan(&config.source, &BULLET_LINK_RE) {
        let code = scanned.code_mask();
        for i in scanned.matching_lines(&BULLET_LINK_RE) {
            if code[i] {
                continue;
            }
            let line = &scanned.lines[i];
            let mut seen = HashSet::new();
            for captures in BULLET_LINK_RE.captures_iter(line) {
                let uid = &captures[1];
                if !uids.contains(uid) || !seen.insert(uid.to_string()) {
                    continue;
                }
                found.entry(uid.to_string()).or_default().push(TextMatch {
                    address: format!("{}:{}", scanned.file, i + 1),
                    text: line.clone(),
                });
            }
        }
    }
    found
}
