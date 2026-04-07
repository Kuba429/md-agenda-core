use std::collections::HashSet;
use std::error::Error;
use std::path::Path;
use std::process::Command;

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

    let mut lines: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|s| s.to_string())
        .collect();

    lines = lines
        .into_iter()
        .filter(|line| {
            let parts: Vec<&str> = line.splitn(3, ':').collect();
            if parts.len() >= 2 {
                if let Some(filename) = parts.first() {
                    let relative_name = if filename.starts_with("./") {
                        &filename[2..]
                    } else {
                        filename
                    };
                    let full_path = Path::new(&vault_str).join(relative_name);
                    if let Ok(content) = std::fs::read_to_string(&full_path) {
                        if let Some(line_nr_str) = parts.get(1) {
                            if let Ok(task_line_nr) = line_nr_str.parse::<usize>() {
                                let backlink_start_line = content
                                    .lines()
                                    .enumerate()
                                    .find(|(_, l)| l.contains("<!-- BACKLINKS:START -->"))
                                    .map(|(i, _)| i + 1);
                                if let Some(bl_start) = backlink_start_line {
                                    if task_line_nr >= bl_start {
                                        return false;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            true
        })
        .collect();

    lines.sort();

    Ok(lines.join("\n"))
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
}
