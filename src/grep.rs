use std::collections::HashSet;
use std::error::Error;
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
    let vault_dir = vault_dir();

    let output = Command::new("rg")
        .args(["-H", "-n", "--pcre2", "--multiline", &pattern, &vault_dir])
        .output()?;

    let mut lines: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|s| s.to_string())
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
        let mut excluded = std::collections::HashSet::new();
        excluded.insert("DONE".to_string());
        excluded.insert("CANCELLED".to_string());

        let pattern = pattern_get(Some(&excluded));
        assert!(pattern.contains("TODO"));
        assert!(!pattern.contains("DONE"));
    }
}
