use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::process::Command;

use rayon::prelude::*;
use regex::Regex;

use crate::code_block::code_lines;
use crate::config::AgendaConfig;
use crate::fs_utils::split_lines_lossy;
use crate::line::{lead_word, tag_ranges};
use crate::query::{GrepStrategy, strategy_regex};
use crate::source::VaultSource;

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

/// Matches `#name` for any of `names`, written as a tag: after whitespace or at the start of a
/// line, before whitespace, closing punctuation or the end (`task::tag_ranges`).
fn tags_pattern<'a>(names: impl Iterator<Item = &'a String>) -> String {
    let names: Vec<String> = names.map(|name| regex::escape(name)).collect();
    if names.is_empty() {
        return String::new();
    }
    format!(
        r"(?m:^|[^\S\n])#(?:{})(?m:$|[^\S\n]|[.,;:!?)\]])",
        names.join("|")
    )
}

/// Matches a bullet whose first word is one of `states`: `* TODO title` (`line::lead_word`).
fn states_pattern<'a>(states: impl Iterator<Item = &'a String>) -> String {
    let names: Vec<String> = states.map(|name| regex::escape(name)).collect();
    if names.is_empty() {
        return String::new();
    }
    format!(r"(?m:^)[^\S\n]*[-*+] (?:{})(?m:$|[^\S\n])", names.join("|"))
}

pub fn pattern_get(states: &[String], excluded: Option<&HashSet<String>>) -> String {
    states_pattern(
        states
            .iter()
            .filter(|state| excluded.is_none_or(|ex| !ex.contains(*state))),
    )
}

pub fn pattern_get_include(states: &[String], included: &HashSet<String>) -> String {
    states_pattern(states.iter().filter(|state| included.contains(*state)))
}

/// Pattern matching any of the given tags; whether the line is a task is the line check's.
pub fn pattern_get_tags(tags: &[String]) -> String {
    tags_pattern(tags.iter())
}

/// Pattern matching a `@key(value)` annotation. `property` is either a bare
/// key (any value matches) or `key=value` (the value must match, ignoring a
/// trailing `T...` time component on date values).
pub fn pattern_get_property(property: &str) -> String {
    if let Some((key, value)) = property.split_once('=') {
        format!(
            r"@{}\({}(?:T[^)]*)?\)",
            regex::escape(key),
            regex::escape(value)
        )
    } else {
        format!("@{}\\([^)]+\\)", regex::escape(property))
    }
}

/// What a matched line must satisfy, beyond the rg pattern itself, to be kept.
/// Callers describe the intention; `grep_task_lines` owns the mechanics.
enum LineCheck {
    /// The rg pattern alone is exact — keep every match.
    PatternOnly,
    /// Keep only lines carrying a state (i.e. actual task lines).
    /// Used when the pattern can also match non-task lines (properties, unions).
    TaskLine,
    /// Keep only task lines carrying at least one of the tags. The pattern is the
    /// tags alone, so it also matches a plain bullet wearing one.
    TaggedTaskLine { tags: Vec<String> },
}

/// What a strategy's matches must satisfy beyond its pattern.
///
/// A pure function of the strategy, which is why the strategy is the only thing
/// a caller passes: the pattern and the check are two halves of one answer, and
/// picking them separately is how they came to be picked in two different places.
fn line_check_for(strategy: &GrepStrategy) -> LineCheck {
    match strategy {
        // The pattern is state words after a marker, so every match is a task line.
        GrepStrategy::All
        | GrepStrategy::IncludeState { .. }
        | GrepStrategy::ExcludeState { .. } => LineCheck::PatternOnly,
        GrepStrategy::Tag { tag } => LineCheck::TaggedTaskLine {
            tags: vec![tag.clone()],
        },
        GrepStrategy::MultiTag { tags } => LineCheck::TaggedTaskLine { tags: tags.clone() },
        // A `@key(value)` annotation, or a union of patterns, can match a line
        // that carries no state at all.
        GrepStrategy::Property { .. } | GrepStrategy::Union { .. } => LineCheck::TaskLine,
    }
}

