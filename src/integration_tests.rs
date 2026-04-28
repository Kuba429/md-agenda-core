#![cfg(test)]

mod scenarios {
    use std::path::{Path, PathBuf};

    pub fn vault_path(scenario: &str) -> PathBuf {
        Path::new("test-vault").join(scenario)
    }
}

#[cfg(test)]
mod task_grep {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::grep::tasks_grep;

    #[test]
    fn basic_no_filter_returns_1_task() {
        let config = AgendaConfig::new(vault_path("basic"));
        let result = tasks_grep(&config, None).unwrap();

        let tasks: Vec<&str> = result.lines().filter(|l| l.contains(".md:")).collect();
        assert_eq!(tasks.len(), 1, "should return exactly 1 task");

        assert!(
            tasks[0].contains("task") && !tasks[0].contains("child"),
            "task should be 'task' not 'child'"
        );
    }

    #[test]
    fn filter_state_next_returns_1_task() {
        use std::collections::HashSet;
        use crate::grep::tasks_grep_include;

        let config = AgendaConfig::new(vault_path("filter"));
        let mut included = HashSet::new();
        included.insert("NEXT".to_string());
        let result = tasks_grep_include(&config, &included).unwrap();

        let tasks: Vec<&str> = result.lines().filter(|l| l.contains(".md:")).collect();
        assert_eq!(tasks.len(), 1, "should return exactly 1 task");
        assert!(tasks[0].contains("task2"), "task should be 'task2'");
    }

    #[test]
    fn filter_exclude_next_returns_3_tasks() {
        let config = AgendaConfig::new(vault_path("filter"));
        let mut excluded = std::collections::HashSet::new();
        excluded.insert("NEXT".to_string());
        let result = tasks_grep(&config, Some(&excluded)).unwrap();

        let tasks: Vec<&str> = result.lines().filter(|l| l.contains(".md:")).collect();
        assert_eq!(tasks.len(), 3, "should return exactly 3 tasks (TODO tasks only)");
    }
}

#[cfg(test)]
mod task_grep_property {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::grep::tasks_grep_property;

    #[test]
    fn filter_property_scheduled_returns_1_task() {
        let config = AgendaConfig::new(vault_path("filter"));
        let result = tasks_grep_property(&config, "scheduled").unwrap();

        let tasks: Vec<&str> = result.lines().filter(|l| l.contains(".md:")).collect();
        assert_eq!(tasks.len(), 1, "should return exactly 1 task");
        assert!(tasks[0].contains("task3"), "task should be 'task3'");
    }

    #[test]
    fn filter_property_scheduled_value_returns_1_task() {
        let config = AgendaConfig::new(vault_path("filter"));
        let result = tasks_grep_property(&config, "scheduled=2025-04-20").unwrap();

        let tasks: Vec<&str> = result.lines().filter(|l| l.contains(".md:")).collect();
        assert_eq!(tasks.len(), 1, "should return exactly 1 task");
        assert!(tasks[0].contains("task3"), "task should be 'task3'");
    }

    #[test]
    fn filter_property_scheduled_value_no_match_returns_0_tasks() {
        let config = AgendaConfig::new(vault_path("filter"));
        let result = tasks_grep_property(&config, "scheduled=2025-04-21").unwrap();

        let tasks: Vec<&str> = result.lines().filter(|l| l.contains(".md:")).collect();
        assert_eq!(tasks.len(), 0, "should return 0 tasks");
    }
}