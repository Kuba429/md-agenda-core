use std::error::Error;

use rayon::prelude::*;
use regex::Regex;

use crate::config::AgendaConfig;
use crate::line::{lead_word, tags};
use crate::scan::{scan, scan_files};

pub const TASK_STATES: &[&str] = &[
    "TODO",
    "IN_PROGRESS",
    "DONE",
    "NEXT",
    "WAIT",
    "DELEGATED",
    "LATER",
    "CANCELLED",
    "ARCHIVED",
];

/// Where a task line was found: a vault-relative path and a 1-based line number.
///
/// The grep used to answer with `"file:line:content"` text that its only caller
/// split back apart, which is a round trip through a format nothing outside this
/// process ever saw — and one a path containing a `:` cannot survive.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TaskAddress {
    pub file: String,
    pub line: usize,
}

impl TaskAddress {
    /// The `path:line` id this address is handed out as.
    pub fn id(&self) -> String {
        format!("{}:{}", self.file, self.line)
    }
}

/// What a matched line must satisfy, beyond the pattern itself, to be kept.
/// Callers describe the intention; `grep_task_lines` owns the mechanics.
pub enum LineCheck {
    /// The pattern alone is exact — keep every match.
    PatternOnly,
    /// Keep only lines carrying a state (i.e. actual task lines).
    /// Used when the pattern can also match non-task lines (properties, unions).
    TaskLine,
    /// Keep only task lines carrying at least one of the tags. The pattern is the
    /// tags alone, so it also matches a plain bullet wearing one.
    TaggedTaskLine { tags: Vec<String> },
}

fn line_tag_names(line: &str) -> Vec<&str> {
    tags(line).into_iter().map(|written| written.name).collect()
}

fn line_has_any_state(states: &[String], line: &str) -> bool {
    lead_word(line).is_some_and(|word| states.iter().any(|state| state == word.name))
}

fn line_check_passes(check: &LineCheck, line: &str, states: &[String]) -> bool {
    match check {
        LineCheck::PatternOnly => true,
        LineCheck::TaskLine => line_has_any_state(states, line),
        LineCheck::TaggedTaskLine { tags } => {
            let has_tag = line_tag_names(line)
                .iter()
                .any(|name| tags.iter().any(|tag| tag == name));

            has_tag && line_has_any_state(states, line)
        }
    }
}

/// The task lines a pattern finds, as addresses.
///
/// The scan reads each file once and keeps those the pattern matches; here the
/// matching lines inside a fenced code block are dropped (a snippet showing a
/// task, not a task) and the line check applied.
///
/// The pattern is only a *superset prefilter*: correctness
/// lives in `filter_tasks`, which is pure and runs on whatever this returns. A
/// prefilter that returns too much is slow; one that returns too little is wrong.
fn grep_task_lines(
    config: &AgendaConfig,
    pattern: &str,
    check: &LineCheck,
    files: &Option<Vec<String>>,
) -> Result<Vec<TaskAddress>, Box<dyn Error>> {
    let regex = Regex::new(pattern)?;
    let scanned = match files {
        Some(files) => scan_files(&config.source, files, &regex),
        None => scan(&config.source, &regex),
    };
    let mut kept: Vec<TaskAddress> = scanned
        .par_iter()
        .flat_map_iter(|scanned| {
            let code = scanned.code_mask();
            scanned
                .matching_lines(&regex)
                .into_iter()
                .filter(|&index| !code[index])
                .filter(|&index| line_check_passes(check, &scanned.lines[index], &config.states))
                .map(|index| TaskAddress {
                    file: scanned.file.clone(),
                    line: index + 1,
                })
                .collect::<Vec<_>>()
        })
        .collect();
    kept.sort();
    Ok(kept)
}

/// What to read off the vault: a prefilter pattern and what a match still has to satisfy.
///
/// The two halves of one answer, made together by whoever chose the pattern (`query.rs`);
/// this module only runs them and knows nothing of queries.
///
/// Remember what the answer is for: a **superset**. The query re-checks every task
/// precisely, so returning too much is slow and returning too little is wrong.
pub struct TaskLines {
    pub pattern: String,
    pub check: LineCheck,
    /// Read only these files (those that are in the vault); `None` reads them all.
    pub files: Option<Vec<String>>,
}

/// Every task line `lines` reaches.
pub fn tasks_grep(
    config: &AgendaConfig,
    lines: &TaskLines,
) -> Result<Vec<TaskAddress>, Box<dyn Error>> {
    grep_task_lines(config, &lines.pattern, &lines.check, &lines.files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_task_state_next() {
        let config = AgendaConfig::new(PathBuf::from("."));
        assert_eq!(config.state_next("TODO"), "IN_PROGRESS");
        assert_eq!(config.state_next("IN_PROGRESS"), "DONE");
        assert_eq!(config.state_next("DONE"), "NEXT");
        assert_eq!(config.state_next("NEXT"), "WAIT");
        assert_eq!(config.state_next("WAIT"), "DELEGATED");
        assert_eq!(config.state_next("DELEGATED"), "LATER");
        assert_eq!(config.state_next("LATER"), "CANCELLED");
        assert_eq!(config.state_next("CANCELLED"), "ARCHIVED");
        assert_eq!(config.state_next("ARCHIVED"), "TODO");
        assert_eq!(config.state_next("UNKNOWN"), "TODO");
    }

    #[test]
    fn test_task_state_prev() {
        let config = AgendaConfig::new(PathBuf::from("."));
        assert_eq!(config.state_prev("TODO"), "ARCHIVED");
        assert_eq!(config.state_prev("ARCHIVED"), "CANCELLED");
        assert_eq!(config.state_prev("CANCELLED"), "LATER");
        assert_eq!(config.state_prev("LATER"), "DELEGATED");
        assert_eq!(config.state_prev("DELEGATED"), "WAIT");
        assert_eq!(config.state_prev("WAIT"), "NEXT");
        assert_eq!(config.state_prev("NEXT"), "DONE");
        assert_eq!(config.state_prev("DONE"), "IN_PROGRESS");
        assert_eq!(config.state_prev("IN_PROGRESS"), "TODO");
        assert_eq!(config.state_prev("UNKNOWN"), "TODO");
    }

    #[test]
    fn test_state_done_and_custom_cycle() {
        let config = AgendaConfig::new(PathBuf::from("."));
        assert!(config.is_done_state("DONE"));
        assert!(config.is_done_state("ARCHIVED"));
        assert!(config.is_done_state("CANCELLED"));
        assert!(config.is_done_state("DELEGATED"));
        assert!(!config.is_done_state("TODO"));
        assert!(config.is_valid_state("NEXT"));
        assert!(!config.is_valid_state("BOGUS"));

        // A config with its own workflow states cycles through those, not the defaults.
        let mut custom = AgendaConfig::new(PathBuf::from("."));
        custom.states = vec!["OPEN".to_string(), "SHIPPED".to_string()];
        assert_eq!(custom.state_next("OPEN"), "SHIPPED");
        assert_eq!(custom.state_next("SHIPPED"), "OPEN");
    }
}
