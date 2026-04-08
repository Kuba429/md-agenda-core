use std::collections::HashSet;
use std::error::Error;
use std::path::Path;
use std::process::Command;

use rayon::prelude::*;

use crate::config::vault_dir;

pub const TASK_STATES: &[&str] = &["TODO", "IN_PROGRESS", "DONE", "NEXT", "WAIT", "LATER"];

pub fn task_state_next(current: &str) -> String {
    if let Some(index) = TASK_STATES.iter().position(|&s| s == current) {
        let next_index = (index + 1) % TASK_STATES.len();
        TASK_STATES[next_index].to_string()
    } else {
        TASK_STATES[0].to_string()
    }
}

pub fn task_state_prev(current: &str) -> String {
    if let Some(index) = TASK_STATES.iter().position(|&s| s == current) {
        let prev_index = if index == 0 {
            TASK_STATES.len() - 1
        } else {
            index - 1
        };
        TASK_STATES[prev_index].to_string()
    } else {
        TASK_STATES[0].to_string()
    }
}

fn pattern_get(excluded: Option<&HashSet<String>>) -> String {
    TASK_STATES
        .iter()
        .filter(|state| {
            if let Some(ex) = excluded {
                !ex.contains(**state)
            } else {
                true
            }
        })
        .map(|tag| "#".to_string() + tag)
        .collect::<Vec<_>>()
        .join("|")
}

pub fn tasks_grep(excluded: Option<&HashSet<String>>) -> Result<String, Box<dyn Error>> {
    let pattern = pattern_get(excluded);
    let vault_str = vault_dir();

    let output = Command::new("rg")
        .args(["-H", "-n", "--multiline", &pattern, "."])
        .current_dir(&vault_str)
        .output()?;

    let lines: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|s| s.to_string())
        .collect();

    let mut lines_by_file: std::collections::HashMap<String, Vec<(usize, String)>> =
        std::collections::HashMap::new();

    for line in lines {
        let parts: Vec<&str> = line.splitn(3, ':').collect();
        if parts.len() >= 2 {
            if let Some(filename) = parts.first() {
                let relative_name = if filename.starts_with("./") {
                    &filename[2..]
                } else {
                    filename
                };
                if let Some(line_nr_str) = parts.get(1) {
                    if let Ok(line_nr) = line_nr_str.parse::<usize>() {
                        let content = parts.get(2).map(|s| s.to_string());
                        lines_by_file
                            .entry(relative_name.to_string())
                            .or_default()
                            .push((line_nr, content.unwrap_or_default()));
                    }
                }
            }
        }
    }

    let mut filtered_lines: Vec<(usize, String)> = Vec::new();

    let vault_str = vault_dir();
    let tasks_by_file: Vec<(String, Vec<(usize, String)>)> = lines_by_file.into_iter().collect();

    let results: Vec<Vec<(usize, String)>> = tasks_by_file
        .par_iter()
        .map(|(filename, tasks)| {
            let full_path = Path::new(&vault_str).join(filename);
            let backlink_start_line = if let Ok(content) = std::fs::read_to_string(&full_path) {
                content
                    .lines()
                    .enumerate()
                    .find(|(_, l)| l.contains("<!-- BACKLINKS:START -->"))
                    .map(|(i, _)| i + 1)
            } else {
                None
            };

            tasks
                .iter()
                .filter_map(|(line_nr, content)| {
                    let include = match backlink_start_line {
                        Some(bl_start) => *line_nr < bl_start,
                        None => true,
                    };
                    if include {
                        Some((*line_nr, format!("{}:{}:{}", filename, line_nr, content)))
                    } else {
                        None
                    }
                })
                .collect()
        })
        .collect();

    for batch in results {
        filtered_lines.extend(batch);
    }

    filtered_lines.sort_by_key(|(line_nr, _)| *line_nr);

    let output = filtered_lines
        .into_iter()
        .map(|(_, s)| s)
        .collect::<Vec<_>>()
        .join("\n");

    Ok(output)
}

