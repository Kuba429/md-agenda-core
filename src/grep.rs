use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::process::Command;

use rayon::prelude::*;
use regex::Regex;

use crate::config::AgendaConfig;
use crate::fs_utils::split_lines_lossy;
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

pub const BACKLINKS_START_MARKER: &str = "<!-- BACKLINKS:START -->";

pub fn pattern_get(states: &[String], excluded: Option<&HashSet<String>>) -> String {
    states
        .iter()
        .filter(|state| {
            if let Some(ex) = excluded {
                !ex.contains(*state)
            } else {
                true
            }
        })
        .map(|tag| "#".to_string() + tag)
        .collect::<Vec<_>>()
        .join("|")
}

pub fn pattern_get_include(states: &[String], included: &HashSet<String>) -> String {
    states
        .iter()
        .filter(|state| included.contains(*state))
        .map(|tag| "#".to_string() + tag)
        .collect::<Vec<_>>()
        .join("|")
}

/// Pattern matching any non-excluded state tag OR any of the given tags.
/// Used as the rg candidate pattern for tag-filtered greps.
pub fn pattern_get_tags(
    states: &[String],
    tags: &[String],
    excluded: Option<&HashSet<String>>,
) -> String {
    let state_pattern = pattern_get(states, excluded);
    let tag_patterns: Vec<String> = tags.iter().map(|t| format!("#{}", t)).collect();
    format!("{}|{}", state_pattern, tag_patterns.join("|"))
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
    /// Keep only lines carrying a state tag (i.e. actual task lines).
    /// Used when the pattern can also match non-task lines (properties, unions).
    TaskLine,
    /// Keep only task lines carrying at least one of the tags, with a state
    /// that is not in the excluded set.
    TaggedTaskLine {
        tags: Vec<String>,
        excluded: Option<HashSet<String>>,
    },
}

fn line_has_any_state(states: &[String], line: &str) -> bool {
    states.iter().any(|s| line.contains(&format!("#{}", s)))
}

