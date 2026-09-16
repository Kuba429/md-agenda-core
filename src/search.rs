//! A literal text search over the vault.
//!
//! The one question this answers is "which lines contain exactly this text" —
//! for a client that needs a reverse lookup it has the literal for, such as
//! every `![[id:7]]` before the bullet wearing `@id(7)` is deleted. Core learns
//! nothing about what the text means. Lines inside fenced code are skipped: a
//! reference in a snippet is not one.

use serde::Serialize;

use crate::code_block::code_lines;
use crate::config::AgendaConfig;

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

    let mut matches = Vec::new();
    for filename in config.source.list_files() {
        let Some(lines) = config.source.read_lines(&filename) else {
            continue;
        };
        let code = code_lines(&lines);
        for (i, line) in lines.iter().enumerate() {
            if code[i] || !line.contains(needle) {
                continue;
            }
            matches.push(TextMatch {
                address: format!("{}:{}", filename, i + 1),
                text: line.clone(),
            });
        }
    }
    matches
}