pub fn tasks_grep_property(property: &str) -> Result<String, Box<dyn Error>> {
    let pattern = format!("@{}\\([^)]+\\)", regex::escape(property));
    let vault_str = vault_dir();

    let output = Command::new("rg")
        .args(["-H", "-n", "--multiline", &pattern, "."])
        .current_dir(&vault_str)
        .output()?;

    let lines: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|s| s.to_string())
        .collect();

    let mut lines_by_file: std::collections::HashMap<String, Vec<(usize, String)>> =
        std::collections::HashMap::new();

    for line in lines {
        let parts: Vec<&str> = line.splitn(3, ':').collect();
        if parts.len() >= 2 {
            if let Some(filename) = parts.first() {
                let relative_name = if filename.starts_with("./") {
                    &filename[2..]
                } else {
                    filename
                };
                if let Some(line_nr_str) = parts.get(1) {
                    if let Ok(line_nr) = line_nr_str.parse::<usize>() {
                        let content = parts.get(2).map(|s| s.to_string());
                        lines_by_file
                            .entry(relative_name.to_string())
                            .or_default()
                            .push((line_nr, content.unwrap_or_default()));
                    }
                }
            }
        }
    }

    let mut filtered_lines: Vec<(usize, String)> = Vec::new();

    let vault_str = vault_dir();
    let tasks_by_file: Vec<(String, Vec<(usize, String)>)> = lines_by_file.into_iter().collect();

    let results: Vec<Vec<(usize, String)>> = tasks_by_file
        .par_iter()
        .map(|(filename, tasks)| {
            let full_path = Path::new(&vault_str).join(filename);
            let backlink_start_line = if let Ok(content) = std::fs::read_to_string(&full_path) {
                content
                    .lines()
                    .enumerate()
                    .find(|(_, l)| l.contains("<!-- BACKLINKS:START -->"))
                    .map(|(i, _)| i + 1)
            } else {
                None
            };

            tasks
                .iter()
                .filter_map(|(line_nr, content)| {
                    let include = match backlink_start_line {
                        Some(bl_start) => *line_nr < bl_start,
                        None => true,
                    };
                    if include {
                        Some((*line_nr, format!("{}:{}:{}", filename, line_nr, content)))
                    } else {
                        None
                    }
                })
                .collect()
        })
        .collect();

    for batch in results {
        filtered_lines.extend(batch);
    }

    filtered_lines.sort_by_key(|(line_nr, _)| *line_nr);

    let output = filtered_lines
        .into_iter()
        .map(|(_, s)| s)
        .collect::<Vec<_>>()
        .join("\n");

    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_task_state_next() {
        assert_eq!(task_state_next("TODO"), "IN_PROGRESS");
        assert_eq!(task_state_next("IN_PROGRESS"), "DONE");
        assert_eq!(task_state_next("DONE"), "NEXT");
        assert_eq!(task_state_next("NEXT"), "WAIT");
        assert_eq!(task_state_next("WAIT"), "LATER");
        assert_eq!(task_state_next("LATER"), "TODO");
        assert_eq!(task_state_next("UNKNOWN"), "TODO");
    }

    #[test]
    fn test_task_state_prev() {
        assert_eq!(task_state_prev("TODO"), "LATER");
        assert_eq!(task_state_prev("IN_PROGRESS"), "TODO");
        assert_eq!(task_state_prev("DONE"), "IN_PROGRESS");
        assert_eq!(task_state_prev("NEXT"), "DONE");
        assert_eq!(task_state_prev("WAIT"), "NEXT");
        assert_eq!(task_state_prev("LATER"), "WAIT");
        assert_eq!(task_state_prev("UNKNOWN"), "TODO");
    }

    #[test]
    fn test_pattern_get_all_states() {
        let pattern = pattern_get(None);
        assert!(pattern.contains("TODO"));
        assert!(pattern.contains("IN_PROGRESS"));
        assert!(pattern.contains("DONE"));
    }

    #[test]
    fn test_pattern_get_excluded() {
        let mut excluded = HashSet::new();
        excluded.insert("DONE".to_string());
        excluded.insert("CANCELLED".to_string());

        let pattern = pattern_get(Some(&excluded));
        assert!(pattern.contains("TODO"));
        assert!(!pattern.contains("DONE"));
    }

    #[test]
    fn test_tasks_grep_excludes_backlinks_section() {
        unsafe { std::env::set_var("AGENDA_VAULT_DIR", "test-vault") };

        let result = tasks_grep(None).unwrap();

        let backlink_tasks = vec!["with-context.md:7", "with-context.md:8"];

        for task_ref in backlink_tasks {
            assert!(
                !result.contains(task_ref),
                "should not find task {} in backlinks section",
                task_ref
            );
        }

        unsafe { std::env::remove_var("AGENDA_VAULT_DIR") };
    }

    #[test]
    fn test_tasks_grep_includes_tasks_before_backlinks() {
        let test_vault = std::env::temp_dir().join("test_vault_tasks");
        std::fs::create_dir_all(&test_vault).unwrap();

        let test_file = test_vault.join("test.md");
        std::fs::write(&test_file, "# Test\n\n- #TODO task before backlinks\n\n<!-- BACKLINKS:START -->\n## Backlinks\n\n- #TODO task in backlinks\n\n<!-- BACKLINKS:END -->").unwrap();

        let vault_str = test_vault.to_str().unwrap().to_string();
        unsafe { std::env::set_var("AGENDA_VAULT_DIR", &vault_str) };

        let result = tasks_grep(None).unwrap();

        eprintln!("Result:\n{}", result);

        let has_task_before = result.contains("test.md:3");
        let has_task_in_backlinks = result.contains("test.md:7") || result.contains("test.md:8");

        assert!(has_task_before, "should find task before backlink section");
        assert!(
            !has_task_in_backlinks,
            "should not find task inside backlink section"
        );

        std::fs::remove_dir_all(&test_vault).ok();
        unsafe { std::env::remove_var("AGENDA_VAULT_DIR") };
    }

    #[test]
    fn test_tasks_grep_excludes_backlinks_in_multiple_files() {
        unsafe { std::env::set_var("AGENDA_VAULT_DIR", "test-vault") };

        let result = tasks_grep(None).unwrap();

        assert!(result.contains("perf-test-1.md:3"), "should find task 1");
        assert!(result.contains("perf-test-1.md:4"), "should find task 2");
        assert!(
            result.contains("perf-test-1.md:5"),
            "should find task 3 (IN_PROGRESS)"
        );

        assert!(
            !result.contains("perf-test-1.md:8"),
            "should NOT find task in backlinks"
        );
        assert!(
            !result.contains("perf-test-1.md:9"),
            "should NOT find DONE in backlinks"
        );

        assert!(result.contains("perf-test-2.md:3"), "should find Task A");
        assert!(
            result.contains("perf-test-2.md:4"),
            "should find Task B (DONE)"
        );

        assert!(
            !result.contains("perf-test-2.md:8"),
            "should NOT find backlink task"
        );

        unsafe { std::env::remove_var("AGENDA_VAULT_DIR") };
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

        let vault_str = test_vault.to_str().unwrap().to_string();
        unsafe { std::env::set_var("AGENDA_VAULT_DIR", &vault_str) };

        let result = tasks_grep(None).unwrap();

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
        unsafe { std::env::remove_var("AGENDA_VAULT_DIR") };
    }

    #[test]
    fn test_tasks_grep_property_scheduled() {
        unsafe { std::env::set_var("AGENDA_VAULT_DIR", "test-vault") };

        let result = tasks_grep_property("scheduled").unwrap();

        assert!(result.contains("@scheduled(2024-01-01)"));
        assert!(result.contains("@scheduled(2024-01-03)"));

        unsafe { std::env::remove_var("AGENDA_VAULT_DIR") };
    }

    #[test]
    fn test_tasks_grep_property_priority() {
        unsafe { std::env::set_var("AGENDA_VAULT_DIR", "test-vault") };

        let result = tasks_grep_property("priority").unwrap();

        assert!(result.contains("@priority(1)"));
        assert!(result.contains("@priority(2)"));

        unsafe { std::env::remove_var("AGENDA_VAULT_DIR") };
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

        let vault_str = test_vault.to_str().unwrap().to_string();
        unsafe { std::env::set_var("AGENDA_VAULT_DIR", &vault_str) };

        let result = tasks_grep_property("scheduled").unwrap();

        assert!(result.contains("test.md:3"));
        assert!(!result.contains("test.md:7"));

        std::fs::remove_dir_all(&test_vault).ok();
        unsafe { std::env::remove_var("AGENDA_VAULT_DIR") };
    }
}