fn line_check_passes(check: &LineCheck, line: Option<&str>, states: &[String]) -> bool {
    match check {
        LineCheck::PatternOnly => true,
        LineCheck::TaskLine => match line {
            // If the file can't be re-read, trust the original rg match.
            None => true,
            Some(line) => line_has_any_state(states, line),
        },
        LineCheck::TaggedTaskLine { tags, excluded } => {
            let Some(line) = line else { return false };

            let has_tag = tags.iter().any(|t| line.contains(&format!("#{}", t)));

            let has_valid_state = states
                .iter()
                .filter(|s| match excluded {
                    Some(ex) => !ex.contains(*s),
                    None => true,
                })
                .any(|s| line.contains(&format!("#{}", s)));

            let has_excluded_state = states
                .iter()
                .filter(|s| match excluded {
                    Some(ex) => ex.contains(*s),
                    None => false,
                })
                .any(|s| line.contains(&format!("#{}", s)));

            has_tag && has_valid_state && !has_excluded_state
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
/// `TaskFilters::apply` and `parse_and_filter`, which are pure and already run
/// on whatever this returns. A prefilter that returns too much is slow; one that
/// returns too little is wrong, and matching the pattern per line cannot.
fn candidate_matches(
    config: &AgendaConfig,
    pattern: &str,
) -> Result<HashMap<String, Vec<(usize, String)>>, Box<dyn Error>> {
    let VaultSource::Memory(files) = &config.source else {
        let output = Command::new("rg")
            .args(["-H", "-n", "--multiline", pattern, "."])
            .current_dir(config.vault_dir_string())
            .output()?;
        return Ok(group_matches_by_file(&String::from_utf8_lossy(
            &output.stdout,
        )));
    };

    let regex = Regex::new(pattern)?;
    let mut by_file: HashMap<String, Vec<(usize, String)>> = HashMap::new();
    for (filename, content) in files {
        let matches: Vec<(usize, String)> = split_lines_lossy(content.as_bytes())
            .into_iter()
            .enumerate()
            .filter(|(_, line)| regex.is_match(line))
            .map(|(index, line)| (index + 1, line))
            .collect();
        if !matches.is_empty() {
            by_file.insert(filename.clone(), matches);
        }
    }
    Ok(by_file)
}

/// The single grep engine behind every `tasks_grep*` function: collects
/// candidate matches from the source, drops matches inside backlinks sections,
/// applies the line check, and returns matches as `file:line:content` lines.
fn grep_task_lines(
    config: &AgendaConfig,
    pattern: &str,
    check: &LineCheck,
) -> Result<String, Box<dyn Error>> {
    let matches_by_file: Vec<(String, Vec<(usize, String)>)> =
        candidate_matches(config, pattern)?.into_iter().collect();

    let kept_per_file: Vec<Vec<(usize, String)>> = matches_by_file
        .par_iter()
        .map(|(filename, matches)| {
            let (backlink_start_line, file_content) = match config.source.read_string(filename) {
                Some(content) => {
                    let bl_start = content
                        .lines()
                        .enumerate()
                        .find(|(_, l)| l.contains(BACKLINKS_START_MARKER))
                        .map(|(i, _)| i + 1);
                    (bl_start, Some(content))
                }
                None => (None, None),
            };

            matches
                .iter()
                .filter_map(|(line_nr, content)| {
                    let in_backlinks = match backlink_start_line {
                        Some(bl_start) => *line_nr >= bl_start,
                        None => false,
                    };
                    if in_backlinks {
                        return None;
                    }

                    let line = file_content
                        .as_ref()
                        .and_then(|c| c.lines().nth(*line_nr - 1));
                    if !line_check_passes(check, line, &config.states) {
                        return None;
                    }

                    Some((*line_nr, format!("{}:{}:{}", filename, line_nr, content)))
                })
                .collect()
        })
        .collect();

    let mut kept: Vec<(usize, String)> = kept_per_file.into_iter().flatten().collect();
    kept.sort_by_key(|(line_nr, _)| *line_nr);

    Ok(kept
        .into_iter()
        .map(|(_, s)| s)
        .collect::<Vec<_>>()
        .join("\n"))
}

/// Greps all task lines, optionally excluding some states.
pub fn tasks_grep(
    config: &AgendaConfig,
    excluded: Option<&HashSet<String>>,
) -> Result<String, Box<dyn Error>> {
    grep_task_lines(config, &pattern_get(&config.states, excluded), &LineCheck::PatternOnly)
}

/// Greps only task lines whose state is in the included set.
pub fn tasks_grep_include(
    config: &AgendaConfig,
    included: &HashSet<String>,
) -> Result<String, Box<dyn Error>> {
    grep_task_lines(
        config,
        &pattern_get_include(&config.states, included),
        &LineCheck::PatternOnly,
    )
}

/// Greps task lines carrying the given tag (and a non-excluded state).
pub fn tasks_grep_tag(
    config: &AgendaConfig,
    tag: &str,
    excluded: Option<&HashSet<String>>,
) -> Result<String, Box<dyn Error>> {
    tasks_grep_multi_tag(config, &[tag.to_string()], excluded)
}

/// Greps task lines carrying any of the given tags (and a non-excluded state).
pub fn tasks_grep_multi_tag(
    config: &AgendaConfig,
    tags: &[String],
    excluded: Option<&HashSet<String>>,
) -> Result<String, Box<dyn Error>> {
    let pattern = pattern_get_tags(&config.states, tags, excluded);
    let check = LineCheck::TaggedTaskLine {
        tags: tags.to_vec(),
        excluded: excluded.cloned(),
    };
    grep_task_lines(config, &pattern, &check)
}

/// Greps an arbitrary pattern, keeping every matched line that is a task line.
/// Used for queries whose candidate set is a union of several patterns (an `OR`),
/// where no single-purpose grep above can express the whole candidate set.
pub fn tasks_grep_regex(config: &AgendaConfig, pattern: &str) -> Result<String, Box<dyn Error>> {
    grep_task_lines(config, pattern, &LineCheck::TaskLine)
}

/// Greps task lines carrying a `@property(...)` annotation; `property` is a
/// bare key or `key=value` (see `pattern_get_property`).
pub fn tasks_grep_property(
    config: &AgendaConfig,
    property: &str,
) -> Result<String, Box<dyn Error>> {
    grep_task_lines(config, &pattern_get_property(property), &LineCheck::TaskLine)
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

    #[test]
    fn test_tasks_grep_includes_tasks_before_backlinks() {
        let test_vault = std::env::temp_dir().join("test_vault_tasks");
        std::fs::create_dir_all(&test_vault).unwrap();

        let test_file = test_vault.join("test.md");
        std::fs::write(&test_file, "# Test\n\n- #TODO task before backlinks\n\n<!-- BACKLINKS:START -->\n## Backlinks\n\n- #TODO task in backlinks\n\n<!-- BACKLINKS:END -->").unwrap();

        let config = AgendaConfig::new(test_vault.clone());

        let result = tasks_grep(&config, None).unwrap();

        eprintln!("Result:\n{}", result);

        let has_task_before = result.contains("test.md:3");
        let has_task_in_backlinks = result.contains("test.md:7") || result.contains("test.md:8");

        assert!(has_task_before, "should find task before backlink section");
        assert!(
            !has_task_in_backlinks,
            "should not find task inside backlink section"
        );

        std::fs::remove_dir_all(&test_vault).ok();
    }

    #[test]
    fn test_tasks_grep_counts_file_reads() {
        let test_vault = std::env::temp_dir().join("test_vault_file_reads");
        std::fs::create_dir_all(&test_vault).unwrap();

        for i in 1..=5 {
            let test_file = test_vault.join(format!("file{}.md", i));
            std::fs::write(
                &test_file,
                format!(
                    "# File {}\n\n- Task {} #TODO\n\n<!-- BACKLINKS:START -->\n## Backlinks\n\n- Backlink #TODO\n\n<!-- BACKLINKS:END -->",
                    i, i
                ),
            )
            .unwrap();
        }

        let config = AgendaConfig::new(test_vault.clone());

        let result = tasks_grep(&config, None).unwrap();

        for i in 1..=5 {
            assert!(
                result.contains(&format!("file{}.md:3", i)),
                "should find task in file{} before backlinks",
                i
            );
            assert!(
                !result.contains(&format!("file{}.md:7", i)),
                "should NOT find backlink task in file{}",
                i
            );
        }

        std::fs::remove_dir_all(&test_vault).ok();
    }

    #[test]
    fn test_tasks_grep_property_excludes_backlinks() {
        let test_vault = std::env::temp_dir().join("test_vault_prop");
        std::fs::create_dir_all(&test_vault).unwrap();

        let test_file = test_vault.join("test.md");
        std::fs::write(
            &test_file,
            "# Test\n\n- Task #TODO @scheduled(2024-01-15)\n\n<!-- BACKLINKS:START -->\n## Backlinks\n\n- Backlink @scheduled(2024-01-20)\n\n<!-- BACKLINKS:END -->",
        )
        .unwrap();

        let config = AgendaConfig::new(test_vault.clone());

        let result = tasks_grep_property(&config, "scheduled").unwrap();

        assert!(result.contains("test.md:3"));
        assert!(!result.contains("test.md:7"));

        std::fs::remove_dir_all(&test_vault).ok();
    }

    #[test]
    fn test_pattern_get_include() {
        let mut included = HashSet::new();
        included.insert("TODO".to_string());
        included.insert("IN_PROGRESS".to_string());

        let pattern = pattern_get_include(&default_states(), &included);
        assert!(pattern.contains("#TODO"));
        assert!(pattern.contains("#IN_PROGRESS"));
        assert!(!pattern.contains("#DONE"));
    }

    #[test]
    fn test_tasks_grep_include_only_todo() {
        let test_vault = std::env::temp_dir().join("test_vault_include");
        std::fs::create_dir_all(&test_vault).unwrap();

        let test_file = test_vault.join("test.md");
        std::fs::write(
            &test_file,
            "# Test\n\n- TODO task #TODO\n- IN_PROGRESS task #IN_PROGRESS\n- DONE task #DONE\n",
        )
        .unwrap();

        let config = AgendaConfig::new(test_vault.clone());

        let mut included = HashSet::new();
        included.insert("TODO".to_string());
        let result = tasks_grep_include(&config, &included).unwrap();

        assert!(result.contains("TODO task"));
        assert!(!result.contains("IN_PROGRESS task"));
        assert!(!result.contains("DONE task"));

        std::fs::remove_dir_all(&test_vault).ok();
    }

    #[test]
    fn test_tasks_grep_tag_filter() {
        let test_vault = std::env::temp_dir().join("test_vault_tag");
        std::fs::create_dir_all(&test_vault).unwrap();

        let test_file = test_vault.join("test.md");
        std::fs::write(
            &test_file,
            "# Test\n\n- Bug task #TODO #bug\n- Feature task #TODO #feature\n- Bug done #DONE #bug\n",
        )
        .unwrap();

        let config = AgendaConfig::new(test_vault.clone());

        let mut excluded = HashSet::new();
        excluded.insert("DONE".to_string());
        let result = tasks_grep_tag(&config, "bug", Some(&excluded)).unwrap();

        eprintln!("Result:\n{}", result);

        assert!(result.contains("Bug task"));
        assert!(!result.contains("Feature task"));
        assert!(!result.contains("Bug done"));

        std::fs::remove_dir_all(&test_vault).ok();
    }

    #[test]
    fn test_tasks_grep_tag_filter_excludes_non_task_bullets() {
        let test_vault = std::env::temp_dir().join("test_vault_tag_non_task");
        std::fs::create_dir_all(&test_vault).unwrap();

        let test_file = test_vault.join("test.md");
        std::fs::write(
            &test_file,
            "# Test\n\n* bullet with #foo but no state\n- bullet with #bug but no state\n- real task #TODO #bug\n- another task #IN_PROGRESS\n",
        )
        .unwrap();

        let config = AgendaConfig::new(test_vault.clone());

        let mut excluded = HashSet::new();
        excluded.insert("DONE".to_string());
        let result = tasks_grep_tag(&config, "bug", Some(&excluded)).unwrap();

        assert!(result.contains("real task"));
        assert!(!result.contains("bullet with #bug"));

        std::fs::remove_dir_all(&test_vault).ok();
    }

    #[test]
    fn test_tasks_grep_property_with_value() {
        let test_vault = std::env::temp_dir().join("test_vault_prop_value");
        std::fs::create_dir_all(&test_vault).unwrap();

        let test_file = test_vault.join("test.md");
        std::fs::write(
            &test_file,
            "# Test\n\n- Task A #TODO @scheduled(2024-01-01)\n- Task B #TODO @scheduled(2024-01-02)\n- Task C #TODO @scheduled(2024-01-01)\n",
        )
        .unwrap();

        let config = AgendaConfig::new(test_vault.clone());

        let result = tasks_grep_property(&config, "scheduled=2024-01-01").unwrap();

        assert!(result.contains("Task A"));
        assert!(result.contains("Task C"));
        assert!(!result.contains("Task B"));

        std::fs::remove_dir_all(&test_vault).ok();
    }

    #[test]
    fn test_tasks_grep_property_different_key() {
        let test_vault = std::env::temp_dir().join("test_vault_prop_key");
        std::fs::create_dir_all(&test_vault).unwrap();

        let test_file = test_vault.join("test.md");
        std::fs::write(
            &test_file,
            "# Test\n\n- High task #TODO @priority(high)\n- Low task #TODO @priority(low)\n- High again #TODO @priority(high)\n",
        )
        .unwrap();

        let config = AgendaConfig::new(test_vault.clone());

        let result = tasks_grep_property(&config, "priority=high").unwrap();

        assert!(result.contains("High task"));
        assert!(result.contains("High again"));
        assert!(!result.contains("Low task"));

        std::fs::remove_dir_all(&test_vault).ok();
    }
}