fn line_tag_names(line: &str) -> Vec<&str> {
    tag_ranges(line)
        .into_iter()
        .map(|range| &line[range.start + 1..range.end])
        .collect()
}

fn line_has_any_state(states: &[String], line: &str) -> bool {
    lead_word(line).is_some_and(|word| states.iter().any(|state| state == word.name))
}

fn line_check_passes(check: &LineCheck, line: Option<&str>, states: &[String]) -> bool {
    match check {
        LineCheck::PatternOnly => true,
        LineCheck::TaskLine => match line {
            // If the file can't be re-read, trust the original rg match.
            None => true,
            Some(line) => line_has_any_state(states, line),
        },
        LineCheck::TaggedTaskLine { tags } => {
            let Some(line) = line else { return false };

            let has_tag = line_tag_names(line)
                .iter()
                .any(|name| tags.iter().any(|tag| tag == name));

            has_tag && line_has_any_state(states, line)
        }
    }
}

/// Parses rg's `file:line:content` output into per-file `(line_nr, content)` lists.
fn group_matches_by_file(rg_stdout: &str) -> HashMap<String, Vec<(usize, String)>> {
    let mut by_file: HashMap<String, Vec<(usize, String)>> = HashMap::new();

    for line in rg_stdout.lines() {
        let mut parts = line.splitn(3, ':');
        let (Some(filename), Some(line_nr_str)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Ok(line_nr) = line_nr_str.parse::<usize>() else {
            continue;
        };
        let filename = filename.strip_prefix("./").unwrap_or(filename);
        let content = parts.next().unwrap_or("").to_string();
        by_file
            .entry(filename.to_string())
            .or_default()
            .push((line_nr, content));
    }

    by_file
}

/// The candidate matches, before any filtering: `rg` over the vault, or the
/// same pattern run over content that was handed in.
///
/// The in-memory side is one scan for every caller rather than a per-strategy
/// reimplementation, and that is safe for a documented reason: `GrepStrategy` is
/// only a *superset prefilter* (see `query.rs`) — correctness lives in
/// `filter_tasks`, which is pure and already runs
/// on whatever this returns. A prefilter that returns too much is slow; one that
/// returns too little is wrong, and matching the pattern per line cannot.
///
/// Under an overlay, `rg` still reads the directory, but what it found in an
/// overlaid file is the disk's stale copy: those are dropped, and the overlaid
/// files are scanned in memory instead.
fn candidate_matches(
    config: &AgendaConfig,
    pattern: &str,
) -> Result<HashMap<String, Vec<(usize, String)>>, Box<dyn Error>> {
    if let VaultSource::Memory(files) = &config.source {
        let regex = Regex::new(pattern)?;
        let mut by_file = HashMap::new();
        for (filename, content) in files {
            add_matches(&mut by_file, filename, content, &regex);
        }
        return Ok(by_file);
    }

    let output = Command::new("rg")
        .args(["-H", "-n", "--multiline", pattern, "."])
        .current_dir(config.vault_dir_string())
        .output()?;
    let mut by_file = group_matches_by_file(&String::from_utf8_lossy(&output.stdout));

    let overlaid = config.source.overlaid_files();
    if overlaid.is_empty() {
        return Ok(by_file);
    }
    by_file.retain(|filename, _| !config.source.is_overlaid(filename));
    let regex = Regex::new(pattern)?;
    for filename in &overlaid {
        if let Some(content) = config.source.read_string(filename) {
            add_matches(&mut by_file, filename, &content, &regex);
        }
    }
    Ok(by_file)
}

fn add_matches(
    by_file: &mut HashMap<String, Vec<(usize, String)>>,
    filename: &str,
    content: &str,
    regex: &Regex,
) {
    let matches: Vec<(usize, String)> = split_lines_lossy(content.as_bytes())
        .into_iter()
        .enumerate()
        .filter(|(_, line)| regex.is_match(line))
        .map(|(index, line)| (index + 1, line))
        .collect();
    if !matches.is_empty() {
        by_file.insert(filename.to_string(), matches);
    }
}

/// The task lines a pattern finds, as addresses.
///
/// Collects the candidate matches from the source, drops the ones inside a
/// fenced code block (a snippet showing a task, not a task), and applies the
/// line check.
fn grep_task_lines(
    config: &AgendaConfig,
    pattern: &str,
    check: &LineCheck,
) -> Result<Vec<TaskAddress>, Box<dyn Error>> {
    let matches_by_file: Vec<(String, Vec<(usize, String)>)> =
        candidate_matches(config, pattern)?.into_iter().collect();

    let kept_per_file: Vec<Vec<TaskAddress>> = matches_by_file
        .par_iter()
        .map(|(filename, matches)| {
            let file_content = config.source.read_string(filename);
            let lines: Vec<&str> = match &file_content {
                Some(content) => content.lines().collect(),
                None => Vec::new(),
            };
            let code = code_lines(&lines);

            matches
                .iter()
                .filter_map(|(line_nr, _)| {
                    let index = *line_nr - 1;
                    if code.get(index).copied().unwrap_or(false) {
                        return None;
                    }

                    let line = lines.get(index).copied();
                    if !line_check_passes(check, line, &config.states) {
                        return None;
                    }

                    Some(TaskAddress {
                        file: filename.clone(),
                        line: *line_nr,
                    })
                })
                .collect()
        })
        .collect();

    let mut kept: Vec<TaskAddress> = kept_per_file.into_iter().flatten().collect();
    kept.sort();
    Ok(kept)
}

/// Every task line a strategy reaches.
///
/// The one way in. A `GrepStrategy` answers both halves of the question — which
/// pattern to run (`strategy_regex`) and what a match still has to satisfy
/// (`line_check_for`) — so there is nothing left for a caller to pair up, and
/// nothing left to pair up differently in two places.
///
/// Remember what the answer is for: a **superset**. `evaluate` re-checks every
/// task precisely, so returning too much is slow and
/// returning too little is wrong.
pub fn tasks_grep(
    config: &AgendaConfig,
    strategy: &GrepStrategy,
) -> Result<Vec<TaskAddress>, Box<dyn Error>> {
    grep_task_lines(
        config,
        &strategy_regex(strategy, &config.states),
        &line_check_for(strategy),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn default_states() -> Vec<String> {
        TASK_STATES.iter().map(|s| s.to_string()).collect()
    }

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

    #[test]
    fn test_pattern_get_all_states() {
        let pattern = pattern_get(&default_states(), None);
        assert!(pattern.contains("TODO"));
        assert!(pattern.contains("IN_PROGRESS"));
        assert!(pattern.contains("DONE"));
    }

    #[test]
    fn test_pattern_get_excluded() {
        let mut excluded = HashSet::new();
        excluded.insert("DONE".to_string());
        excluded.insert("CANCELLED".to_string());

        let pattern = pattern_get(&default_states(), Some(&excluded));
        assert!(pattern.contains("TODO"));
        assert!(!pattern.contains("DONE"));
    }

    /// A vault written under a name of its own, cleaned up when the test ends.
    struct Vault(std::path::PathBuf);

    impl Vault {
        fn new(name: &str, files: &[(&str, &str)]) -> Vault {
            let dir = std::env::temp_dir().join(name);
            std::fs::remove_dir_all(&dir).ok();
            std::fs::create_dir_all(&dir).unwrap();
            for (filename, content) in files {
                std::fs::write(dir.join(filename), content).unwrap();
            }
            Vault(dir)
        }

        fn config(&self) -> AgendaConfig {
            AgendaConfig::new(self.0.clone())
        }
    }

    impl Drop for Vault {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    /// The `path:line` ids a grep found.
    fn ids(config: &AgendaConfig, strategy: &GrepStrategy) -> Vec<String> {
        tasks_grep(config, strategy)
            .unwrap()
            .iter()
            .map(TaskAddress::id)
            .collect()
    }

    fn state_set(states: &[&str]) -> HashSet<String> {
        states.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn test_tasks_grep_reaches_every_file_in_the_vault() {
        let files: Vec<(String, String)> = (1..=5)
            .map(|i| {
                (
                    format!("file{}.md", i),
                    format!("# File {}\n\n- TODO Task {}\n", i, i),
                )
            })
            .collect();
        let borrowed: Vec<(&str, &str)> = files
            .iter()
            .map(|(name, content)| (name.as_str(), content.as_str()))
            .collect();
        let vault = Vault::new("test_vault_file_reads", &borrowed);

        let found = ids(&vault.config(), &GrepStrategy::All);

        for i in 1..=5 {
            assert!(found.contains(&format!("file{}.md:3", i)), "{:?}", found);
        }
    }

    #[test]
    fn test_tasks_grep_property_finds_the_annotated_task() {
        let vault = Vault::new(
            "test_vault_prop",
            &[("test.md", "# Test\n\n- TODO Task @scheduled(2024-01-15)\n")],
        );

        let strategy = GrepStrategy::Property {
            property: "scheduled".to_string(),
        };

        assert_eq!(
            ids(&vault.config(), &strategy),
            vec!["test.md:3".to_string()]
        );
    }

    #[test]
    fn test_pattern_get_include() {
        let included = state_set(&["TODO", "IN_PROGRESS"]);

        let pattern = pattern_get_include(&default_states(), &included);
        let regex = Regex::new(&pattern).unwrap();
        assert!(regex.is_match("- TODO a"));
        assert!(regex.is_match("- IN_PROGRESS a"));
        assert!(!regex.is_match("- DONE a"));
    }

    #[test]
    fn a_state_pattern_is_the_word_right_after_a_marker() {
        let regex = Regex::new(&pattern_get(&default_states(), None)).unwrap();
        assert!(regex.is_match("- DONE"));
        assert!(regex.is_match("\t* TODO pay, then"));
        assert!(regex.is_match("text\n  + NEXT\tlater"));
        assert!(!regex.is_match("TODO not a bullet"));
        assert!(!regex.is_match("- a #TODO"));
        assert!(!regex.is_match("- TODOLIST"));
        assert!(!regex.is_match("-  TODO two spaces"));
        assert!(!regex.is_match("## TODO heading"));
    }

    #[test]
    fn test_tasks_grep_include_only_todo() {
        let vault = Vault::new(
            "test_vault_include",
            &[(
                "test.md",
                "# Test\n\n- TODO TODO task\n- IN_PROGRESS IN_PROGRESS task\n- DONE DONE task\n",
            )],
        );

        let strategy = GrepStrategy::IncludeState {
            states: state_set(&["TODO"]),
        };

        assert_eq!(
            ids(&vault.config(), &strategy),
            vec!["test.md:3".to_string()]
        );
    }

    #[test]
    fn test_tasks_grep_excluded_state_is_not_read() {
        let vault = Vault::new(
            "test_vault_exclude",
            &[("test.md", "# Test\n\n- TODO TODO task\n- DONE DONE task\n")],
        );

        let strategy = GrepStrategy::ExcludeState {
            exclude: state_set(&["DONE"]),
        };

        assert_eq!(
            ids(&vault.config(), &strategy),
            vec!["test.md:3".to_string()]
        );
    }

    /// A tag grep looks for states *or* the tag, since the two can be written in
    /// either order — so what it matches has to be narrowed back down to lines
    /// that are both.
    #[test]
    fn test_tasks_grep_tag_keeps_only_tagged_task_lines() {
        let vault = Vault::new(
            "test_vault_tag",
            &[(
                "test.md",
                "# Test\n\n* bullet with #foo but no state\n- bullet with #bug but no state\n- TODO real task #bug\n- IN_PROGRESS another task\n",
            )],
        );

        let strategy = GrepStrategy::Tag {
            tag: "bug".to_string(),
        };

        assert_eq!(
            ids(&vault.config(), &strategy),
            vec!["test.md:5".to_string()]
        );
    }

    /// **A prefilter is allowed to over-return.** `state:DONE` is not the grep's
    /// job to exclude here: `evaluate` re-checks every task it hands back, and a
    /// grep that narrowed on its own guess is how a task the query matched goes
    /// missing instead.
    #[test]
    fn test_tasks_grep_tag_does_not_second_guess_the_state() {
        let vault = Vault::new(
            "test_vault_tag_states",
            &[(
                "test.md",
                "# Test\n\n- TODO Bug task #bug\n- TODO Feature task #feature\n- DONE Bug done #bug\n",
            )],
        );

        let strategy = GrepStrategy::Tag {
            tag: "bug".to_string(),
        };

        assert_eq!(
            ids(&vault.config(), &strategy),
            vec!["test.md:3".to_string(), "test.md:5".to_string()]
        );
    }

    #[test]
    fn test_tasks_grep_property_with_value() {
        let vault = Vault::new(
            "test_vault_prop_value",
            &[(
                "test.md",
                "# Test\n\n- TODO Task A @scheduled(2024-01-01)\n- TODO Task B @scheduled(2024-01-02)\n- TODO Task C @scheduled(2024-01-01)\n",
            )],
        );

        let strategy = GrepStrategy::Property {
            property: "scheduled=2024-01-01".to_string(),
        };

        assert_eq!(
            ids(&vault.config(), &strategy),
            vec!["test.md:3".to_string(), "test.md:5".to_string()]
        );
    }

    #[test]
    fn test_tasks_grep_property_different_key() {
        let vault = Vault::new(
            "test_vault_prop_key",
            &[(
                "test.md",
                "# Test\n\n- TODO High task @priority(high)\n- TODO Low task @priority(low)\n- TODO High again @priority(high)\n",
            )],
        );

        let strategy = GrepStrategy::Property {
            property: "priority=high".to_string(),
        };

        assert_eq!(
            ids(&vault.config(), &strategy),
            vec!["test.md:3".to_string(), "test.md:5".to_string()]
        );
    }

    /// A snippet in a code block can show what a task looks like without being
    /// one — flush left, indented, or with its fence opened on a bullet.
    #[test]
    fn test_tasks_grep_skips_task_lines_inside_code_blocks() {
        let content = "- TODO real\n  - ```md\n- TODO example\n    - DONE nested example\n    ```\n  - TODO after\n";
        let vault = Vault::new("test_vault_code_block", &[("test.md", content)]);

        assert_eq!(
            ids(&vault.config(), &GrepStrategy::All),
            vec!["test.md:1".to_string(), "test.md:6".to_string()]
        );

        let handed_in = AgendaConfig::from_content(
            [("test.md".to_string(), content.to_string())]
                .into_iter()
                .collect(),
        );
        assert_eq!(
            ids(&handed_in, &GrepStrategy::All),
            vec!["test.md:1".to_string(), "test.md:6".to_string()]
        );
    }

    /// The union pattern is several patterns joined, so it reaches lines that are
    /// not tasks at all — the `@priority(high)` written on a body line here. Those
    /// are dropped; a task neither pattern names is never reached.
    #[test]
    fn test_tasks_grep_union_keeps_only_task_lines() {
        let vault = Vault::new(
            "test_vault_union",
            &[(
                "test.md",
                "# Test\n\n- TODO A task #urgent\n    plain body @priority(high)\n- NEXT Another\n",
            )],
        );

        let strategy = GrepStrategy::Union {
            strategies: vec![
                GrepStrategy::Tag {
                    tag: "urgent".to_string(),
                },
                GrepStrategy::Property {
                    property: "priority=high".to_string(),
                },
            ],
        };

        assert_eq!(
            ids(&vault.config(), &strategy),
            vec!["test.md:3".to_string()],
            "the body line is dropped"
        );
    }
}
