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

#[cfg(test)]
mod query_dsl {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::query::parse_and_filter;
    use crate::repository::MarkdownTaskRepository;

    fn load_tasks() -> Vec<crate::task::Task> {
        let config = AgendaConfig::new(vault_path("query"));
        let repo = MarkdownTaskRepository::new(config);
        repo.load_all_tasks().unwrap()
    }

    fn count_by_content(tasks: &[crate::task::Task], content: &str) -> usize {
        tasks
            .iter()
            .filter(|t| t.content.contains(content))
            .count()
    }

    #[test]
    fn query_tag_foo() {
        let tasks = load_tasks();
        let result = parse_and_filter("tag:foo", &tasks).unwrap();
        assert_eq!(count_by_content(&result, "task_with_tag_foo"), 1);
        assert_eq!(count_by_content(&result, "task_with_both_tags"), 1);
        assert_eq!(count_by_content(&result, "task_with_tag_and_property"), 1);
        assert_eq!(count_by_content(&result, "task_in_progress"), 1);
        assert_eq!(count_by_content(&result, "done_task"), 1);
        assert_eq!(result.len(), 5);
    }

    #[test]
    fn query_tag_bar() {
        let tasks = load_tasks();
        let result = parse_and_filter("tag:bar", &tasks).unwrap();
        assert_eq!(count_by_content(&result, "task_with_tag_bar"), 1);
        assert_eq!(count_by_content(&result, "task_with_both_tags"), 1);
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn query_property_priority_equals_high() {
        let tasks = load_tasks();
        let result = parse_and_filter("property:priority=high", &tasks).unwrap();
        assert_eq!(count_by_content(&result, "task_with_property_prio"), 1);
        assert_eq!(count_by_content(&result, "task_with_tag_and_property"), 1);
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn query_tag_foo_and_property_priority_equals_high() {
        let tasks = load_tasks();
        let result = parse_and_filter("tag:foo AND property:priority=high", &tasks).unwrap();
        assert_eq!(count_by_content(&result, "task_with_tag_and_property"), 1);
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn query_tag_foo_or_tag_bar() {
        let tasks = load_tasks();
        let result = parse_and_filter("tag:foo OR tag:bar", &tasks).unwrap();
        assert_eq!(count_by_content(&result, "task_with_tag_foo"), 1);
        assert_eq!(count_by_content(&result, "task_with_tag_bar"), 1);
        assert_eq!(count_by_content(&result, "task_with_both_tags"), 1);
        assert_eq!(count_by_content(&result, "task_with_tag_and_property"), 1);
        assert_eq!(count_by_content(&result, "task_in_progress"), 1);
        assert_eq!(count_by_content(&result, "done_task"), 1);
        assert_eq!(result.len(), 6);
    }

    #[test]
    fn query_tag_foo_and_not_tag_bar() {
        let tasks = load_tasks();
        let result = parse_and_filter("tag:foo AND -tag:bar", &tasks).unwrap();
        assert_eq!(count_by_content(&result, "task_with_tag_foo"), 1);
        assert_eq!(count_by_content(&result, "task_with_tag_and_property"), 1);
        assert_eq!(count_by_content(&result, "task_in_progress"), 1);
        assert_eq!(count_by_content(&result, "done_task"), 1);
        assert_eq!(result.len(), 4);
        assert_eq!(count_by_content(&result, "task_with_both_tags"), 0);
    }

    #[test]
    fn query_tag_foo_and_property_priority_high_and_not_tag_foo_bar() {
        let tasks = load_tasks();
        let result =
            parse_and_filter("tag:foo AND property:priority=high AND -tag:foo_bar", &tasks)
                .unwrap();
        assert_eq!(count_by_content(&result, "task_with_tag_and_property"), 1);
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn query_state_todo() {
        let tasks = load_tasks();
        let result = parse_and_filter("state:TODO", &tasks).unwrap();
        assert_eq!(count_by_content(&result, "task_with_tag_foo"), 1);
        assert_eq!(count_by_content(&result, "task_with_tag_bar"), 1);
        assert_eq!(count_by_content(&result, "task_with_both_tags"), 1);
        assert_eq!(count_by_content(&result, "task_with_foo_bar_tag"), 1);
        assert_eq!(count_by_content(&result, "task_with_property_prio"), 1);
        assert_eq!(count_by_content(&result, "task_with_tag_and_property"), 1);
        assert_eq!(count_by_content(&result, "task_with_property_scheduled"), 1);
        assert_eq!(count_by_content(&result, "meeting_notes_task"), 1);
        assert_eq!(result.len(), 8);
    }

    #[test]
    fn query_nested_and_or() {
        let tasks = load_tasks();
        let result = parse_and_filter("(tag:foo OR tag:bar) AND state:TODO", &tasks).unwrap();
        assert_eq!(count_by_content(&result, "task_with_tag_foo"), 1);
        assert_eq!(count_by_content(&result, "task_with_tag_bar"), 1);
        assert_eq!(count_by_content(&result, "task_with_both_tags"), 1);
        assert_eq!(count_by_content(&result, "task_with_tag_and_property"), 1);
        assert_eq!(result.len(), 4);
        assert_eq!(count_by_content(&result, "task_in_progress"), 0);
        assert_eq!(count_by_content(&result, "done_task"), 0);
    }

    #[test]
    fn query_content_meeting() {
        let tasks = load_tasks();
        let result = parse_and_filter("content:meeting", &tasks).unwrap();
        assert_eq!(count_by_content(&result, "meeting_notes_task"), 1);
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn query_not_state_done() {
        let tasks = load_tasks();
        let result = parse_and_filter("-state:DONE", &tasks).unwrap();
        assert_eq!(count_by_content(&result, "done_task"), 0);
        assert_eq!(result.len(), 9);
    }

    #[test]
    fn query_property_scheduled_exists() {
        let tasks = load_tasks();
        let result = parse_and_filter("property:scheduled", &tasks).unwrap();
        assert_eq!(count_by_content(&result, "task_with_property_scheduled"), 1);
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn query_property_not_exists() {
        let tasks = load_tasks();
        let result = parse_and_filter("-property:scheduled", &tasks).unwrap();
        assert_eq!(count_by_content(&result, "task_with_property_scheduled"), 0);
        assert_eq!(result.len(), 9);
    }

    #[test]
    fn query_negated_group() {
        let tasks = load_tasks();
        let result = parse_and_filter("-(tag:foo AND tag:bar)", &tasks).unwrap();
        assert_eq!(count_by_content(&result, "task_with_both_tags"), 0);
        assert_eq!(result.len(), 9);
    }

    #[test]
    fn query_empty_result() {
        let tasks = load_tasks();
        let result = parse_and_filter("tag:nonexistent", &tasks).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn query_invalid_returns_error() {
        let tasks = load_tasks();
        let result = parse_and_filter("tag:", &tasks);
        assert!(result.is_err());
    }
}