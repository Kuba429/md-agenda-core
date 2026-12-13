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
    use crate::query::GrepStrategy;
    use crate::repository::MarkdownTaskRepository;
    use std::collections::HashSet;

    /// The titles a strategy's grep reaches, through the same path the CLI uses.
    fn titles(scenario: &str, strategy: &GrepStrategy) -> Vec<String> {
        MarkdownTaskRepository::new(&AgendaConfig::new(vault_path(scenario)))
            .load_tasks_for_query(strategy, false)
            .unwrap()
            .into_iter()
            .map(|task| task.title)
            .collect()
    }

    fn states(names: &[&str]) -> HashSet<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn basic_no_filter_returns_1_task() {
        assert_eq!(titles("basic", &GrepStrategy::All), vec!["task"]);
    }

    #[test]
    fn marker_spacing_does_not_hide_the_state() {
        assert_eq!(
            titles("marker-spacing", &GrepStrategy::All),
            vec!["one space", "two spaces", "a tab"]
        );
    }

    #[test]
    fn filter_state_next_returns_1_task() {
        let strategy = GrepStrategy::IncludeState {
            states: states(&["NEXT"]),
        };

        assert_eq!(titles("filter", &strategy), vec!["task2"]);
    }

    #[test]
    fn filter_exclude_next_returns_4_tasks() {
        let strategy = GrepStrategy::ExcludeState {
            exclude: states(&["NEXT"]),
        };

        assert_eq!(
            titles("filter", &strategy).len(),
            4,
            "every TODO task, nested ones included"
        );
    }
}

#[cfg(test)]
mod task_grep_property {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::query::GrepStrategy;
    use crate::repository::MarkdownTaskRepository;

    fn titles(property: &str) -> Vec<String> {
        let strategy = GrepStrategy::Property {
            property: property.to_string(),
        };
        MarkdownTaskRepository::new(&AgendaConfig::new(vault_path("filter")))
            .load_tasks_for_query(&strategy, false)
            .unwrap()
            .into_iter()
            .map(|task| task.title)
            .collect()
    }

    #[test]
    fn filter_property_scheduled_returns_1_task() {
        assert_eq!(titles("scheduled"), vec!["task3"]);
    }

    #[test]
    fn filter_property_scheduled_value_returns_1_task() {
        assert_eq!(titles("scheduled=2025-04-20"), vec!["task3"]);
    }

    #[test]
    fn filter_property_scheduled_value_no_match_returns_0_tasks() {
        assert!(titles("scheduled=2025-04-21").is_empty());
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
        let repo = MarkdownTaskRepository::new(&config);
        repo.load_all_tasks(false).unwrap()
    }

    fn count_by_title(tasks: &[crate::task::Task], title: &str) -> usize {
        tasks.iter().filter(|t| t.title.contains(title)).count()
    }

    #[test]
    fn query_tag_foo() {
        let tasks = load_tasks();
        let result = parse_and_filter("tag:foo", &tasks).unwrap();
        assert_eq!(count_by_title(&result, "task_with_tag_foo"), 1);
        assert_eq!(count_by_title(&result, "task_with_both_tags"), 1);
        assert_eq!(count_by_title(&result, "task_with_tag_and_property"), 1);
        assert_eq!(count_by_title(&result, "task_in_progress"), 1);
        assert_eq!(count_by_title(&result, "done_task"), 1);
        assert_eq!(result.len(), 5);
    }

    #[test]
    fn query_tag_bar() {
        let tasks = load_tasks();
        let result = parse_and_filter("tag:bar", &tasks).unwrap();
        assert_eq!(count_by_title(&result, "task_with_tag_bar"), 1);
        assert_eq!(count_by_title(&result, "task_with_both_tags"), 1);
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn query_property_priority_equals_high() {
        let tasks = load_tasks();
        let result = parse_and_filter("property:priority=high", &tasks).unwrap();
        assert_eq!(count_by_title(&result, "task_with_property_prio"), 1);
        assert_eq!(count_by_title(&result, "task_with_tag_and_property"), 1);
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn query_tag_foo_and_property_priority_equals_high() {
        let tasks = load_tasks();
        let result = parse_and_filter("tag:foo AND property:priority=high", &tasks).unwrap();
        assert_eq!(count_by_title(&result, "task_with_tag_and_property"), 1);
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn query_tag_foo_or_tag_bar() {
        let tasks = load_tasks();
        let result = parse_and_filter("tag:foo OR tag:bar", &tasks).unwrap();
        assert_eq!(count_by_title(&result, "task_with_tag_foo"), 1);
        assert_eq!(count_by_title(&result, "task_with_tag_bar"), 1);
        assert_eq!(count_by_title(&result, "task_with_both_tags"), 1);
        assert_eq!(count_by_title(&result, "task_with_tag_and_property"), 1);
        assert_eq!(count_by_title(&result, "task_in_progress"), 1);
        assert_eq!(count_by_title(&result, "done_task"), 1);
        assert_eq!(result.len(), 6);
    }

    #[test]
    fn query_tag_foo_and_not_tag_bar() {
        let tasks = load_tasks();
        let result = parse_and_filter("tag:foo AND -tag:bar", &tasks).unwrap();
        assert_eq!(count_by_title(&result, "task_with_tag_foo"), 1);
        assert_eq!(count_by_title(&result, "task_with_tag_and_property"), 1);
        assert_eq!(count_by_title(&result, "task_in_progress"), 1);
        assert_eq!(count_by_title(&result, "done_task"), 1);
        assert_eq!(result.len(), 4);
        assert_eq!(count_by_title(&result, "task_with_both_tags"), 0);
    }

    #[test]
    fn query_tag_foo_and_property_priority_high_and_not_tag_foo_bar() {
        let tasks = load_tasks();
        let result = parse_and_filter(
            "tag:foo AND property:priority=high AND -tag:foo_bar",
            &tasks,
        )
        .unwrap();
        assert_eq!(count_by_title(&result, "task_with_tag_and_property"), 1);
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn query_state_todo() {
        let tasks = load_tasks();
        let result = parse_and_filter("state:TODO", &tasks).unwrap();
        assert_eq!(count_by_title(&result, "task_with_tag_foo"), 1);
        assert_eq!(count_by_title(&result, "task_with_tag_bar"), 1);
        assert_eq!(count_by_title(&result, "task_with_both_tags"), 1);
        assert_eq!(count_by_title(&result, "task_with_foo_bar_tag"), 1);
        assert_eq!(count_by_title(&result, "task_with_property_prio"), 1);
        assert_eq!(count_by_title(&result, "task_with_tag_and_property"), 1);
        assert_eq!(count_by_title(&result, "task_with_property_scheduled"), 1);
        assert_eq!(count_by_title(&result, "meeting_notes_task"), 1);
        assert_eq!(count_by_title(&result, "task_with_scheduled_time"), 1);
        assert_eq!(result.len(), 9);
    }

    #[test]
    fn query_nested_and_or() {
        let tasks = load_tasks();
        let result = parse_and_filter("(tag:foo OR tag:bar) AND state:TODO", &tasks).unwrap();
        assert_eq!(count_by_title(&result, "task_with_tag_foo"), 1);
        assert_eq!(count_by_title(&result, "task_with_tag_bar"), 1);
        assert_eq!(count_by_title(&result, "task_with_both_tags"), 1);
        assert_eq!(count_by_title(&result, "task_with_tag_and_property"), 1);
        assert_eq!(result.len(), 4);
        assert_eq!(count_by_title(&result, "task_in_progress"), 0);
        assert_eq!(count_by_title(&result, "done_task"), 0);
    }

    #[test]
    fn query_title_meeting() {
        let tasks = load_tasks();
        let result = parse_and_filter("title:meeting", &tasks).unwrap();
        assert_eq!(count_by_title(&result, "meeting_notes_task"), 1);
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn query_not_state_done() {
        let tasks = load_tasks();
        let result = parse_and_filter("-state:DONE", &tasks).unwrap();
        assert_eq!(count_by_title(&result, "done_task"), 0);
        assert_eq!(result.len(), 10);
    }

    #[test]
    fn query_property_scheduled_exists() {
        let tasks = load_tasks();
        let result = parse_and_filter("property:scheduled", &tasks).unwrap();
        assert_eq!(count_by_title(&result, "task_with_property_scheduled"), 1);
        assert_eq!(count_by_title(&result, "task_with_scheduled_time"), 1);
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn query_property_date_matches_datetime() {
        let tasks = load_tasks();
        let result = parse_and_filter("property:scheduled=2024-01-15", &tasks).unwrap();
        assert_eq!(count_by_title(&result, "task_with_property_scheduled"), 1);
        assert_eq!(count_by_title(&result, "task_with_scheduled_time"), 1);
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn query_property_datetime_exact_match() {
        let tasks = load_tasks();
        let result = parse_and_filter("property:scheduled=2024-01-15T10:30", &tasks).unwrap();
        assert_eq!(count_by_title(&result, "task_with_scheduled_time"), 1);
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn query_property_not_exists() {
        let tasks = load_tasks();
        let result = parse_and_filter("-property:scheduled", &tasks).unwrap();
        assert_eq!(count_by_title(&result, "task_with_property_scheduled"), 0);
        assert_eq!(result.len(), 9);
    }

    #[test]
    fn query_negated_group() {
        let tasks = load_tasks();
        let result = parse_and_filter("-(tag:foo AND tag:bar)", &tasks).unwrap();
        assert_eq!(count_by_title(&result, "task_with_both_tags"), 0);
        assert_eq!(result.len(), 10);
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

#[cfg(test)]
mod query_file {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::query::parse_and_filter;
    use crate::repository::MarkdownTaskRepository;

    fn titles(query: &str) -> Vec<String> {
        let config = AgendaConfig::new(vault_path("query-file"));
        let tasks = MarkdownTaskRepository::new(&config)
            .load_all_tasks(false)
            .unwrap();
        let mut titles: Vec<String> = parse_and_filter(query, &tasks)
            .unwrap()
            .into_iter()
            .map(|task| task.title)
            .collect();
        titles.sort();
        titles
    }

    #[test]
    fn a_file_answers_its_own_tasks() {
        assert_eq!(titles("file:inbox.md"), vec!["inbox_done", "inbox_task"]);
    }

    #[test]
    fn a_file_in_a_folder_combines_with_the_rest_of_the_query() {
        assert_eq!(
            titles("file:notes/daily.md AND state:TODO"),
            vec!["daily_task"]
        );
    }

    #[test]
    fn a_negated_file_answers_everything_outside_it() {
        assert_eq!(
            titles("-file:inbox.md"),
            vec!["daily_task", "daily_waiting"]
        );
    }

    #[test]
    fn a_path_is_matched_whole() {
        assert!(titles("file:daily.md").is_empty());
    }
}

#[cfg(test)]
mod query_uid {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::query::{Include, Query};

    fn titles(query: &str) -> Vec<String> {
        let config = AgendaConfig::new(vault_path("query-uid"));
        let tasks = Query::prepare(&config, query)
            .unwrap()
            .tasks(&Include::default())
            .unwrap();
        let mut titles: Vec<String> = tasks.into_iter().map(|task| task.title).collect();
        titles.sort();
        titles
    }

    #[test]
    fn several_ids_answer_in_one_query() {
        assert_eq!(titles("uid:1 OR uid:3"), vec!["first", "third"]);
    }

    #[test]
    fn a_plain_bullet_wearing_an_id_is_not_a_task() {
        assert!(titles("uid:4").is_empty());
    }

    #[test]
    fn an_id_nothing_wears_answers_nothing() {
        assert!(titles("uid:9").is_empty());
    }
}

#[cfg(test)]
mod query_parent {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::query::{Include, Query};

    fn titles(query: &str) -> Vec<String> {
        let config = AgendaConfig::new(vault_path("query-parent"));
        let tasks = Query::prepare(&config, query)
            .unwrap()
            .tasks(&Include::default())
            .unwrap();
        let mut titles: Vec<String> = tasks.into_iter().map(|task| task.title).collect();
        titles.sort();
        titles
    }

    #[test]
    fn answers_only_direct_children() {
        assert_eq!(titles("parent:1"), vec!["plant", "weed"]);
    }

    #[test]
    fn sits_inside_an_or() {
        assert_eq!(
            titles("parent:1 OR tag:garden"),
            vec!["paint", "plant", "weed"]
        );
    }

    #[test]
    fn narrows_with_and() {
        assert_eq!(titles("parent:1 AND -state:DONE"), vec!["weed"]);
    }

    #[test]
    fn negates() {
        assert!(titles("-parent:1 AND state:DONE").is_empty());
    }

    #[test]
    fn an_id_nothing_wears_answers_nothing() {
        assert!(titles("parent:9").is_empty());
    }
}

#[cfg(test)]
mod query_grep_strategy {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::query::{GrepStrategy, Include, Query, filter_tasks, parse_query};
    use crate::repository::MarkdownTaskRepository;
    use std::collections::HashSet;

    fn load_via_strategy(strategy: &GrepStrategy) -> Vec<crate::task::Task> {
        let config = AgendaConfig::new(vault_path("query"));
        let repo = MarkdownTaskRepository::new(&config);
        repo.load_tasks_for_query(strategy, false).unwrap()
    }

    fn end_to_end(query: &str) -> Vec<crate::task::Task> {
        let config = AgendaConfig::new(vault_path("query"));
        Query::prepare(&config, query)
            .unwrap()
            .tasks(&Include::default())
            .unwrap()
    }

    fn count_by_title(tasks: &[crate::task::Task], title: &str) -> usize {
        tasks.iter().filter(|t| t.title.contains(title)).count()
    }

    #[test]
    fn strategy_tag_returns_tagged_tasks() {
        let strategy = GrepStrategy::Tag {
            tag: "foo".to_string(),
        };
        let tasks = load_via_strategy(&strategy);
        let filtered = {
            let expr = parse_query("tag:foo").unwrap();
            filter_tasks(&expr, &tasks)
        };
        assert_eq!(filtered.len(), 5);
        assert_eq!(count_by_title(&filtered, "task_with_tag_foo"), 1);
    }

    #[test]
    fn strategy_multitag_returns_or_tagged_tasks() {
        let strategy = GrepStrategy::MultiTag {
            tags: vec!["foo".to_string(), "bar".to_string()],
        };
        let tasks = load_via_strategy(&strategy);
        let filtered = {
            let expr = parse_query("tag:foo OR tag:bar").unwrap();
            filter_tasks(&expr, &tasks)
        };
        assert_eq!(filtered.len(), 6);
    }

    #[test]
    fn strategy_include_state_returns_state_tasks() {
        let mut states = HashSet::new();
        states.insert("TODO".to_string());
        let strategy = GrepStrategy::IncludeState { states };
        let tasks = load_via_strategy(&strategy);
        let all_todo = tasks.iter().all(|t| t.state == "TODO");
        assert!(all_todo);
        assert!(tasks.len() >= 8);
    }

    #[test]
    fn strategy_exclude_state_excludes() {
        let mut exclude = HashSet::new();
        exclude.insert("DONE".to_string());
        let strategy = GrepStrategy::ExcludeState { exclude };
        let tasks = load_via_strategy(&strategy);
        assert!(tasks.iter().all(|t| t.state != "DONE"));
        assert!(tasks.iter().all(|t| t.state != "CANCELLED"));
    }

    #[test]
    fn strategy_property_returns_matching_tasks() {
        let strategy = GrepStrategy::Property {
            property: "priority=high".to_string(),
        };
        let tasks = load_via_strategy(&strategy);
        assert!(tasks.len() >= 2);
        assert!(
            tasks
                .iter()
                .any(|t| t.title.contains("task_with_property_prio"))
        );
        assert!(
            tasks
                .iter()
                .any(|t| t.title.contains("task_with_tag_and_property"))
        );
    }

    #[test]
    fn strategy_all_returns_everything() {
        let strategy = GrepStrategy::All;
        let tasks = load_via_strategy(&strategy);
        assert_eq!(tasks.len(), 11);
    }

    #[test]
    fn analyze_end_to_end_tag_and_property() {
        let result = end_to_end("tag:foo AND property:priority=high");
        assert_eq!(result.len(), 1);
        assert!(result[0].title.contains("task_with_tag_and_property"));
    }

    #[test]
    fn analyze_end_to_end_or_tags() {
        let result = end_to_end("tag:foo OR tag:bar");
        assert_eq!(result.len(), 6);
    }
}

#[cfg(test)]
mod query_week_view {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::query::{Include, Query};

    const WEEK_QUERY: &str = "(-state:DONE AND -state:ARCHIVED) OR (property:scheduled=2026-07-06 OR property:scheduled=2026-07-07)";

    fn run_query(query: &str) -> Vec<crate::task::Task> {
        let config = AgendaConfig::new(vault_path("query-week"));
        Query::prepare(&config, query)
            .unwrap()
            .tasks(&Include::default())
            .unwrap()
    }

    fn titles(tasks: &[crate::task::Task]) -> Vec<String> {
        tasks.iter().map(|t| t.title.clone()).collect()
    }

    #[test]
    fn week_query_returns_every_open_task_not_just_the_first_day() {
        let result = run_query(WEEK_QUERY);
        let titles = titles(&result);

        assert!(titles.contains(&"open_unscheduled".to_string()));
        assert!(titles.contains(&"open_scheduled_day1".to_string()));
        assert!(titles.contains(&"open_scheduled_day2".to_string()));
        assert!(titles.contains(&"open_scheduled_outside_week".to_string()));
    }

    #[test]
    fn week_query_returns_closed_tasks_scheduled_on_a_visible_day() {
        let result = run_query(WEEK_QUERY);
        assert!(titles(&result).contains(&"done_scheduled_day2".to_string()));
    }

    #[test]
    fn week_query_excludes_tasks_matched_by_neither_branch() {
        let result = run_query(WEEK_QUERY);
        let titles = titles(&result);

        assert!(!titles.contains(&"done_unscheduled".to_string()));
        assert!(!titles.contains(&"archived_scheduled_outside_week".to_string()));
        assert_eq!(result.len(), 5);
    }
}

#[cfg(test)]
mod parent_children {
    use super::scenarios::*;
    use crate::config::AgendaConfig;

    #[test]
    fn returns_direct_children() {
        let config = AgendaConfig::new(vault_path("parent-basic"));
        let children = crate::repository::MarkdownTaskRepository::new(&config)
            .children(&crate::test_support::at("file.md:1"));
        assert_eq!(children.len(), 2, "should return 2 direct children");
        assert!(children.iter().any(|c| c.title == "child1"));
        assert!(children.iter().any(|c| c.title == "child2"));
        assert!(
            children
                .iter()
                .all(|c| c.parent == Some("file.md:1".to_string()))
        );
    }

    #[test]
    fn does_not_include_parent_or_siblings() {
        let config = AgendaConfig::new(vault_path("parent-basic"));
        let children = crate::repository::MarkdownTaskRepository::new(&config)
            .children(&crate::test_support::at("file.md:1"));
        assert!(children.iter().all(|c| c.title != "parent_task"));
        assert!(children.iter().all(|c| c.title != "other_task"));
    }

    #[test]
    fn parent_filter_state_done() {
        let config = AgendaConfig::new(vault_path("parent-basic"));
        let children = crate::repository::MarkdownTaskRepository::new(&config)
            .children(&crate::test_support::at("file.md:1"));
        let done: Vec<_> = children.into_iter().filter(|c| c.state == "DONE").collect();
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].title, "child2");
    }

    #[test]
    fn returns_all_children_with_tags() {
        let config = AgendaConfig::new(vault_path("parent-filtered"));
        let children = crate::repository::MarkdownTaskRepository::new(&config)
            .children(&crate::test_support::at("file.md:1"));
        assert_eq!(children.len(), 4, "should return 4 children");
    }

    #[test]
    fn parent_filter_tag() {
        let config = AgendaConfig::new(vault_path("parent-filtered"));
        let children = crate::repository::MarkdownTaskRepository::new(&config)
            .children(&crate::test_support::at("file.md:1"));
        let bug: Vec<_> = children
            .into_iter()
            .filter(|c| c.tags.contains(&"bug".to_string()))
            .collect();
        assert_eq!(bug.len(), 1);
        assert_eq!(bug[0].title, "child_bug");
    }

    #[test]
    fn parent_nested_returns_only_direct_children() {
        let config = AgendaConfig::new(vault_path("parent-nested"));
        let children = crate::repository::MarkdownTaskRepository::new(&config)
            .children(&crate::test_support::at("file.md:2"));
        assert_eq!(children.len(), 2, "should return 2 direct children");
        assert!(
            children
                .iter()
                .all(|c| c.title == "child1" || c.title == "child2")
        );
    }

    #[test]
    fn parent_nested_does_not_include_siblings() {
        let config = AgendaConfig::new(vault_path("parent-nested"));
        let children = crate::repository::MarkdownTaskRepository::new(&config)
            .children(&crate::test_support::at("file.md:2"));
        assert!(children.iter().all(|c| c.title != "parent_sibling"));
        assert!(children.iter().all(|c| c.title != "grandparent"));
    }

    #[test]
    fn parent_no_children_returns_empty() {
        let config = AgendaConfig::new(vault_path("parent-no-children"));
        let children = crate::repository::MarkdownTaskRepository::new(&config)
            .children(&crate::test_support::at("file.md:1"));
        assert!(children.is_empty());
    }

    #[test]
    fn parent_mixed_ignores_non_task_lines() {
        let config = AgendaConfig::new(vault_path("parent-mixed"));
        let children = crate::repository::MarkdownTaskRepository::new(&config)
            .children(&crate::test_support::at("file.md:1"));
        assert_eq!(
            children.len(),
            2,
            "should return 2 children, not non-task lines"
        );
        assert!(children.iter().any(|c| c.title == "child1"));
        assert!(children.iter().any(|c| c.title == "child2"));
        assert!(
            children
                .iter()
                .all(|c| c.state == "TODO" || c.state == "DONE")
        );
    }
}

#[cfg(test)]
mod include_children {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::repository::MarkdownTaskRepository;

    fn load_all(scenario: &str) -> Vec<crate::task::Task> {
        let config = AgendaConfig::new(vault_path(scenario));
        let repo = MarkdownTaskRepository::new(&config);
        repo.load_all_tasks(false).unwrap()
    }

    #[test]
    fn basic_includes_direct_children() {
        let tasks = load_all("include-children-basic");
        let mut matched: Vec<_> = tasks.into_iter().filter(|t| t.title == "parent").collect();
        for task in &mut matched {
            *task = crate::repository::MarkdownTaskRepository::new(&AgendaConfig::new(vault_path(
                "include-children-basic",
            )))
            .tree(&crate::test_support::at(&task.id));
        }
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].children.len(), 2);
        assert!(matched[0].children.iter().any(|c| c.title == "child1"));
        assert!(matched[0].children.iter().any(|c| c.title == "child2"));
    }

    #[test]
    fn basic_done_children_included() {
        let tasks = load_all("include-children-basic");
        let mut matched: Vec<_> = tasks.into_iter().filter(|t| t.title == "parent").collect();
        for task in &mut matched {
            *task = crate::repository::MarkdownTaskRepository::new(&AgendaConfig::new(vault_path(
                "include-children-basic",
            )))
            .tree(&crate::test_support::at(&task.id));
        }
        assert!(matched[0].children.iter().any(|c| c.state == "DONE"));
    }

    #[test]
    fn nested_preserves_hierarchy() {
        let mut matched = load_all("include-children-nested");
        for task in &mut matched {
            *task = crate::repository::MarkdownTaskRepository::new(&AgendaConfig::new(vault_path(
                "include-children-nested",
            )))
            .tree(&crate::test_support::at(&task.id));
        }
        let gp = matched.iter().find(|t| t.title == "grandparent").unwrap();
        assert_eq!(gp.children.len(), 1);
        assert_eq!(gp.children[0].title, "parent");
        assert_eq!(gp.children[0].children.len(), 1);
        assert_eq!(gp.children[0].children[0].title, "child");
    }

    #[test]
    fn nested_dedup_removes_children_from_root() {
        let tasks = load_all("include-children-nested");
        // simulate filtering — no filter, all tasks matched
        let mut matched: Vec<_> = tasks;
        for task in &mut matched {
            *task = crate::repository::MarkdownTaskRepository::new(&AgendaConfig::new(vault_path(
                "include-children-nested",
            )))
            .tree(&crate::test_support::at(&task.id));
        }

        // collect child IDs
        let mut child_ids = std::collections::HashSet::new();
        fn collect(c: &crate::task::Task, ids: &mut std::collections::HashSet<String>) {
            for child in &c.children {
                ids.insert(child.id.clone());
                collect(child, ids);
            }
        }
        for t in &matched {
            collect(t, &mut child_ids);
        }

        // dedup
        matched.retain(|t| !child_ids.contains(&t.id));
        assert_eq!(matched.len(), 2); // grandparent and other remain
        assert!(matched.iter().any(|t| t.title == "grandparent"));
        assert!(matched.iter().any(|t| t.title == "other"));
    }

    #[test]
    fn filtered_only_matched_tasks_get_children() {
        let config = AgendaConfig::new(vault_path("include-children-filtered"));
        let tasks = load_all("include-children-filtered");
        let mut matched: Vec<_> = tasks
            .into_iter()
            .filter(|t| t.tags.iter().any(|tag| tag == "bug"))
            .collect();
        for task in &mut matched {
            *task = crate::repository::MarkdownTaskRepository::new(&config)
                .tree(&crate::test_support::at(&task.id));
        }
        // only tasks with #bug get children
        assert!(
            matched
                .iter()
                .any(|t| t.title == "parent" && t.children.len() == 2)
        );
        assert!(
            matched
                .iter()
                .any(|t| t.title == "other" && t.children.len() == 1)
        );
        assert!(matched.iter().all(|t| t.title != "unrelated"));
    }

    #[test]
    fn filtered_children_include_all_states() {
        let config = AgendaConfig::new(vault_path("include-children-filtered"));
        let tasks = load_all("include-children-filtered");
        let mut matched: Vec<_> = tasks
            .into_iter()
            .filter(|t| t.tags.iter().any(|tag| tag == "bug"))
            .collect();
        for task in &mut matched {
            *task = crate::repository::MarkdownTaskRepository::new(&config)
                .tree(&crate::test_support::at(&task.id));
        }
        let parent = matched.iter().find(|t| t.title == "parent").unwrap();
        // children include DONE tasks even though filter affected parent matching
        assert!(parent.children.iter().any(|c| c.state == "DONE"));
    }
}

#[cfg(test)]
mod task_set_body {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::task_edit::{TaskFields, task_set_fields};

    #[test]
    fn test_set_body_replaces_existing_body() {
        let vault = vault_path("set-body");
        let tasks_file = vault.join("tasks.md");
        let original = std::fs::read_to_string(&tasks_file).unwrap();

        let config = AgendaConfig::new(vault);
        let task_id = "tasks.md:1";

        let result = task_set_fields(
            &config,
            &crate::test_support::at(task_id),
            &TaskFields {
                body: Some("replaced body"),
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(result.body, "replaced body");

        std::fs::write(&tasks_file, original).unwrap();
    }

    #[test]
    fn test_set_body_on_task_without_body() {
        let vault = vault_path("set-body");
        let tasks_file = vault.join("tasks.md");
        let original = std::fs::read_to_string(&tasks_file).unwrap();

        let config = AgendaConfig::new(vault.clone());
        let task_id = "tasks.md:5";

        let result = task_set_fields(
            &config,
            &crate::test_support::at(task_id),
            &TaskFields {
                body: Some("added body"),
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(result.body, "added body");
        assert_eq!(result.title, "task without body");

        std::fs::write(&tasks_file, original).unwrap();
    }

    #[test]
    fn test_set_body_multi_line() {
        let vault = vault_path("set-body");
        let tasks_file = vault.join("tasks.md");
        let original = std::fs::read_to_string(&tasks_file).unwrap();

        let config = AgendaConfig::new(vault.clone());
        let task_id = "tasks.md:1";

        let result = task_set_fields(
            &config,
            &crate::test_support::at(task_id),
            &TaskFields {
                body: Some("line one\nline two"),
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(result.body, "line one\nline two");

        std::fs::write(&tasks_file, original).unwrap();
    }
}

#[cfg(test)]
mod include_body {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::repository::MarkdownTaskRepository;

    fn load(include_body: bool) -> Vec<crate::task::Task> {
        let config = AgendaConfig::new(vault_path("include-body"));
        let repo = MarkdownTaskRepository::new(&config);
        repo.load_all_tasks(include_body).unwrap()
    }

    #[test]
    fn test_include_body_populates_body() {
        let tasks = load(true);
        let with_body = tasks.iter().find(|t| t.title == "task with body").unwrap();
        assert_eq!(with_body.body, "First body line\nSecond body line");

        let without_body = tasks
            .iter()
            .find(|t| t.title == "task without body")
            .unwrap();
        assert_eq!(without_body.body, "");
    }

    #[test]
    fn test_without_include_body_leaves_body_empty() {
        let tasks = load(false);
        let with_body = tasks.iter().find(|t| t.title == "task with body").unwrap();
        assert_eq!(with_body.body, "");
    }
}

#[cfg(test)]
mod body_blank_lines {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::repository::MarkdownTaskRepository;
    use crate::task_edit::{TaskFields, task_set_fields};

    fn load() -> Vec<crate::task::Task> {
        let config = AgendaConfig::new(vault_path("body-blank-lines"));
        let repo = MarkdownTaskRepository::new(&config);
        repo.load_all_tasks(true).unwrap()
    }

    #[test]
    fn test_blank_line_inside_body_is_kept() {
        let tasks = load();
        let task = tasks
            .iter()
            .find(|t| t.title == "paragraphed task")
            .unwrap();
        assert_eq!(task.body, "first paragraph\n\nsecond paragraph");
    }

    #[test]
    fn test_trailing_blank_line_is_not_body() {
        let tasks = load();
        let task = tasks.iter().find(|t| t.title == "next task").unwrap();
        assert_eq!(task.body, "its body");
    }

    #[test]
    fn test_set_body_drains_across_blank_lines() {
        let vault = vault_path("body-blank-lines");
        let tasks_file = vault.join("tasks.md");
        let original = std::fs::read_to_string(&tasks_file).unwrap();

        let config = AgendaConfig::new(vault);
        // The paragraphed task, whose body spans a blank line.
        let result = task_set_fields(
            &config,
            &crate::test_support::at("tasks.md:1"),
            &TaskFields {
                body: Some("replaced"),
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(result.body, "replaced");

        // The old body (both paragraphs and the blank between them) is gone —
        // no orphaned "second paragraph" left behind — and the next task is
        // still intact directly below.
        let written = std::fs::read_to_string(&tasks_file).unwrap();
        assert!(!written.contains("second paragraph"), "{}", written);
        assert!(!written.contains("first paragraph"), "{}", written);
        assert!(written.contains("* TODO next task"), "{}", written);

        std::fs::write(&tasks_file, original).unwrap();
    }

    #[test]
    fn test_set_body_roundtrips_blank_lines() {
        let vault = vault_path("body-blank-lines");
        let tasks_file = vault.join("tasks.md");
        let original = std::fs::read_to_string(&tasks_file).unwrap();

        let config = AgendaConfig::new(vault);
        task_set_fields(
            &config,
            &crate::test_support::at("tasks.md:1"),
            &TaskFields {
                body: Some("para one\n\npara two"),
                ..Default::default()
            },
        )
        .unwrap();

        let tasks = load();
        let task = tasks
            .iter()
            .find(|t| t.title == "paragraphed task")
            .unwrap();
        assert_eq!(task.body, "para one\n\npara two");

        std::fs::write(&tasks_file, original).unwrap();
    }
}

#[cfg(test)]
mod include_ancestors {
    use super::scenarios::*;
    use crate::cli::handle_get_filtered_tasks;
    use crate::config::AgendaConfig;
    use crate::task::Task;

    fn get_ancestors(
        scenario: &str,
        title: Option<&str>,
        tag: Option<&str>,
        property: Option<(&str, &str)>,
        query: Option<&str>,
        include_children: bool,
    ) -> Vec<Task> {
        let config = AgendaConfig::new(vault_path(scenario));
        let terms: Vec<String> = [
            title.map(|t| format!("title:\"{}\"", t)),
            tag.map(|t| format!("tag:{}", t)),
            property.map(|(k, v)| format!("property:{}={}", k, v)),
            query.map(|q| format!("({})", q)),
        ]
        .into_iter()
        .flatten()
        .collect();
        let query = if terms.is_empty() {
            None
        } else {
            Some(terms.join(" AND "))
        };
        let result = crate::cli::answer(handle_get_filtered_tasks(
            &config,
            &query,
            &None,
            include_children,
            true,
            false,
        ));
        serde_json::from_value(result).unwrap()
    }

    #[test]
    fn basic_child_includes_parent_as_root() {
        let parsed = get_ancestors(
            "include-ancestors-basic",
            Some("child"),
            None,
            None,
            None,
            false,
        );

        assert_eq!(parsed.len(), 1, "should have exactly 1 root (the parent)");
        assert_eq!(parsed[0].title, "parent", "root should be the parent");
        assert_eq!(parsed[0].children.len(), 1, "parent should have 1 child");
        assert_eq!(parsed[0].children[0].title, "child");
        assert!(
            parsed[0].parent.is_none(),
            "parent should have no parent (root)"
        );
        assert_eq!(
            parsed[0].children[0].parent.as_deref(),
            Some("file.md:1"),
            "child should reference parent id"
        );
    }

    #[test]
    fn nested_child_includes_full_ancestor_tree() {
        let parsed = get_ancestors(
            "include-ancestors-nested",
            Some("child"),
            None,
            None,
            None,
            false,
        );

        assert_eq!(
            parsed.len(),
            1,
            "should have exactly 1 root (the grandparent)"
        );
        assert_eq!(parsed[0].title, "grandparent");
        assert!(parsed[0].parent.is_none(), "grandparent is root");
        assert_eq!(parsed[0].children.len(), 1);
        let parent = &parsed[0].children[0];
        assert_eq!(parent.title, "parent");
        assert_eq!(parent.children.len(), 1);
        assert_eq!(parent.children[0].title, "child");
        assert!(
            parent.children[0].children.is_empty(),
            "leaf child has no children"
        );
    }

    #[test]
    fn root_task_unchanged() {
        let parsed = get_ancestors(
            "include-ancestors-nested",
            Some("grandparent"),
            None,
            None,
            None,
            false,
        );

        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title, "grandparent");
        assert!(
            parsed[0].children.is_empty(),
            "grandparent has no ancestors so no tree built"
        );
    }

    #[test]
    fn parent_matched_directly_is_root() {
        let parsed = get_ancestors(
            "include-ancestors-basic",
            Some("parent"),
            None,
            None,
            None,
            false,
        );

        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title, "parent");
        assert!(
            parsed[0].children.is_empty(),
            "no children resolved without --include-children"
        );
    }

    #[test]
    fn intermediate_task_has_parent_as_ancestor() {
        let parsed = get_ancestors(
            "include-ancestors-nested",
            Some("parent"),
            None,
            None,
            None,
            false,
        );

        assert_eq!(parsed.len(), 1, "should have 1 root (grandparent)");
        assert_eq!(parsed[0].title, "grandparent");
        assert_eq!(
            parsed[0].children.len(),
            1,
            "grandparent should have parent as child"
        );
        assert_eq!(parsed[0].children[0].title, "parent");
        assert!(
            parsed[0].children[0].children.is_empty(),
            "parent has no descendants matched"
        );
    }

    #[test]
    fn siblings_only_matched_child_under_parent() {
        let parsed = get_ancestors(
            "include-ancestors-siblings",
            Some("child_a"),
            None,
            None,
            None,
            false,
        );

        assert_eq!(parsed.len(), 1, "should have exactly 1 root (parent)");
        assert_eq!(parsed[0].title, "parent");
        assert_eq!(
            parsed[0].children.len(),
            1,
            "parent should have only matched child"
        );
        assert_eq!(parsed[0].children[0].title, "child_a");
    }

    #[test]
    fn multiple_matches_under_same_parent() {
        let parsed = get_ancestors("include-ancestors-siblings", None, None, None, None, false);

        let children_found: Vec<&str> = parsed
            .iter()
            .flat_map(|t| t.children.iter().map(|c| c.title.as_str()))
            .collect();
        assert!(
            children_found.contains(&"child_a"),
            "child_a should appear as child of root"
        );
        assert!(
            children_found.contains(&"child_b"),
            "child_b should appear as child of root"
        );
    }

    #[test]
    fn property_filter_brings_ancestor_into_root() {
        let parsed = get_ancestors(
            "include-ancestors-with-properties",
            None,
            None,
            Some(("doneAt", "2026-06-10")),
            None,
            false,
        );

        let root_titles: Vec<&str> = parsed.iter().map(|t| t.title.as_str()).collect();
        assert!(root_titles.contains(&"project"), "project should be a root");
        assert!(
            root_titles.contains(&"standalone"),
            "standalone should be a root"
        );

        let project = parsed.iter().find(|t| t.title == "project").unwrap();
        assert_eq!(
            project.children.len(),
            2,
            "project should have 2 done children"
        );
        let child_titles: std::collections::HashSet<&str> =
            project.children.iter().map(|c| c.title.as_str()).collect();
        assert!(child_titles.contains("task_a"));
        assert!(child_titles.contains("task_b"));
    }

    #[test]
    fn standalone_task_no_ancestors_unchanged() {
        let parsed = get_ancestors(
            "include-ancestors-siblings",
            Some("standalone"),
            None,
            None,
            None,
            false,
        );

        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title, "standalone");
        assert!(parsed[0].parent.is_none(), "standalone has no parent");
        assert!(parsed[0].children.is_empty(), "standalone has no children");
    }

    #[test]
    fn include_ancestors_with_include_children() {
        let parsed = get_ancestors(
            "include-ancestors-nested",
            Some("child"),
            None,
            None,
            None,
            true,
        );

        assert_eq!(parsed.len(), 1, "should have 1 root (grandparent)");
        assert_eq!(parsed[0].title, "grandparent");
        assert_eq!(parsed[0].children.len(), 1);
        assert_eq!(parsed[0].children[0].title, "parent");
        assert_eq!(parsed[0].children[0].children.len(), 1);
        assert_eq!(parsed[0].children[0].children[0].title, "child");
    }

    #[test]
    fn parent_ids_are_correct_in_tree() {
        let parsed = get_ancestors(
            "include-ancestors-nested",
            Some("child"),
            None,
            None,
            None,
            false,
        );

        let gp = &parsed[0];
        assert_eq!(gp.title, "grandparent");
        assert!(gp.parent.is_none());

        let par = &gp.children[0];
        assert_eq!(par.title, "parent");
        assert_eq!(par.parent.as_deref(), Some(gp.id.as_str()));

        let ch = &par.children[0];
        assert_eq!(ch.title, "child");
        assert_eq!(ch.parent.as_deref(), Some(par.id.as_str()));
    }

    #[test]
    fn ancestor_flag_marks_ancestors_not_matched() {
        let parsed = get_ancestors(
            "include-ancestors-basic",
            Some("child"),
            None,
            None,
            None,
            false,
        );

        let parent = &parsed[0];
        assert!(parent._ancestor, "parent should be marked as ancestor");
        assert!(
            !parent.children[0]._ancestor,
            "matched child should not be marked as ancestor"
        );
    }

    #[test]
    fn ancestor_flag_in_nested_tree() {
        let parsed = get_ancestors(
            "include-ancestors-nested",
            Some("child"),
            None,
            None,
            None,
            false,
        );

        let gp = &parsed[0];
        assert!(gp._ancestor, "grandparent should be marked as ancestor");

        let par = &gp.children[0];
        assert!(par._ancestor, "parent should be marked as ancestor");

        let ch = &par.children[0];
        assert!(
            !ch._ancestor,
            "matched child should not be marked as ancestor"
        );
    }

    #[test]
    fn ancestor_flag_on_root_matched_task() {
        let parsed = get_ancestors(
            "include-ancestors-nested",
            Some("grandparent"),
            None,
            None,
            None,
            false,
        );

        assert!(
            !parsed[0]._ancestor,
            "directly matched root should not be ancestor"
        );
    }

    #[test]
    fn ancestor_flag_with_mixed_matched_and_ancestors() {
        let parsed = get_ancestors(
            "include-ancestors-with-properties",
            None,
            None,
            Some(("doneAt", "2026-06-10")),
            None,
            false,
        );

        let project = parsed.iter().find(|t| t.title == "project").unwrap();
        assert!(project._ancestor, "project (ancestor) should be marked");

        let standalone = parsed.iter().find(|t| t.title == "standalone").unwrap();
        assert!(
            !standalone._ancestor,
            "standalone (matched) should not be marked"
        );

        for child in &project.children {
            assert!(
                !child._ancestor,
                "matched children should not be marked as ancestor"
            );
        }
    }

    fn titles(tasks: &[Task]) -> Vec<&str> {
        tasks.iter().map(|task| task.title.as_str()).collect()
    }

    #[test]
    fn roots_come_in_the_order_of_their_first_match() {
        let config = AgendaConfig::new(vault_path("include-ancestors-order"));
        let query = Some("state:NEXT OR state:WAIT".to_string());
        let sort = Some(vec!["scheduled".to_string()]);

        for _ in 0..5 {
            let answer = crate::cli::answer(handle_get_filtered_tasks(
                &config, &query, &sort, false, true, false,
            ));
            let forest: Vec<Task> = serde_json::from_value(answer).unwrap();
            assert_eq!(titles(&forest), vec!["root b", "lone", "root a"]);
            assert_eq!(titles(&forest[0].children), vec!["mid b", "mid b2"]);
        }
    }

    #[test]
    fn the_subtree_include_children_resolved_is_kept() {
        let config = AgendaConfig::new(vault_path("include-ancestors-keep-subtree"));
        let query = Some("state:NEXT".to_string());

        let answer = crate::cli::answer(handle_get_filtered_tasks(
            &config, &query, &None, true, true, false,
        ));
        let forest: Vec<Task> = serde_json::from_value(answer).unwrap();

        assert_eq!(titles(&forest), vec!["root"]);
        assert_eq!(titles(&forest[0].children), vec!["mid"]);
        assert_eq!(titles(&forest[0].children[0].children), vec!["leaf"]);
    }
}
#[cfg(test)]
mod parent_of {
    use super::scenarios::*;
    use crate::config::AgendaConfig;

    #[test]
    fn child_resolves_to_its_parent_task() {
        let config = AgendaConfig::new(vault_path("parent-of-basic"));

        let parent = crate::repository::MarkdownTaskRepository::new(&config)
            .parent(&crate::test_support::at("file.md:2"))
            .expect("child should have a parent");
        assert_eq!(parent.id, "file.md:1");
        assert_eq!(parent.title, "parent");
    }

    #[test]
    fn top_level_task_has_no_parent() {
        let config = AgendaConfig::new(vault_path("parent-of-basic"));

        assert!(
            crate::repository::MarkdownTaskRepository::new(&config)
                .parent(&crate::test_support::at("file.md:3"))
                .is_none()
        );
    }

    #[test]
    fn non_task_bullet_does_not_count_as_parent() {
        let config = AgendaConfig::new(vault_path("parent-of-basic"));

        assert!(
            crate::repository::MarkdownTaskRepository::new(&config)
                .parent(&crate::test_support::at("file.md:5"))
                .is_none()
        );
    }
}

/// The values these flags carry are raw markdown typed by the user, and a
/// markdown bullet opens with "- ". Without `allow_hyphen_values` clap reads
/// that as an unknown flag and exits before the subcommand ever runs, so the
/// caller sees an empty stdout rather than a JSON error. Outline mode sends a
/// task's line and body on every save, which is how this surfaced.
#[cfg(test)]
mod cli_hyphen_values {
    use crate::cli::{Args, BulletAddArgs, CaptureArgs, Commands, SearchBulletsArgs, SetArgs};
    use clap::Parser;

    #[test]
    fn set_line_accepts_a_dash_bullet() {
        let args = Args::parse_from(["agenda-core", "set", "--id", "f.md:1", "--line", "- TODO t"]);

        match args.command {
            Commands::Set(SetArgs { line, .. }) => assert_eq!(line.as_deref(), Some("- TODO t")),
            other => panic!("expected Set, got {:?}", other),
        }
    }

    #[test]
    fn set_body_accepts_a_dash_bulleted_body() {
        let args = Args::parse_from([
            "agenda-core",
            "set",
            "--id",
            "f.md:1",
            "--body",
            "- one\n- two",
        ]);

        match args.command {
            Commands::Set(SetArgs { body, .. }) => {
                assert_eq!(body.as_deref(), Some("- one\n- two"))
            }
            other => panic!("expected Set, got {:?}", other),
        }
    }

    #[test]
    fn search_bullets_text_accepts_a_leading_hyphen() {
        let args = Args::parse_from(["agenda-core", "search-bullets", "--text", "-5 degrees"]);

        match args.command {
            Commands::SearchBullets(SearchBulletsArgs { text, .. }) => {
                assert_eq!(text, "-5 degrees")
            }
            other => panic!("expected SearchBullets, got {:?}", other),
        }
    }

    #[test]
    fn bullet_add_text_accepts_a_leading_hyphen() {
        let args = Args::parse_from([
            "agenda-core",
            "bullet-add",
            "--uid",
            "1",
            "--text",
            "-5 degrees",
        ]);

        match args.command {
            Commands::BulletAdd(BulletAddArgs { text, .. }) => assert_eq!(text, "-5 degrees"),
            other => panic!("expected BulletAdd, got {:?}", other),
        }
    }

    #[test]
    fn capture_title_accepts_a_leading_hyphen() {
        let args = Args::parse_from(["agenda-core", "capture", "--title", "-5 degrees"]);

        match args.command {
            Commands::Capture(CaptureArgs { title, .. }) => assert_eq!(title, "-5 degrees"),
            other => panic!("expected Capture, got {:?}", other),
        }
    }

    #[test]
    fn set_still_separates_a_following_flag_from_the_value() {
        let args = Args::parse_from([
            "agenda-core",
            "set",
            "--id",
            "f.md:1",
            "--body",
            "- one",
            "--state",
            "DONE",
        ]);

        match args.command {
            Commands::Set(SetArgs { body, state, .. }) => {
                assert_eq!(body.as_deref(), Some("- one"));
                assert_eq!(state.as_deref(), Some("DONE"));
            }
            other => panic!("expected Set, got {:?}", other),
        }
    }
}

#[cfg(test)]
mod files_crud {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::files::{
        Swap, content_sha256, file_content_delete, file_content_ensure, file_content_get,
        file_content_put_bytes, file_content_read_bytes, file_content_set, file_content_swap,
        files_list,
    };

    #[test]
    fn files_lists_markdown_files_recursively_sorted() {
        let config = AgendaConfig::new(vault_path("files-crud"));
        let files = files_list(&config);

        assert_eq!(files, vec!["note.md", "sub/nested.md"]);
    }

    #[test]
    fn file_get_returns_content_verbatim() {
        let config = AgendaConfig::new(vault_path("files-crud"));
        let content = file_content_get(&config, "sub/nested.md").unwrap();

        assert_eq!(content, "- TODO nested task\n");
    }

    #[test]
    fn file_get_missing_file_errors() {
        let config = AgendaConfig::new(vault_path("files-crud"));
        assert!(file_content_get(&config, "missing.md").is_err());
    }

    #[test]
    fn file_get_says_why_it_cannot_read() {
        let config = AgendaConfig::new(vault_path("files-crud"));
        let error = file_content_get(&config, "sub").unwrap_err();

        assert!(error.starts_with("Cannot read sub: "), "{}", error);
    }

    #[test]
    fn file_set_writes_and_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let config = AgendaConfig::new(dir.path().to_path_buf());

        file_content_set(&config, "new/file.md", "- TODO a\n  - b").unwrap();
        let content = file_content_get(&config, "new/file.md").unwrap();

        // A missing trailing newline is added; nothing else changes.
        assert_eq!(content, "- TODO a\n  - b\n");
        assert_eq!(files_list(&config), vec!["new/file.md"]);
    }

    #[test]
    fn content_sha256_is_lowercase_hex_of_the_utf8_bytes() {
        assert_eq!(
            content_sha256(""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            content_sha256("- x\n"),
            "606744feec146aa136c89410a2848750f762ec981736c7c06c8f15ec96fdb6fa"
        );
    }

    #[test]
    fn file_swap_writes_when_the_file_is_as_it_was_read() {
        let dir = tempfile::tempdir().unwrap();
        let config = AgendaConfig::new(dir.path().to_path_buf());
        file_content_set(&config, "a.md", "- one").unwrap();
        let read = content_sha256(&file_content_get(&config, "a.md").unwrap());

        let outcome = file_content_swap(&config, "a.md", "- two", &read).unwrap();

        assert_eq!(outcome, Swap::Written);
        assert_eq!(file_content_get(&config, "a.md").unwrap(), "- two\n");
    }

    #[test]
    fn file_swap_refuses_when_the_file_moved_on_and_leaves_it() {
        let dir = tempfile::tempdir().unwrap();
        let config = AgendaConfig::new(dir.path().to_path_buf());
        file_content_set(&config, "a.md", "- one").unwrap();
        let read = content_sha256(&file_content_get(&config, "a.md").unwrap());
        file_content_set(&config, "a.md", "- one\n- written meanwhile").unwrap();

        let outcome = file_content_swap(&config, "a.md", "- two", &read).unwrap();

        assert_eq!(outcome, Swap::MovedOn);
        assert_eq!(
            file_content_get(&config, "a.md").unwrap(),
            "- one\n- written meanwhile\n"
        );
    }

    #[test]
    fn file_swap_on_a_missing_file_is_moved_on() {
        let dir = tempfile::tempdir().unwrap();
        let config = AgendaConfig::new(dir.path().to_path_buf());

        let outcome = file_content_swap(&config, "gone.md", "- x", &content_sha256("")).unwrap();

        assert_eq!(outcome, Swap::MovedOn);
        assert!(!dir.path().join("gone.md").exists());
    }

    #[test]
    fn file_set_with_a_stale_expect_sha256_answers_409() {
        use crate::cli::{Expect, handle_file_set};
        let dir = tempfile::tempdir().unwrap();
        let config = AgendaConfig::new(dir.path().to_path_buf());
        file_content_set(&config, "a.md", "- one").unwrap();
        let stale = content_sha256("- something else\n");
        let fresh = content_sha256("- one\n");

        let refused = crate::cli::answer(handle_file_set(
            &config,
            "a.md",
            Some("- two"),
            Expect::Sha256(&stale),
        ));
        assert_eq!(refused["code"], 409);
        assert_eq!(file_content_get(&config, "a.md").unwrap(), "- one\n");

        let written = crate::cli::answer(handle_file_set(
            &config,
            "a.md",
            Some("- two"),
            Expect::Sha256(&fresh),
        ));
        assert_eq!(written["code"], 200);
        assert_eq!(file_content_get(&config, "a.md").unwrap(), "- two\n");
    }

    /// The `sha256` answered is the one `file-get` would answer next: of the
    /// content as it landed, trailing newline added.
    #[test]
    fn file_set_answers_the_sha256_of_what_it_wrote() {
        use crate::cli::{Expect, handle_file_set};
        let dir = tempfile::tempdir().unwrap();
        let config = AgendaConfig::new(dir.path().to_path_buf());

        let written = crate::cli::answer(handle_file_set(
            &config,
            "a.md",
            Some("- two"),
            Expect::Anything,
        ));

        let on_disk = file_content_get(&config, "a.md").unwrap();
        assert_eq!(written["sha256"], content_sha256(&on_disk));
        assert_eq!(written["sha256"], content_sha256("- two\n"));
    }

    #[test]
    fn file_set_expect_absent_writes_only_where_no_file_is() {
        use crate::cli::{Expect, handle_file_set};
        let dir = tempfile::tempdir().unwrap();
        let config = AgendaConfig::new(dir.path().to_path_buf());

        let created = crate::cli::answer(handle_file_set(
            &config,
            "new/a.md",
            Some("- mine"),
            Expect::Absent,
        ));
        let refused = crate::cli::answer(handle_file_set(
            &config,
            "new/a.md",
            Some("- again"),
            Expect::Absent,
        ));

        assert_eq!(created["code"], 200);
        assert_eq!(created["sha256"], content_sha256("- mine\n"));
        assert_eq!(refused["code"], 409);
        assert_eq!(file_content_get(&config, "new/a.md").unwrap(), "- mine\n");
    }

    #[test]
    fn file_set_refuses_both_expectations_at_once() {
        use crate::cli::{Args, CliOutput, output_for};
        use clap::Parser;
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().to_string_lossy().to_string();

        let answer = match output_for(&Args::parse_from([
            "agenda-core",
            "--vault-dir",
            &vault,
            "file-set",
            "--path",
            "a.md",
            "--content",
            "- x",
            "--expect-sha256",
            "abc",
            "--expect-absent",
        ])) {
            CliOutput::Json(answer) => answer,
            _ => panic!("expected a JSON answer"),
        };

        assert_eq!(answer["code"], 400);
        assert!(!dir.path().join("a.md").exists());
    }

    #[test]
    fn file_ensure_creates_missing_empty_and_leaves_existing() {
        let dir = tempfile::tempdir().unwrap();
        let config = AgendaConfig::new(dir.path().to_path_buf());

        // Missing: created empty (with its parent directory) and read back "".
        let created = file_content_ensure(&config, "daily/2026-07-18").unwrap();
        assert_eq!(created, "");
        assert!(dir.path().join("daily/2026-07-18").exists());

        // Existing: content is returned untouched — ensure never clobbers.
        file_content_set(&config, "daily/2026-07-18", "- TODO wrote something").unwrap();
        let kept = file_content_ensure(&config, "daily/2026-07-18").unwrap();
        assert_eq!(kept, "- TODO wrote something\n");
    }

    #[test]
    fn file_delete_removes_a_file_and_refuses_what_is_not_one() {
        let dir = tempfile::tempdir().unwrap();
        let config = AgendaConfig::new(dir.path().to_path_buf());
        file_content_set(&config, "sub/gone.md", "- x").unwrap();

        file_content_delete(&config, "sub/gone.md").unwrap();

        assert!(!dir.path().join("sub/gone.md").exists());
        assert!(
            file_content_delete(&config, "sub/gone.md").is_err(),
            "missing"
        );
        assert!(file_content_delete(&config, "sub").is_err(), "a directory");
        assert!(
            file_content_delete(&config, "../outside.md").is_err(),
            "outside"
        );
    }

    #[test]
    fn file_put_and_read_bytes_round_trip_binary() {
        let dir = tempfile::tempdir().unwrap();
        let config = AgendaConfig::new(dir.path().to_path_buf());

        // Bytes that are not valid UTF-8 (a PNG-ish header) survive verbatim —
        // no newline is appended, unlike the text `file-set`.
        let bytes: Vec<u8> = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x00, 0xff];
        file_content_put_bytes(&config, "assets/img.png", &bytes).unwrap();

        let read = file_content_read_bytes(&config, "assets/img.png").unwrap();
        assert_eq!(read, bytes);
        assert_eq!(files_list(&config), Vec::<String>::new()); // not a .md file
    }

    #[test]
    fn file_paths_may_not_leave_the_vault() {
        let config = AgendaConfig::new(vault_path("files-crud"));

        assert!(file_content_get(&config, "../basic/task.md").is_err());
        assert!(file_content_set(&config, "/tmp/evil.md", "x").is_err());
    }
}

/// `set` answers with the same task shape as `get` and `change`.
///
/// It used to answer with the task it had just built in memory from the line it
/// wrote: no body, no children. A client that caches what a command returns
/// therefore learned "this task has no subtasks" the moment a tag or a title was
/// changed, and every action that resolves a body bullet back to its task —
/// opening a subtask, its context menu — silently stopped working until the next
/// full fetch.
#[cfg(test)]
mod cli_set_response {
    use super::scenarios::*;
    use crate::cli::handle_set;
    use crate::config::AgendaConfig;
    use crate::task_edit::TaskFields;

    #[test]
    fn set_answers_with_the_body_and_children_resolved() {
        let vault = vault_path("set-returns-tree");
        let tasks_file = vault.join("tasks.md");
        let original = std::fs::read_to_string(&tasks_file).unwrap();

        let config = AgendaConfig::new(vault);
        let tags = vec!["urgent".to_string()];
        let response = crate::cli::answer(handle_set(
            &config,
            Some("tasks.md:1"),
            None,
            None,
            &TaskFields {
                tags: Some(&tags),
                ..Default::default()
            },
        ));

        std::fs::write(&tasks_file, original).unwrap();

        let task = &response["task"];
        assert_eq!(task["tags"][0], "urgent");
        assert!(
            task["body"].as_str().unwrap().contains("child one"),
            "body should be the task's own body, was {:?}",
            task["body"]
        );

        let children = task["children"].as_array().unwrap();
        assert_eq!(children.len(), 2);
        assert_eq!(children[0]["title"], "child one");
        assert_eq!(children[1]["title"], "child two");
        // The tree is resolved all the way down, as `get` resolves it.
        assert_eq!(children[0]["children"][0]["title"], "grandchild");
    }
}

/// Reading content that was handed in, rather than a directory.
///
/// The one thing worth proving is that there are not two answers. A second
/// loader beside the filesystem one is only safe while it reports the *same*
/// tasks for the same text — ids are `path:line`, so a single line split
/// differently is a different task id, and the diff view comparing a stored
/// version against a working one would then show changes nobody made.
#[cfg(test)]
mod input_source {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::repository::MarkdownTaskRepository;
    use std::collections::BTreeMap;
    use std::path::Path;

    /// Every markdown file of a scenario, as the `--input` map would carry it.
    fn scenario_content(scenario: &str) -> BTreeMap<String, String> {
        let root = vault_path(scenario);
        let mut files = BTreeMap::new();
        collect(&root, &root, &mut files);
        files
    }

    fn collect(dir: &Path, base: &Path, out: &mut BTreeMap<String, String>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect(&path, base, out);
            } else if path.extension().is_some_and(|e| e == "md") {
                let rel = path
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .to_string();
                out.insert(rel, std::fs::read_to_string(&path).unwrap());
            }
        }
    }

    fn tasks_as_json(config: &AgendaConfig) -> String {
        let repo = MarkdownTaskRepository::new(config);
        let tasks = repo.load_all_tasks(true).unwrap();
        serde_json::to_string_pretty(&tasks).unwrap()
    }

    /// The anti-divergence test: the same content, read both ways, is the same
    /// tasks — same ids, same bodies, same parents, same order.
    #[test]
    fn handed_in_content_reads_the_same_as_the_directory() {
        for scenario in [
            "basic",
            "filter",
            "query",
            "include-body",
            "body-blank-lines",
            "include-children-nested",
            "children-blank-lines",
            "children-code-block-peer",
            "children-code-block-in-subtask",
            "children-code-block-deep",
            "code-block-not-tasks",
            "code-block-fences",
            "code-block-mutations",
        ] {
            let from_dir = AgendaConfig::new(vault_path(scenario));
            let from_content = AgendaConfig::from_content(scenario_content(scenario));

            assert_eq!(
                tasks_as_json(&from_content),
                tasks_as_json(&from_dir),
                "scenario {} read differently from content than from disk",
                scenario
            );
        }
    }

    /// The query DSL is applied after loading, so it must work identically —
    /// this is what lets the memory side keep one candidate scan instead of a
    /// per-strategy reimplementation.
    #[test]
    fn queries_filter_handed_in_content() {
        let config = AgendaConfig::from_content(
            [(
                "notes.md".to_string(),
                "- TODO one #work\n- TODO two #home\n- DONE three #work\n".to_string(),
            )]
            .into_iter()
            .collect(),
        );

        let repo = MarkdownTaskRepository::new(&config);
        let tasks = repo.load_all_tasks(false).unwrap();
        let matched = crate::query::parse_and_filter("tag:work AND state:TODO", &tasks).unwrap();

        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].title, "one");
    }

    /// A file absent from the input is absent, not empty — an id pointing into
    /// it must fail rather than resolve against nothing.
    #[test]
    fn a_file_not_handed_in_does_not_exist() {
        let config = AgendaConfig::from_content(
            [("a.md".to_string(), "- TODO one\n".to_string())]
                .into_iter()
                .collect(),
        );

        let repo = MarkdownTaskRepository::new(&config);
        let tasks = repo.load_all_tasks(false).unwrap();

        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].id, "a.md:1");
        assert!(
            crate::repository::MarkdownTaskRepository::new(&config)
                .task(&crate::test_support::at("b.md:1"))
                .is_none()
        );
    }
}

/// Giving tasks a durable identity.
///
/// The pass has to be safe to run on a whole vault of someone's notes, so what
/// is pinned here is mostly what it must *not* do: not touch a line that is not
/// a task, not reformat the ones it does touch, and not do anything at all the
/// second time.
#[cfg(test)]
mod index_vault {
    use crate::config::AgendaConfig;
    use crate::index::{IndexRoot, IndexTarget, index_task, index_vault};
    use tempfile::TempDir;

    fn vault(files: &[(&str, &str)]) -> TempDir {
        crate::test_support::TempVault::new(files).into_parts().0
    }

    fn read(dir: &TempDir, name: &str) -> String {
        std::fs::read_to_string(dir.path().join(name)).unwrap()
    }

    #[test]
    fn an_id_written_in_inline_code_is_text() {
        let dir = vault(&[("notes.md", "- TODO Run `@id(x)` on the box\n")]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        let report = index_vault(&config).unwrap();

        assert_eq!(report.written, 1);
        assert_eq!(
            read(&dir, "notes.md"),
            "- TODO Run `@id(x)` on the box @id(1)\n"
        );
    }

    #[test]
    fn a_duplicate_is_reissued_on_the_id_the_reader_sees_and_settles() {
        let dir = vault(&[("notes.md", "- TODO A @id(1)\n- TODO Two @id(5) x @id(1)\n")]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        let first = index_vault(&config).unwrap();
        let after_first = read(&dir, "notes.md");
        let second = index_vault(&config).unwrap();

        assert_eq!(first.reassigned, 1);
        assert_eq!(after_first, "- TODO A @id(1)\n- TODO Two @id(5) x @id(2)\n");
        assert_eq!((second.written, second.reassigned), (0, 0));
        assert_eq!(read(&dir, "notes.md"), after_first);
    }

    #[test]
    fn every_task_gains_an_id_and_nothing_else_does() {
        let dir = vault(&[(
            "notes.md",
            "# A heading\n- TODO Buy milk\nsome prose\n    - TODO sub one\n",
        )]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        let report = index_vault(&config).unwrap();

        assert_eq!((report.written, report.tasks, report.files), (2, 2, 1));
        let lines: Vec<String> = read(&dir, "notes.md").lines().map(String::from).collect();
        assert_eq!(lines[0], "# A heading");
        assert_eq!(lines[2], "some prose");
        assert!(lines[1].starts_with("- TODO Buy milk @id("));
        assert!(lines[3].starts_with("    - TODO sub one @id("));
    }

    /// One task, one line, one file.
    ///
    /// A pass over every file is the right answer to "make this vault
    /// comparable" and an absurd one to "I want to record an hour against this
    /// task" — which is what the web client was asking for, permission dialog
    /// and all, because a whole pass was the only thing on offer.
    #[test]
    fn one_task_gains_an_id_and_the_rest_of_the_vault_is_untouched() {
        let dir = vault(&[
            ("notes.md", "- TODO Buy milk\n- TODO Call Ana\n"),
            ("other.md", "- TODO Elsewhere\n"),
        ]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        let report = index_task(&config, &IndexTarget::address("notes.md:2")).unwrap();

        assert!(report.written);
        let lines: Vec<String> = read(&dir, "notes.md").lines().map(String::from).collect();
        assert_eq!(lines[0], "- TODO Buy milk");
        assert_eq!(lines[1], format!("- TODO Call Ana @id({})", report.uid));
        assert_eq!(read(&dir, "other.md"), "- TODO Elsewhere\n");
    }

    /// It is the same allocation a pass makes — the smallest free id, with the
    /// vault as the authority for what is taken.
    #[test]
    fn the_id_is_the_smallest_free_one() {
        let dir = vault(&[("notes.md", "- TODO taken @id(1)\n- TODO next\n")]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        let report = index_task(&config, &IndexTarget::address("notes.md:2")).unwrap();

        assert_eq!(report.uid, "2");
    }

    /// Asking twice is asking once: a task that already has an id answers with
    /// it and nothing is written.
    #[test]
    fn a_task_that_already_has_an_id_keeps_it() {
        let dir = vault(&[("notes.md", "- TODO Buy milk @id(abc)\n")]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        let report = index_task(&config, &IndexTarget::address("notes.md:1")).unwrap();

        assert_eq!(report.uid, "abc");
        assert!(!report.written);
        assert_eq!(read(&dir, "notes.md"), "- TODO Buy milk @id(abc)\n");
    }

    /// Unlike `mint_id`, which refuses to start numbering a vault nobody asked
    /// to index, this *is* somebody asking — for one task.
    #[test]
    fn it_gives_the_first_id_in_a_vault_that_has_none() {
        let dir = vault(&[("notes.md", "- TODO alone\n")]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        let report = index_task(&config, &IndexTarget::address("notes.md:1")).unwrap();

        assert!(report.written);
        assert!(read(&dir, "notes.md").contains(&format!("@id({})", report.uid)));
    }

    #[test]
    fn an_address_that_names_no_task_is_an_error() {
        let dir = vault(&[("notes.md", "# A heading\n- TODO a task\n")]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        assert!(
            index_task(&config, &IndexTarget::address("notes.md:1")).is_err(),
            "a heading"
        );
        assert!(
            index_task(&config, &IndexTarget::address("notes.md:9")).is_err(),
            "past the end"
        );
        assert!(
            index_task(&config, &IndexTarget::address("nope.md:1")).is_err(),
            "no such file"
        );
        assert!(
            index_task(&config, &IndexTarget::address("notes.md")).is_err(),
            "not an address"
        );
    }

    /// A plain bullet's id is taken too. A portal source need not be a task,
    /// and an id the pass did not count is one it hands out twice.
    #[test]
    fn a_plain_bullets_id_is_never_handed_out_again() {
        let dir = vault(&[("notes.md", "- prose @id(1)\n- TODO a task\n")]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        index_vault(&config).unwrap();

        let lines: Vec<String> = read(&dir, "notes.md").lines().map(String::from).collect();
        assert_eq!(lines[0], "- prose @id(1)");
        assert_eq!(lines[1], "- TODO a task @id(2)");

        let report = index_task(&config, &IndexTarget::address("notes.md:2")).unwrap();
        assert_eq!(report.uid, "2");
    }

    /// A copied prose line carrying an id is a duplicate like a copied task line,
    /// and the second copy is reissued; a prose line with no id stays unmarked.
    #[test]
    fn a_duplicate_id_on_a_plain_bullet_is_reissued() {
        let dir = vault(&[(
            "notes.md",
            "- TODO one @id(1)\n- copied prose @id(1)\n- plain prose\n",
        )]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        let report = index_vault(&config).unwrap();

        assert_eq!((report.reassigned, report.written, report.tasks), (1, 0, 1));
        let lines: Vec<String> = read(&dir, "notes.md").lines().map(String::from).collect();
        assert_eq!(lines[0], "- TODO one @id(1)");
        assert_eq!(lines[1], "- copied prose @id(2)");
        assert_eq!(lines[2], "- plain prose");
    }

    /// A plain bullet is a source of identity too. One line changes.
    #[test]
    fn a_plain_bullet_gains_an_id_by_address() {
        let dir = vault(&[("notes.md", "- TODO a task\n- just prose\n  - a child\n")]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        let report = index_task(&config, &IndexTarget::address("notes.md:2")).unwrap();

        assert!(report.written);
        assert_eq!(report.address, "notes.md:2");
        assert_eq!(report.text, format!("just prose @id({})", report.uid));
        assert_eq!(
            read(&dir, "notes.md"),
            format!(
                "- TODO a task\n- just prose @id({})\n  - a child\n",
                report.uid
            )
        );
    }

    /// A client that knows a bullet's place in the tree, not its line: the walk
    /// steps over a blank line, a continuation line and a fenced block, exactly
    /// as the web parser does.
    #[test]
    fn a_bullet_is_reached_by_path_under_a_task_a_uid_or_a_file() {
        let dir = vault(&[(
            "notes.md",
            "- TODO root @id(r)\n  - first\n    runs on\n\n    ```\n    - fake\n    ```\n    - one\n    - two\n  - second\n- other\n- third\n",
        )]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        let by_task = IndexTarget {
            root: IndexRoot::Address("notes.md:1".to_string()),
            path: vec![0, 1],
        };
        let report = index_task(&config, &by_task).unwrap();
        assert_eq!(
            (report.address.as_str(), report.text.as_str()),
            ("notes.md:9", "two @id(1)")
        );

        let by_uid = IndexTarget {
            root: IndexRoot::Uid("r".to_string()),
            path: vec![1],
        };
        let report = index_task(&config, &by_uid).unwrap();
        assert_eq!(report.address, "notes.md:10");
        assert_eq!(report.text, "second @id(2)");

        let by_file = IndexTarget {
            root: IndexRoot::File("notes.md".to_string()),
            path: vec![2],
        };
        let report = index_task(&config, &by_file).unwrap();
        assert_eq!(report.address, "notes.md:12");
        assert_eq!(report.text, "third @id(3)");

        let missing = IndexTarget {
            root: IndexRoot::Address("notes.md:1".to_string()),
            path: vec![0, 7],
        };
        assert!(index_task(&config, &missing).is_err(), "no such step");
        let no_path = IndexTarget {
            root: IndexRoot::File("notes.md".to_string()),
            path: vec![],
        };
        assert!(
            index_task(&config, &no_path).is_err(),
            "a file needs a path"
        );
    }

    /// A button the user can press twice must be safe to press twice.
    #[test]
    fn running_it_again_changes_nothing() {
        let dir = vault(&[("notes.md", "- TODO Buy milk\n- DONE Call Ana\n")]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        index_vault(&config).unwrap();
        let after_first = read(&dir, "notes.md");
        let second = index_vault(&config).unwrap();

        assert!(!second.changed(), "second pass reported {:?}", second);
        assert_eq!(second.files, 0, "a second pass must not rewrite a file");
        assert_eq!(read(&dir, "notes.md"), after_first);
    }

    /// Copying a task line copies its id, and two tasks are not one task. The
    /// first occurrence keeps it so the answer does not depend on the run.
    #[test]
    fn a_copied_id_is_reissued_and_the_first_one_keeps_it() {
        let dir = vault(&[(
            "notes.md",
            "- TODO original @id(same00)\n- TODO the copy @id(same00)\n",
        )]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        let report = index_vault(&config).unwrap();

        assert_eq!((report.written, report.reassigned), (0, 1));
        let content = read(&dir, "notes.md");
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines[0], "- TODO original @id(same00)");
        assert!(lines[1].starts_with("- TODO the copy @id("));
        assert!(!lines[1].contains("same00"));
    }

    /// An index pass is not a reformat: it must not reorder properties or
    /// restyle a line, or the first run would rewrite the whole vault's text.
    #[test]
    fn an_indexed_line_is_otherwise_untouched() {
        let dir = vault(&[("notes.md", "+ TODO Odd   spacing @z(1) @a(2) #tag\n")]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        index_vault(&config).unwrap();

        let content = read(&dir, "notes.md");
        assert!(
            content.starts_with("+ TODO Odd   spacing @z(1) @a(2) #tag @id("),
            "was {:?}",
            content
        );
    }

    /// Identity is not a property, so the flag that clears properties must not
    /// take it with them.
    #[test]
    fn removing_every_property_keeps_the_identity() {
        use crate::task_edit::{TaskFields, task_set_fields};

        let dir = vault(&[("notes.md", "- TODO Buy milk @priority(A) @id(keep01)\n")]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        task_set_fields(
            &config,
            &crate::test_support::at("notes.md:1"),
            &TaskFields {
                clear_properties: true,
                ..Default::default()
            },
        )
        .unwrap();

        let content = read(&dir, "notes.md");
        assert!(content.contains("@id(keep01)"), "was {:?}", content);
        assert!(!content.contains("@priority"), "was {:?}", content);
    }

    /// Ids count upward, so a freshly indexed vault reads 1, 2, 3 rather than
    /// carrying ten random characters on every line.
    #[test]
    fn a_fresh_vault_is_numbered_from_one() {
        let dir = vault(&[("a.md", "- TODO one\n- TODO two\n")]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        index_vault(&config).unwrap();

        let content = read(&dir, "a.md");
        assert!(content.contains("- TODO one @id(1)"), "was {:?}", content);
        assert!(content.contains("- TODO two @id(2)"), "was {:?}", content);
    }

    /// The vault is the authority, not the counter: a number worn by a task
    /// **further down** must not be handed to one above it, which is why the
    /// whole vault is read before the first id is allocated.
    #[test]
    fn a_number_already_used_later_in_the_vault_is_not_reused() {
        let dir = vault(&[("a.md", "- TODO needs one\n- TODO has one @id(1)\n")]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        index_vault(&config).unwrap();

        let content = read(&dir, "a.md");
        assert!(
            content.contains("- TODO has one @id(1)"),
            "was {:?}",
            content
        );
        assert!(
            content.contains("- TODO needs one @id(2)"),
            "was {:?}",
            content
        );
    }

    /// A task added after an index continues the sequence rather than restarting
    /// it — and keeps going even though the earlier numbers are still in use.
    #[test]
    fn a_later_task_continues_the_sequence() {
        let dir = vault(&[("a.md", "- TODO one\n- TODO two\n")]);
        let config = AgendaConfig::new(dir.path().to_path_buf());
        index_vault(&config).unwrap();

        std::fs::write(
            dir.path().join("a.md"),
            "- TODO one @id(1)\n- TODO two @id(2)\n- TODO three\n",
        )
        .unwrap();
        index_vault(&config).unwrap();

        assert!(read(&dir, "a.md").contains("- TODO three @id(3)"));
    }

    /// An index pass rebuilds the numbering from the vault, so a gap left by a
    /// deleted task is filled rather than stepped over — that is what keeps ids
    /// short in a vault that has churned.
    ///
    /// The price, chosen deliberately: a number can come to mean a different
    /// task than it did before the pass, so two commits either side of an index
    /// disagree about what `@id(2)` names.
    #[test]
    fn a_gap_left_by_a_deleted_task_is_filled() {
        let dir = vault(&[("a.md", "- TODO one\n- TODO two\n")]);
        let config = AgendaConfig::new(dir.path().to_path_buf());
        index_vault(&config).unwrap();

        // "two" (id 2) is gone, and a new task takes its place in the file.
        std::fs::write(dir.path().join("a.md"), "- TODO one @id(1)\n- TODO new\n").unwrap();
        index_vault(&config).unwrap();

        let content = read(&dir, "a.md");
        assert!(content.contains("- TODO new @id(2)"), "was {:?}", content);
    }

    /// The smallest free number wins, even when higher ones are in use — a
    /// vault whose early ids were freed does not keep growing its id width.
    #[test]
    fn indexing_starts_at_one_when_one_is_free() {
        let dir = vault(&[("a.md", "- TODO keeps @id(5)\n- TODO needs\n- TODO also\n")]);
        let config = AgendaConfig::new(dir.path().to_path_buf());

        index_vault(&config).unwrap();

        let content = read(&dir, "a.md");
        assert!(content.contains("- TODO keeps @id(5)"), "was {:?}", content);
        assert!(content.contains("- TODO needs @id(1)"), "was {:?}", content);
        assert!(content.contains("- TODO also @id(2)"), "was {:?}", content);
    }

    /// A cache left by an earlier pass must not stop the next one filling gaps:
    /// the vault is the authority, and the file is thrown away before the walk.
    #[test]
    fn a_stale_cache_does_not_hold_the_numbering_up() {
        let dir = vault(&[("a.md", "- TODO one\n")]);
        let config = AgendaConfig::new(dir.path().to_path_buf());
        index_vault(&config).unwrap();

        // Everything is renumbered from scratch on the next pass.
        std::fs::write(dir.path().join("a.md"), "- TODO fresh\n").unwrap();
        index_vault(&config).unwrap();

        assert!(read(&dir, "a.md").contains("- TODO fresh @id(1)"));
    }

    /// Content handed in has nowhere to be written back to; writing to a
    /// directory instead would put the ids somewhere nobody named.
    #[test]
    fn handed_in_content_cannot_be_indexed() {
        let config = AgendaConfig::from_content(
            [("a.md".to_string(), "- TODO one\n".to_string())]
                .into_iter()
                .collect(),
        );

        assert!(index_vault(&config).is_err());
    }
}

/// Resolving a task by its durable id.
///
/// The whole reason ids exist: an address (`path:line`) says where a task was a
/// moment ago, and this says which task it *is*. Anything comparing two versions
/// of a vault has to be able to ask the second question.
#[cfg(test)]
mod get_by_uid {
    use crate::config::AgendaConfig;
    use crate::index::index_vault;
    use crate::repository::MarkdownTaskRepository;
    use tempfile::TempDir;

    fn indexed(content: &str) -> (TempDir, AgendaConfig) {
        let (dir, config) = crate::test_support::TempVault::with_file("a.md", content).into_parts();
        index_vault(&config).unwrap();
        (dir, config)
    }

    fn uid_of(config: &AgendaConfig, title: &str) -> String {
        let repo = MarkdownTaskRepository::new(config);
        repo.load_all_tasks(false)
            .unwrap()
            .into_iter()
            .find(|task| task.title == title)
            .and_then(|task| task.uid)
            .expect("task should have been indexed")
    }

    /// The point of the whole exercise: the id still finds the task after every
    /// address in the file has moved.
    #[test]
    fn a_task_is_found_after_its_address_changed() {
        let (dir, config) = indexed("- TODO alpha\n- TODO target\n");
        let uid = uid_of(&config, "target");
        let before = MarkdownTaskRepository::new(&config)
            .load_all_tasks(false)
            .unwrap()
            .into_iter()
            .find(|t| t.title == "target")
            .unwrap()
            .id;

        // Two lines inserted above it: every address below moves.
        let content = std::fs::read_to_string(dir.path().join("a.md")).unwrap();
        std::fs::write(
            dir.path().join("a.md"),
            format!("- TODO new one\n- TODO new two\n{}", content),
        )
        .unwrap();

        let found = MarkdownTaskRepository::new(&config)
            .load_all_tasks(false)
            .unwrap()
            .into_iter()
            .find(|task| task.uid.as_deref() == Some(uid.as_str()))
            .expect("the id should still find it");

        assert_eq!(found.title, "target");
        assert_ne!(found.id, before, "its address should have moved");
    }

    /// A subtask carries one too, so a click on a nested row can be resolved.
    #[test]
    fn a_subtask_carries_its_own_id() {
        let (_dir, config) = indexed("- TODO parent\n    - TODO child\n");

        let uid = uid_of(&config, "child");

        assert!(!uid.is_empty());
    }
}

/// A task made in an indexed vault is born with an identity, rather than waiting
/// for the next index pass to be pairable in a diff. A vault with **no** ids is
/// left alone: a capture must not be what starts writing identities into notes
/// whose owner never asked for them (D2).
#[cfg(test)]
mod capture_ids {
    use crate::config::AgendaConfig;
    use crate::index::index_vault;
    use crate::repository::MarkdownTaskRepository;
    use crate::task_edit::task_capture;
    use std::collections::HashMap;
    use tempfile::TempDir;

    fn vault(content: &str) -> (TempDir, AgendaConfig) {
        crate::test_support::TempVault::with_file("a.md", content).into_parts()
    }

    fn capture(config: &AgendaConfig, title: &str) -> String {
        task_capture(config, title, "a.md", None, &HashMap::new(), &[])
            .expect("capture should succeed")
            .to_string()
    }

    fn uid_of(config: &AgendaConfig, title: &str) -> Option<String> {
        MarkdownTaskRepository::new(config)
            .load_all_tasks(false)
            .unwrap()
            .into_iter()
            .find(|task| task.title == title)
            .expect("the captured task should be there")
            .uid
    }

    #[test]
    fn a_captured_task_is_born_with_an_id_in_an_indexed_vault() {
        let (_dir, config) = vault("- TODO alpha\n");
        index_vault(&config).unwrap();

        capture(&config, "beta");

        assert!(uid_of(&config, "beta").is_some());
    }

    #[test]
    fn a_vault_with_no_ids_is_left_without_them() {
        let (_dir, config) = vault("- TODO alpha\n");

        capture(&config, "beta");

        assert_eq!(uid_of(&config, "beta"), None);
        assert_eq!(uid_of(&config, "alpha"), None);
    }

    /// The new id lands above everything the vault already spells, and never on
    /// top of an id that is already in use — including one typed by hand.
    #[test]
    fn the_new_id_avoids_one_the_vault_already_wears() {
        let (_dir, config) = vault("- TODO alpha @id(1)\n- TODO gamma @id(2)\n");

        capture(&config, "beta");

        let uid = uid_of(&config, "beta").expect("an indexed vault mints ids");
        assert_ne!(uid, "1");
        assert_ne!(uid, "2");
    }

    /// Two captures in a row do not collide with each other — the second reads
    /// the first's id back out of the vault.
    #[test]
    fn two_captures_get_different_ids() {
        let (_dir, config) = vault("- TODO alpha @id(1)\n");

        capture(&config, "beta");
        capture(&config, "gamma");

        let first = uid_of(&config, "beta").unwrap();
        let second = uid_of(&config, "gamma").unwrap();
        assert_ne!(first, second);
    }

    /// A client's destination is a path of plain bullets — a year, a day, an
    /// hour — and a task captured into one goes under the last of them. The
    /// target used to have to be a task, which made a nested destination
    /// unreachable without the client writing the line itself.
    #[test]
    fn a_plain_bullet_is_a_target() {
        let (_dir, config) = vault("- 2026\n  - 03-07\n- other\n");

        let id = task_capture(&config, "beta", "a.md:2", None, &HashMap::new(), &[])
            .expect("a bullet is somewhere a task can go");

        assert_eq!(id.to_string(), "a.md:3");
        let written = std::fs::read_to_string(_dir.path().join("a.md")).unwrap();
        assert_eq!(written, "- 2026\n  - 03-07\n    * TODO beta\n- other\n");
    }

    /// A line that is no bullet at all is still refused: there is nothing there
    /// for the task to be under.
    #[test]
    fn a_line_that_is_not_a_bullet_is_refused() {
        let (_dir, config) = vault("# a heading\n- 2026\n");

        let refused = task_capture(&config, "beta", "a.md:1", None, &HashMap::new(), &[]);

        assert!(refused.is_err());
    }

    /// A capture's target file goes through the same containment as every other
    /// path a client names; it used to be joined to the vault unchecked.
    #[test]
    fn a_target_outside_the_vault_is_refused() {
        let root = TempDir::new().unwrap();
        let vault_dir = root.path().join("vault");
        std::fs::create_dir(&vault_dir).unwrap();
        let config = AgendaConfig::new(vault_dir);

        let refused = task_capture(&config, "beta", "../escaped.md", None, &HashMap::new(), &[]);

        assert!(refused.is_err());
        assert!(!root.path().join("escaped.md").exists());
    }

    /// A capture into a folder that does not exist yet makes the folder, as
    /// `file-set` does.
    #[test]
    fn a_target_in_a_missing_folder_is_created() {
        let (dir, config) = vault("- TODO alpha\n");

        task_capture(&config, "beta", "inbox/new.md", None, &HashMap::new(), &[]).unwrap();

        let written = std::fs::read_to_string(dir.path().join("inbox/new.md")).unwrap();
        assert_eq!(written, "* TODO beta\n");
    }
}

/// Reading an outline back out of a scenario: the tasks the grep finds, and the
/// trees the CLI builds from them.
#[cfg(test)]
mod outline {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::repository::MarkdownTaskRepository;
    use crate::task::Task;

    pub fn config(scenario: &str) -> AgendaConfig {
        AgendaConfig::new(vault_path(scenario))
    }

    /// Every task in the scenario, flat, with parents — what `get` answers.
    pub fn tasks(scenario: &str) -> Vec<Task> {
        MarkdownTaskRepository::new(&config(scenario))
            .load_all_tasks(false)
            .unwrap()
    }

    pub fn titles(tasks: &[Task]) -> Vec<&str> {
        tasks.iter().map(|task| task.title.as_str()).collect()
    }

    fn id_of(scenario: &str, title: &str) -> String {
        tasks(scenario)
            .into_iter()
            .find(|task| task.title == title)
            .unwrap_or_else(|| panic!("no task titled {:?} in {}", title, scenario))
            .id
    }

    /// One task with its subtree and body — what `get --task-id` answers, and
    /// what the kanban's hover preview counts subtasks from.
    pub fn tree(scenario: &str, title: &str) -> Task {
        crate::repository::MarkdownTaskRepository::new(&config(scenario))
            .tree(&crate::test_support::at(id_of(scenario, title)))
    }

    pub fn child_titles(scenario: &str, title: &str) -> Vec<String> {
        tree(scenario, title)
            .children
            .into_iter()
            .map(|child| child.title)
            .collect()
    }

    /// The title of a task's parent, as the flat listing reports it.
    pub fn parent_title(scenario: &str, title: &str) -> Option<String> {
        let all = tasks(scenario);
        let parent_id = all
            .iter()
            .find(|task| task.title == title)?
            .parent
            .clone()?;
        all.into_iter()
            .find(|task| task.id == parent_id)
            .map(|task| task.title)
    }

    /// The forest `get --include-children` answers.
    pub fn forest(scenario: &str) -> Vec<Task> {
        crate::repository::MarkdownTaskRepository::new(&config(scenario)).trees(tasks(scenario))
    }
}

#[cfg(test)]
mod children_blank_lines {
    use super::outline::*;

    const SCENARIO: &str = "children-blank-lines";

    #[test]
    fn blank_lines_between_subtasks_do_not_end_the_subtree() {
        assert_eq!(
            child_titles(SCENARIO, "plan the garden"),
            vec!["buy seeds", "dig the beds", "fence the plot"]
        );
    }

    #[test]
    fn a_blank_line_between_nested_subtasks_does_not_end_their_subtree() {
        assert_eq!(
            child_titles(SCENARIO, "fence the plot"),
            vec!["measure the fence", "buy posts"]
        );
        assert_eq!(
            parent_title(SCENARIO, "buy posts").as_deref(),
            Some("fence the plot")
        );
    }

    #[test]
    fn a_task_at_the_parents_indent_is_not_a_child() {
        let forest = forest(SCENARIO);
        assert_eq!(titles(&forest), vec!["plan the garden", "water the lawn"]);
        assert_eq!(parent_title(SCENARIO, "water the lawn"), None);
    }
}

#[cfg(test)]
mod children_code_block_peer {
    use super::outline::*;

    const SCENARIO: &str = "children-code-block-peer";

    #[test]
    fn code_blocks_between_subtasks_do_not_end_the_subtree() {
        assert_eq!(
            child_titles(SCENARIO, "migrate the blog"),
            vec![
                "export old posts",
                "rewrite permalinks",
                "redirect old urls"
            ]
        );

        let direct = crate::repository::MarkdownTaskRepository::new(&config(SCENARIO))
            .children(&crate::test_support::at("file.md:1"));
        assert_eq!(
            titles(&direct),
            vec![
                "export old posts",
                "rewrite permalinks",
                "redirect old urls"
            ]
        );
    }

    #[test]
    fn every_subtask_after_a_code_block_keeps_its_parent() {
        for title in [
            "export old posts",
            "rewrite permalinks",
            "redirect old urls",
        ] {
            assert_eq!(
                parent_title(SCENARIO, title).as_deref(),
                Some("migrate the blog"),
                "{}",
                title
            );
        }
    }

    #[test]
    fn the_body_carries_both_code_blocks_whole() {
        assert_eq!(
            tree(SCENARIO, "migrate the blog").body,
            "* DONE export old posts\n\
             * ```sh\n  rsync -a old/ new/\n\n  echo done\n  ```\n\
             * TODO rewrite permalinks\n\
             ```yaml\npermalink: /:year/:slug/\n\n```\n\
             * TODO redirect old urls"
        );
    }

    #[test]
    fn the_task_after_the_subtree_is_a_root() {
        assert_eq!(
            titles(&forest(SCENARIO)),
            vec!["migrate the blog", "announce the move"]
        );
        assert_eq!(parent_title(SCENARIO, "announce the move"), None);
    }
}

#[cfg(test)]
mod children_code_block_in_subtask {
    use super::outline::*;

    const SCENARIO: &str = "children-code-block-in-subtask";

    #[test]
    fn a_code_block_under_a_subtask_does_not_hide_its_peers() {
        assert_eq!(
            child_titles(SCENARIO, "set up the build"),
            vec!["write the config", "add a watch script", "wire up CI"]
        );
    }

    #[test]
    fn the_subtask_keeps_its_code_block_as_body() {
        let task = tree(SCENARIO, "write the config");
        assert!(task.children.is_empty());
        assert_eq!(
            task.body,
            "- ```ts\n  export default {\n    entry: \"src/main.ts\",\n\n  };\n  ```"
        );
    }

    #[test]
    fn a_task_after_a_code_block_under_a_plain_bullet_is_found() {
        assert_eq!(
            child_titles(SCENARIO, "add a watch script"),
            vec!["ask about hot reload"]
        );
        assert_eq!(
            parent_title(SCENARIO, "ask about hot reload").as_deref(),
            Some("add a watch script")
        );
    }

    #[test]
    fn the_whole_forest_is_two_roots() {
        let forest = forest(SCENARIO);
        assert_eq!(titles(&forest), vec!["set up the build", "ship it"]);
        assert!(forest[1].children.is_empty());
        assert_eq!(
            forest[0].children[1].children[0].title,
            "ask about hot reload"
        );
    }
}

#[cfg(test)]
mod children_code_block_deep {
    use super::outline::*;

    const SCENARIO: &str = "children-code-block-deep";

    #[test]
    fn code_blocks_deep_in_a_subtree_do_not_hide_the_subtasks_after_them() {
        assert_eq!(
            child_titles(SCENARIO, "rebuild the kitchen"),
            vec![
                "order cabinets",
                "pick the tiles",
                "paint the walls",
                "hire a plumber",
                "install lights"
            ]
        );
    }

    #[test]
    fn a_subtask_after_two_code_blocks_four_bullets_deep_is_found() {
        assert_eq!(
            child_titles(SCENARIO, "order cabinets"),
            vec!["confirm the measurements"]
        );
        assert_eq!(
            parent_title(SCENARIO, "confirm the measurements").as_deref(),
            Some("order cabinets")
        );
    }

    #[test]
    fn the_hierarchy_holds_through_code_blocks_at_every_level() {
        let root = tree(SCENARIO, "rebuild the kitchen");
        let tiles = &root.children[1];
        assert_eq!(tiles.title, "pick the tiles");
        assert_eq!(tiles.children.len(), 1);
        assert_eq!(tiles.children[0].title, "order tile samples");
        assert_eq!(tiles.children[0].children.len(), 1);
        assert_eq!(tiles.children[0].children[0].title, "compare samples");
    }

    #[test]
    fn leaf_subtasks_have_no_children() {
        for title in [
            "paint the walls",
            "hire a plumber",
            "install lights",
            "clean up",
        ] {
            assert!(child_titles(SCENARIO, title).is_empty(), "{}", title);
        }
    }

    #[test]
    fn a_heading_inside_a_code_block_does_not_cut_off_the_parent() {
        assert_eq!(
            parent_title(SCENARIO, "install lights").as_deref(),
            Some("rebuild the kitchen")
        );

        let matched: Vec<_> = tasks(SCENARIO)
            .into_iter()
            .filter(|task| task.title == "install lights")
            .collect();
        let roots = crate::repository::MarkdownTaskRepository::new(&config(SCENARIO))
            .with_ancestors(matched);
        assert_eq!(titles(&roots), vec!["rebuild the kitchen"]);
        assert_eq!(titles(&roots[0].children), vec!["install lights"]);
    }

    #[test]
    fn a_task_line_inside_a_code_block_is_not_a_task() {
        assert_eq!(
            titles(&tasks(SCENARIO)),
            vec![
                "rebuild the kitchen",
                "order cabinets",
                "confirm the measurements",
                "pick the tiles",
                "order tile samples",
                "compare samples",
                "paint the walls",
                "hire a plumber",
                "install lights",
                "clean up"
            ]
        );
    }

    #[test]
    fn the_whole_forest_is_two_roots() {
        assert_eq!(
            titles(&forest(SCENARIO)),
            vec!["rebuild the kitchen", "clean up"]
        );
    }
}

#[cfg(test)]
mod code_block_not_tasks {
    use super::outline::*;

    const SCENARIO: &str = "code-block-not-tasks";

    #[test]
    fn task_lines_inside_a_code_block_are_not_found() {
        assert_eq!(
            titles(&tasks(SCENARIO)),
            vec!["document the syntax", "real subtask after code", "tidy up"]
        );
    }

    #[test]
    fn flush_left_code_does_not_end_the_subtree() {
        assert_eq!(
            child_titles(SCENARIO, "document the syntax"),
            vec!["real subtask after code"]
        );
    }

    #[test]
    fn a_heading_inside_code_does_not_cut_off_the_parent() {
        assert_eq!(
            parent_title(SCENARIO, "real subtask after code").as_deref(),
            Some("document the syntax")
        );
        assert_eq!(parent_title(SCENARIO, "tidy up"), None);
    }
}

#[cfg(test)]
mod code_block_fences {
    use super::outline::*;

    const SCENARIO: &str = "code-block-fences";

    #[test]
    fn every_fence_variant_closes_where_it_should() {
        assert_eq!(
            child_titles(SCENARIO, "fence variants"),
            vec![
                "tilde fence",
                "four backticks",
                "tilde does not close backticks",
                "uneven fences",
                "after uneven fences"
            ]
        );
    }

    #[test]
    fn an_unclosed_fence_hides_nothing() {
        assert_eq!(
            child_titles(SCENARIO, "unclosed fence owner"),
            vec!["seen despite the unclosed fence"]
        );
    }

    #[test]
    fn no_task_looking_line_inside_a_fence_is_a_task() {
        assert_eq!(
            titles(&tasks(SCENARIO)),
            vec![
                "fence variants",
                "tilde fence",
                "four backticks",
                "tilde does not close backticks",
                "uneven fences",
                "after uneven fences",
                "unclosed fence owner",
                "seen despite the unclosed fence"
            ]
        );
    }
}

/// Writes around code blocks, each against a copy of the scenario so the
/// test-vault itself is never changed.
#[cfg(test)]
mod code_block_mutations {
    use super::outline::*;
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::index::{IndexTarget, index_task, index_vault};
    use crate::task_edit::{TaskFields, task_capture, task_set_fields};
    use std::collections::HashMap;
    use tempfile::TempDir;

    const SCENARIO: &str = "code-block-mutations";

    fn copy() -> (TempDir, AgendaConfig) {
        crate::test_support::TempVault::from_scenario(SCENARIO, &["file.md"]).into_parts()
    }

    fn lines(dir: &TempDir) -> Vec<String> {
        std::fs::read_to_string(dir.path().join("file.md"))
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn original() -> Vec<String> {
        std::fs::read_to_string(vault_path(SCENARIO).join("file.md"))
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn a_captured_subtask_lands_after_the_code_block() {
        let (dir, config) = copy();

        task_capture(
            &config,
            "new child",
            "file.md:1",
            None,
            &HashMap::new(),
            &[],
        )
        .unwrap();

        let after = lines(&dir);
        let before = original();
        assert_eq!(after[..7], before[..7], "the code block is untouched");
        assert_eq!(after[7], "  * TODO new child");
        assert_eq!(after[8..], before[7..]);

        let parent = crate::repository::MarkdownTaskRepository::new(&config)
            .tree(&crate::test_support::at("file.md:1"));
        let children: Vec<&str> = parent.children.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(children, vec!["existing child", "new child"]);
    }

    #[test]
    fn a_captured_subtask_is_indented_like_the_real_child_not_the_code() {
        let (dir, config) = copy();

        let id = task_capture(
            &config,
            "captured child",
            "file.md:8",
            None,
            &HashMap::new(),
            &[],
        )
        .unwrap();

        assert_eq!(id.to_string(), "file.md:13");
        assert_eq!(lines(&dir)[12], "    * TODO captured child");

        let parent = crate::repository::MarkdownTaskRepository::new(&config)
            .tree(&crate::test_support::at("file.md:8"));
        let children: Vec<&str> = parent.children.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(children, vec!["real child", "captured child"]);
    }

    #[test]
    fn the_body_is_the_whole_code_block_and_the_subtask_after_it() {
        let task = tree(SCENARIO, "task with a code body");
        assert_eq!(
            task.body,
            "```js\nconst flush = true;\n\n```\n- TODO subtask under the code body"
        );
        assert_eq!(task.children.len(), 1);
    }

    #[test]
    fn replacing_the_body_leaves_no_line_of_the_code_block_behind() {
        let (dir, config) = copy();

        task_set_fields(
            &config,
            &crate::test_support::at("file.md:13"),
            &TaskFields {
                body: Some("replaced"),
                ..Default::default()
            },
        )
        .unwrap();

        let after = lines(&dir);
        assert_eq!(after[13].trim(), "replaced");
        assert_eq!(after[14], "- DONE sibling at the end");
        assert!(!after.iter().any(|line| line.contains("const flush")));
        assert_eq!(after.len(), original().len() - 4);
    }

    #[test]
    fn indexing_leaves_a_task_line_inside_a_code_block_alone() {
        let (dir, config) = copy();

        let report = index_vault(&config).unwrap();

        let after = lines(&dir);
        assert_eq!(after[21], "    - TODO an example, not a task");
        assert!(after[0].contains("@id("));
        assert_eq!(report.tasks, 8);
    }

    #[test]
    fn indexing_a_task_line_inside_a_code_block_is_refused() {
        let (dir, config) = copy();

        assert!(index_task(&config, &IndexTarget::address("file.md:22")).is_err());
        assert_eq!(lines(&dir), original());
    }
}

/// A portal embeds a bullet by id, so a bullet — task or not — has to answer
/// for itself: where it is, what it says, what hangs under it.
#[cfg(test)]
mod portals {
    use super::scenarios::*;
    use crate::bullet::{bullet_by_address, bullet_by_uid, bullet_set};
    use crate::config::AgendaConfig;
    use crate::search::search_text;

    fn config() -> AgendaConfig {
        AgendaConfig::new(vault_path("portals"))
    }

    #[test]
    fn a_plain_bullet_resolves_by_uid_with_its_continuation_and_subtree() {
        let bullet = bullet_by_uid(&config(), "c1").unwrap();

        assert_eq!(bullet.address, "a.md:2");
        assert_eq!(bullet.path, "0.0");
        assert_eq!(bullet.uid.as_deref(), Some("c1"));
        assert_eq!(bullet.text, "first child @id(c1)\ncontinuation line");
        assert_eq!(bullet.body, "- TODO grandchild @id(t1)");
        assert!(bullet.task.is_none(), "not a task line");
    }

    #[test]
    fn a_subtree_is_dedented_to_its_direct_children() {
        let bullet = bullet_by_uid(&config(), "p1").unwrap();

        assert_eq!(bullet.path, "0");
        assert_eq!(bullet.text, "Project @id(p1)");
        assert_eq!(
            bullet.body,
            "- first child @id(c1)\n  continuation line\n  - TODO grandchild @id(t1)\n- second child"
        );
    }

    #[test]
    fn a_task_line_carries_its_task() {
        let bullet = bullet_by_uid(&config(), "t1").unwrap();

        let task = bullet.task.expect("a task line resolves its task");
        assert_eq!(task.id, "a.md:4");
        assert_eq!(task.title, "grandchild");
        assert_eq!(task.uid.as_deref(), Some("t1"));
    }

    #[test]
    fn a_source_that_does_not_exist_is_none() {
        assert_eq!(bullet_by_uid(&config(), "zz"), None);
    }

    fn copy() -> (tempfile::TempDir, AgendaConfig) {
        crate::test_support::TempVault::from_scenario("portals", &["a.md", "sub/b.md"]).into_parts()
    }

    fn read(dir: &tempfile::TempDir, name: &str) -> String {
        std::fs::read_to_string(dir.path().join(name)).unwrap()
    }

    fn a_md_with_second_line_block(block: &str) -> String {
        let original = std::fs::read_to_string(vault_path("portals").join("a.md")).unwrap();
        let lines: Vec<&str> = original.lines().collect();
        let mut out = vec![lines[0].to_string()];
        out.push(block.to_string());
        out.extend(lines[4..].iter().map(|l| l.to_string()));
        out.join("\n") + "\n"
    }

    /// The subtree under `c1` is replaced and nothing around it moves: the
    /// second child, the portal line and the other file are byte for byte as
    /// they were.
    #[test]
    fn setting_a_body_replaces_the_subtree_and_nothing_else() {
        let (dir, config) = copy();
        let before_b = read(&dir, "sub/b.md");

        let bullet = bullet_set(
            &config,
            "c1",
            None,
            Some("- new one\n  - nested\n- new two"),
        )
        .unwrap();

        assert_eq!(bullet.body, "- new one\n  - nested\n- new two");
        assert_eq!(bullet.text, "first child @id(c1)\ncontinuation line");
        assert_eq!(
            read(&dir, "a.md"),
            a_md_with_second_line_block(
                "  - first child @id(c1)\n    continuation line\n    - new one\n      - nested\n    - new two"
            )
        );
        assert_eq!(read(&dir, "sub/b.md"), before_b);
    }

    /// A text that dropped the id gets it back: an identity must not die on an
    /// edit made through a portal.
    #[test]
    fn setting_a_text_keeps_the_id_and_writes_continuation_at_the_child_indent() {
        let (dir, config) = copy();

        let bullet = bullet_set(&config, "c1", Some("renamed\nstill renamed"), None).unwrap();

        assert_eq!(bullet.uid.as_deref(), Some("c1"));
        assert_eq!(bullet.text, "renamed @id(c1)\nstill renamed");
        assert_eq!(bullet.body, "- TODO grandchild @id(t1)");
        assert_eq!(
            read(&dir, "a.md"),
            a_md_with_second_line_block(
                "  - renamed @id(c1)\n    still renamed\n    - TODO grandchild @id(t1)"
            )
        );
    }

    /// An `@id(` in inline code is text: the stamp goes on the line, not into the code.
    #[test]
    fn a_text_quoting_an_id_in_code_keeps_the_bullet_its_own() {
        let (dir, config) = copy();

        let bullet = bullet_set(&config, "c1", Some("run `@id(x)` now"), None).unwrap();

        assert_eq!(bullet.uid.as_deref(), Some("c1"));
        assert_eq!(
            read(&dir, "a.md"),
            a_md_with_second_line_block(
                "  - run `@id(x)` now @id(c1)\n    - TODO grandchild @id(t1)"
            )
        );
    }

    #[test]
    fn an_empty_body_removes_the_subtree_and_keeps_the_continuation() {
        let (dir, config) = copy();

        let bullet = bullet_set(&config, "c1", None, Some("")).unwrap();

        assert_eq!(bullet.body, "");
        assert_eq!(
            read(&dir, "a.md"),
            a_md_with_second_line_block("  - first child @id(c1)\n    continuation line")
        );
    }

    #[test]
    fn a_write_to_an_unknown_id_or_a_handed_in_vault_is_refused() {
        let (_dir, config) = copy();
        assert!(bullet_set(&config, "zz", Some("x"), None).is_err());

        let handed_in = AgendaConfig::from_content(
            [("a.md".to_string(), "- x @id(1)\n".to_string())]
                .into_iter()
                .collect(),
        );
        assert!(bullet_set(&handed_in, "1", Some("y"), None).is_err());
    }

    /// The reverse lookup before a source is deleted: every reference to it,
    /// wherever it is — and not one inside a code block.
    #[test]
    fn a_literal_search_finds_every_reference_outside_code() {
        let config = config();

        let found: Vec<String> = search_text(&config, "![[id:c1]]")
            .into_iter()
            .map(|m| m.address)
            .collect();
        assert_eq!(found, vec!["a.md:6"]);

        let found: Vec<String> = search_text(&config, "![[id:p1]]")
            .into_iter()
            .map(|m| m.address)
            .collect();
        assert_eq!(found, vec!["sub/b.md:1"]);

        assert!(search_text(&config, "![[id:none]]").is_empty());
        assert!(search_text(&config, "").is_empty());
    }

    #[test]
    fn a_huge_literal_search_answers_without_panicking() {
        let config = config();
        let needle = "x(".repeat(2_000_000);
        assert!(search_text(&config, &needle).is_empty());
    }

    #[test]
    fn a_bullet_resolves_by_address_too() {
        let bullet = bullet_by_address(&config(), "sub/b.md:1").unwrap();
        assert_eq!(bullet.text, "![[id:p1]]");
        assert_eq!(bullet.uid, None);
        assert_eq!(bullet.path, "0");

        assert!(bullet_by_address(&config(), "a.md:8").is_err(), "a heading");
        assert!(
            bullet_by_address(&config(), "a.md:99").is_err(),
            "past the end"
        );
        assert!(
            bullet_by_address(&config(), "nope.md:1").is_err(),
            "no such file"
        );
    }
}

/// `bullet-add` puts one line under a bullet named by id, first or last among
/// its children, and touches nothing else: every case below is the original
/// file with exactly one line inserted.
#[cfg(test)]
mod bullet_add {
    use super::scenarios::*;
    use crate::bullet::{ChildPosition, bullet_add, bullet_append_to_file};
    use crate::config::AgendaConfig;

    fn copy() -> (tempfile::TempDir, AgendaConfig) {
        crate::test_support::TempVault::from_scenario("bullet-add", &["a.md", "b.md", "empty.md"])
            .into_parts()
    }

    /// The scenario file with `line` inserted before its 1-based line `at`.
    fn original_with(line: &str, at: usize) -> String {
        let original = std::fs::read_to_string(vault_path("bullet-add").join("a.md")).unwrap();
        let mut lines: Vec<&str> = original.lines().collect();
        lines.insert(at - 1, line);
        lines.join("\n") + "\n"
    }

    /// Adds under `uid` and checks the file is the original plus `expected` at
    /// line `at`, and that the answer is the new line re-read.
    fn assert_added(uid: &str, position: ChildPosition, expected: &str, at: usize) {
        let (dir, config) = copy();

        let bullet = bullet_add(&config, uid, "new line", position).unwrap();

        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.md")).unwrap(),
            original_with(expected, at)
        );
        assert_eq!(bullet.address, format!("a.md:{}", at));
        assert_eq!(bullet.text, "new line");
    }

    #[test]
    fn first_lands_before_the_first_child() {
        assert_added("d1", ChildPosition::First, "  - new line", 2);
    }

    #[test]
    fn last_lands_after_the_whole_deep_subtree() {
        assert_added("d1", ChildPosition::Last, "  - new line", 6);
    }

    #[test]
    fn a_parent_without_children_gets_one_after_its_continuation() {
        assert_added("l1", ChildPosition::Last, "  - new line", 8);
        assert_added("l1", ChildPosition::First, "  - new line", 8);
    }

    #[test]
    fn the_new_line_takes_the_parents_marker() {
        assert_added("s1", ChildPosition::Last, "  * new line", 9);
    }

    #[test]
    fn four_space_nesting_is_kept() {
        assert_added("f1", ChildPosition::Last, "    - new line", 11);
    }

    #[test]
    fn a_blank_line_inside_the_body_is_content() {
        assert_added("b1", ChildPosition::Last, "  - new line", 15);
    }

    #[test]
    fn a_bullet_inside_a_fence_is_not_the_end_of_the_body() {
        assert_added("k1", ChildPosition::Last, "  - new line", 21);
    }

    #[test]
    fn a_file_gets_a_top_level_line_after_its_last_written_line() {
        let (dir, config) = copy();

        let bullet = bullet_append_to_file(&config, "b.md", "new line").unwrap();

        assert_eq!(
            std::fs::read_to_string(dir.path().join("b.md")).unwrap(),
            "- first\n  - nested\n    ```\n- fenced, not a bullet\n    ```\n- new line\n\n"
        );
        assert_eq!(bullet.address, "b.md:6");
        assert_eq!(bullet.path, "1");
    }

    #[test]
    fn an_empty_file_gets_its_first_line_and_a_missing_one_is_refused() {
        let (dir, config) = copy();

        let bullet = bullet_append_to_file(&config, "empty.md", "new line").unwrap();

        assert_eq!(
            std::fs::read_to_string(dir.path().join("empty.md")).unwrap(),
            "- new line\n"
        );
        assert_eq!(bullet.address, "empty.md:1");
        assert!(bullet_append_to_file(&config, "nope.md", "x").is_err());
        assert!(bullet_append_to_file(&config, "../a.md", "x").is_err());
    }

    #[test]
    fn an_unknown_uid_or_a_text_that_is_not_one_line_is_refused() {
        let (dir, config) = copy();

        assert!(bullet_add(&config, "zz", "x", ChildPosition::Last).is_err());
        assert!(bullet_add(&config, "d1", "  ", ChildPosition::Last).is_err());
        assert!(bullet_add(&config, "d1", "one\ntwo", ChildPosition::Last).is_err());

        let handed_in = AgendaConfig::from_content(
            [("a.md".to_string(), "- x @id(1)\n".to_string())]
                .into_iter()
                .collect(),
        );
        assert!(bullet_add(&handed_in, "1", "y", ChildPosition::Last).is_err());

        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.md")).unwrap(),
            std::fs::read_to_string(vault_path("bullet-add").join("a.md")).unwrap()
        );
    }
}

/// A task's address is `path:line`, and a line inserted above it moves the task
/// without telling the client holding the old address. A write aimed at that
/// address used to land on whatever line now sits there — a plain bullet took a
/// task's whole body as its own subtree. A write whose address no longer holds a
/// task is refused, and a client that knows the task's `@id` can name it instead.
#[cfg(test)]
mod stale_address {
    use super::scenarios::*;
    use crate::cli::{handle_change, handle_set};
    use crate::config::AgendaConfig;
    use crate::task_edit::TagChange;
    use crate::task_edit::{LineChange, TaskFields, task_change, task_line_set};

    fn restore(original: &str) {
        std::fs::write(vault_path("stale-address").join("tasks.md"), original).unwrap();
    }

    fn read() -> String {
        std::fs::read_to_string(vault_path("stale-address").join("tasks.md")).unwrap()
    }

    #[test]
    fn set_refuses_a_line_that_is_not_a_task() {
        let original = read();
        let config = AgendaConfig::new(vault_path("stale-address"));

        let response = crate::cli::answer(handle_set(
            &config,
            Some("tasks.md:2"),
            None,
            None,
            &TaskFields {
                body: Some("- the body of some other task"),
                ..Default::default()
            },
        ));
        let after = read();
        restore(&original);

        assert_eq!(response["code"], 400, "response: {}", response);
        assert_eq!(after, original);
    }

    #[test]
    fn a_raw_line_write_refuses_a_line_that_is_not_a_task() {
        let original = read();
        let config = AgendaConfig::new(vault_path("stale-address"));

        let result = task_line_set(
            &config,
            &crate::test_support::at("tasks.md:2"),
            "* TODO replaced",
        );
        let after = read();
        restore(&original);

        assert!(result.is_err());
        assert_eq!(after, original);
    }

    #[test]
    fn change_refuses_a_line_that_is_not_a_task() {
        let original = read();
        let config = AgendaConfig::new(vault_path("stale-address"));

        let state = task_change(
            &config,
            &crate::test_support::at("tasks.md:2"),
            &LineChange {
                state: Some("DONE"),
                ..Default::default()
            },
        );
        let property = task_change(
            &config,
            &crate::test_support::at("tasks.md:4"),
            &LineChange {
                property: Some(("priority", Some("1"))),
                ..Default::default()
            },
        );
        let after = read();
        restore(&original);

        assert!(state.is_err());
        assert!(property.is_err());
        assert_eq!(after, original);
    }

    #[test]
    fn set_by_uid_writes_the_task_wearing_it() {
        let original = read();
        let config = AgendaConfig::new(vault_path("stale-address"));

        let response = crate::cli::answer(handle_set(
            &config,
            None,
            Some("s2"),
            None,
            &TaskFields {
                body: Some("- rewritten note"),
                ..Default::default()
            },
        ));
        let after = read();
        restore(&original);

        assert_eq!(response["code"], 200, "response: {}", response);
        assert_eq!(response["task"]["id"], "tasks.md:3");
        assert!(after.contains("* TODO second task @id(s2)\n    - rewritten note\n"));
        assert!(after.contains("* TODO first task\n    - a plain bullet under it\n"));
    }

    #[test]
    fn change_by_uid_edits_the_task_wearing_it() {
        let original = read();
        let config = AgendaConfig::new(vault_path("stale-address"));

        let property = vec!["priority".to_string(), "1".to_string()];
        let response = crate::cli::answer(handle_change(
            &config,
            None,
            Some("s2"),
            Some("DONE"),
            Some(&property),
            &TagChange::default(),
        ));
        let after = read();
        restore(&original);

        assert_eq!(response["code"], 200, "response: {}", response);
        assert_eq!(response["task"]["id"], "tasks.md:3");
        assert!(
            after.contains("* DONE second task @id(s2) @priority(1)\n"),
            "after: {}",
            after
        );
        assert!(after.contains("* TODO first task\n"));
    }

    #[test]
    fn change_by_an_unknown_uid_writes_nothing() {
        let original = read();
        let config = AgendaConfig::new(vault_path("stale-address"));

        let response = crate::cli::answer(handle_change(
            &config,
            None,
            Some("nope"),
            Some("DONE"),
            None,
            &TagChange::default(),
        ));
        let after = read();
        restore(&original);

        assert_eq!(response["code"], 404, "response: {}", response);
        assert_eq!(after, original);
    }

    #[test]
    fn a_change_is_written_whole_or_not_at_all() {
        let original = read();
        let config = AgendaConfig::new(vault_path("stale-address"));
        let property = vec!["k".to_string(), "v".to_string()];

        crate::cli::answer(handle_change(
            &config,
            None,
            Some("s2"),
            Some("NOT_A_STATE"),
            Some(&property),
            &TagChange::default(),
        ));
        let after = read();
        restore(&original);

        assert_eq!(
            after.contains("NOT_A_STATE"),
            after.contains("@k(v)"),
            "after: {}",
            after
        );
    }

    #[test]
    fn change_refuses_both_an_address_and_a_uid() {
        let config = AgendaConfig::new(vault_path("stale-address"));

        let response = crate::cli::answer(handle_change(
            &config,
            Some("tasks.md:3"),
            Some("s2"),
            Some("DONE"),
            None,
            &TagChange::default(),
        ));

        assert_eq!(response["code"], 400, "response: {}", response);
    }

    #[test]
    fn set_by_an_unknown_uid_writes_nothing() {
        let original = read();
        let config = AgendaConfig::new(vault_path("stale-address"));

        let response = crate::cli::answer(handle_set(
            &config,
            None,
            Some("nope"),
            None,
            &TaskFields {
                body: Some("- lost"),
                ..Default::default()
            },
        ));
        let after = read();
        restore(&original);

        assert_eq!(response["code"], 404, "response: {}", response);
        assert_eq!(after, original);
    }
}

/// Templates sit in `.agenda/templates/`, and a template's content does not exist
/// for anything but inserting it: the walk skips every dot-directory, so no read
/// or write of the vault's content reaches them.
#[cfg(test)]
mod hidden_templates {
    use super::scenarios::*;
    use crate::bullet::bullet_by_uid;
    use crate::config::AgendaConfig;
    use crate::files::files_list;
    use crate::index::index_vault;
    use crate::query::GrepStrategy;
    use crate::repository::MarkdownTaskRepository;
    use crate::search::search_text;

    const TEMPLATE: &str = ".agenda/templates/meeting.md";

    fn config() -> AgendaConfig {
        AgendaConfig::new(vault_path("hidden-templates"))
    }

    #[test]
    fn get_finds_only_the_task_outside_the_templates() {
        let config = config();
        let repo = MarkdownTaskRepository::new(&config);
        let all: Vec<String> = repo
            .load_all_tasks(true)
            .unwrap()
            .into_iter()
            .map(|task| task.title)
            .collect();
        let grepped: Vec<String> = repo
            .load_tasks_for_query(&GrepStrategy::All, false)
            .unwrap()
            .into_iter()
            .map(|task| task.title)
            .collect();

        assert_eq!(all, vec!["visible task"]);
        assert_eq!(grepped, vec!["visible task"]);
    }

    #[test]
    fn search_does_not_reach_a_template() {
        assert!(search_text(&config(), "zanzibar").is_empty());
    }

    #[test]
    fn files_does_not_list_a_template() {
        assert_eq!(files_list(&config()), vec!["note.md"]);
    }

    #[test]
    fn an_id_inside_a_template_names_no_bullet() {
        assert_eq!(bullet_by_uid(&config(), "tpl1"), None);
    }

    #[test]
    fn index_writes_nothing_into_a_template() {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join(".agenda/templates")).unwrap();
        for name in ["note.md", TEMPLATE] {
            std::fs::copy(
                vault_path("hidden-templates").join(name),
                dir.path().join(name),
            )
            .unwrap();
        }
        let config = AgendaConfig::new(dir.path().to_path_buf());

        let report = index_vault(&config).unwrap();

        assert_eq!(report.tasks, 1);
        assert_eq!(
            std::fs::read_to_string(dir.path().join(TEMPLATE)).unwrap(),
            std::fs::read_to_string(vault_path("hidden-templates").join(TEMPLATE)).unwrap()
        );
    }
}

/// `search-bullets`: every word of the query in a bullet — its line and its
/// continuation — case-insensitive, exact letters, with the bullet's place in the
/// outline so a client can draw where it is and go there.
#[cfg(test)]
mod search_bullets {
    use super::scenarios::*;
    use crate::bullet_search::search_bullets;
    use crate::config::AgendaConfig;

    fn config() -> AgendaConfig {
        AgendaConfig::new(vault_path("search-bullets"))
    }

    fn addresses(query: &str) -> Vec<String> {
        search_bullets(&config(), query, 50)
            .unwrap()
            .matches
            .into_iter()
            .map(|m| m.address)
            .collect()
    }

    /// A word too long to build a search from is the input's fault: a 400, as
    /// every other refusal of what was asked.
    #[test]
    fn a_word_too_long_to_search_for_is_a_400() {
        use crate::cli::{Args, CliOutput, output_for};
        use clap::Parser;
        let vault = vault_path("search-bullets").to_string_lossy().to_string();
        let word = "garden".repeat(60_000);
        let answer = match output_for(&Args::parse_from([
            "agenda-core",
            "--vault-dir",
            &vault,
            "search-bullets",
            "--text",
            &word,
        ])) {
            CliOutput::Json(answer) => answer,
            _ => panic!("expected a JSON answer"),
        };

        assert_eq!(answer["code"], 400, "{}", answer["error"]);
    }

    #[test]
    fn every_word_anywhere_ranked_phrase_then_first_line_then_vault_order() {
        assert_eq!(
            addresses("garden bed"),
            vec![
                "notes.md:1",
                "notes.md:4",
                "notes.md:12",
                "notes.md:6",
                "notes.md:5"
            ]
        );
    }

    #[test]
    fn a_match_carries_its_place_task_trail_and_hits() {
        let found = search_bullets(&config(), "garden bed", 50).unwrap();
        let dig = &found.matches[1];

        assert_eq!(dig.file, "notes.md");
        assert_eq!(dig.path, "0.0.0");
        assert_eq!(dig.uid.as_deref(), Some("7"));
        assert_eq!(dig.text, "TODO dig the garden bed before @due(2026-10-01)");
        let task = dig.task.as_ref().expect("a task line");
        assert_eq!(task.id, "notes.md:4");
        assert_eq!(task.state, "TODO");
        let trail: Vec<(&str, Option<&str>)> = dig
            .trail
            .iter()
            .map(|step| (step.text.as_str(), step.uid.as_deref()))
            .collect();
        assert_eq!(
            trail,
            vec![
                ("# Projects", None),
                ("the slow **garden** plan", Some("2"))
            ]
        );
        assert_eq!(dig.hits, vec![[13, 19], [20, 23]]);
    }

    #[test]
    fn a_paragraph_outside_any_bullet_is_its_own_match() {
        let found = search_bullets(&config(), "loose", 50).unwrap();

        assert_eq!(found.matches.len(), 1);
        let paragraph = &found.matches[0];
        assert_eq!(paragraph.address, "notes.md:1");
        assert_eq!(paragraph.path, "");
        assert!(paragraph.trail.is_empty());
        assert_eq!(paragraph.text, "A loose garden bed paragraph");
    }

    #[test]
    fn a_continuation_line_is_part_of_its_bullet() {
        let found = search_bullets(&config(), "compost", 50).unwrap();

        assert_eq!(found.matches.len(), 1);
        assert_eq!(found.matches[0].address, "notes.md:6");
        assert_eq!(
            found.matches[0].text,
            "wrapped bullet\ncompost for the garden bed on its second line"
        );
        assert_eq!(found.matches[0].path, "0.1");
    }

    #[test]
    fn code_an_id_and_a_template_are_never_found() {
        assert!(addresses("in code").is_empty());
        assert!(addresses("gardenbed").is_empty());
        assert!(addresses("template holds").is_empty());
    }

    #[test]
    fn letters_are_exact_and_offsets_are_utf16() {
        let found = search_bullets(&config(), "żółw", 50).unwrap();
        assert_eq!(found.matches.len(), 1);
        assert_eq!(found.matches[0].address, "notes.md:12");
        assert_eq!(found.matches[0].hits, vec![[0, 4]]);

        let garden = search_bullets(&config(), "garden żółw", 50).unwrap();
        assert_eq!(garden.matches[0].hits, vec![[0, 4], [5, 11]]);

        assert!(addresses("zolw").is_empty());
        assert_eq!(addresses("GARDEN BED").len(), 5);
    }

    #[test]
    fn a_short_query_is_answered_without_searching_and_a_limit_truncates() {
        let short = search_bullets(&config(), " ga ", 50).unwrap();
        assert!(short.too_short);
        assert!(short.matches.is_empty());

        let limited = search_bullets(&config(), "garden bed", 2).unwrap();
        assert_eq!(limited.matches.len(), 2);
        assert!(limited.truncated);
        assert!(
            !search_bullets(&config(), "garden bed", 50)
                .unwrap()
                .truncated
        );
    }

    #[test]
    fn a_quoted_phrase_is_one_word() {
        assert_eq!(addresses("\"bed of the\""), vec!["notes.md:5"]);
        assert!(addresses("\"garden words\"").is_empty());
    }

    #[test]
    fn handed_in_content_is_searched_the_same_way() {
        let handed_in = AgendaConfig::from_content(
            [(
                "a.md".to_string(),
                std::fs::read_to_string(vault_path("search-bullets").join("notes.md")).unwrap(),
            )]
            .into_iter()
            .collect(),
        );
        let found: Vec<String> = search_bullets(&handed_in, "garden bed", 50)
            .unwrap()
            .matches
            .into_iter()
            .map(|m| m.address)
            .collect();
        assert_eq!(
            found,
            vec!["a.md:1", "a.md:4", "a.md:12", "a.md:6", "a.md:5"]
        );
    }
}

#[cfg(test)]
mod get_not_a_task {
    use super::scenarios::*;
    use crate::cli::{handle_get_by_id, handle_task};
    use crate::config::AgendaConfig;
    use serde_json::Value;

    fn get(address: &str) -> Value {
        let config = AgendaConfig::new(vault_path("get-not-a-task"));
        crate::cli::answer(handle_get_by_id(&config, address))["task"].clone()
    }

    #[test]
    fn a_task_is_answered() {
        assert_eq!(get("notes.md:1")["title"], "a task");
    }

    #[test]
    fn a_plain_bullet_answers_null() {
        assert!(get("notes.md:2").is_null());
        assert!(get("notes.md:3").is_null());
    }

    #[test]
    fn a_line_in_a_code_block_answers_null() {
        assert!(get("notes.md:6").is_null());
    }

    #[test]
    fn a_missing_file_or_line_answers_null() {
        assert!(get("nowhere.md:1").is_null());
        assert!(get("notes.md:999").is_null());
    }

    #[test]
    fn a_uid_nothing_wears_answers_null() {
        let config = AgendaConfig::new(vault_path("get-not-a-task"));
        let answer = crate::cli::answer(handle_task(&config, None, Some("zz")));
        assert!(answer["task"].is_null(), "{}", answer);
        assert!(answer.get("code").is_none(), "{}", answer);
    }

    #[test]
    fn a_task_named_two_ways_or_none_is_refused() {
        let config = AgendaConfig::new(vault_path("get-not-a-task"));
        assert_eq!(
            crate::cli::answer(handle_task(&config, Some("notes.md:1"), Some("zz")))["code"],
            400
        );
        assert_eq!(
            crate::cli::answer(handle_task(&config, None, None))["code"],
            400
        );
    }
}

#[cfg(test)]
mod links_scenario {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::links::{Link, vault_links};

    fn link(from: &str, to: &str, resolved: bool) -> Link {
        Link {
            from: from.to_string(),
            to: to.to_string(),
            resolved,
        }
    }

    #[test]
    fn every_note_its_tags_and_every_link_between_files() {
        let found = vault_links(&AgendaConfig::new(vault_path("links")));

        let notes: Vec<(&str, Vec<&str>)> = found
            .notes
            .iter()
            .map(|note| {
                (
                    note.path.as_str(),
                    note.tags.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            notes,
            vec![
                ("c.md", vec![]),
                ("d.md", vec![]),
                ("index.md", vec!["project"]),
                ("notes/b.md", vec!["reading"]),
            ]
        );
        assert_eq!(
            found.links,
            vec![
                link("index.md", "Missing Note.md", false),
                link("index.md", "c.md", true),
                link("index.md", "img/pic.png", true),
                link("index.md", "notes/b.md", true),
                link("notes/b.md", "c.md", true),
                link("notes/b.md", "index.md", true),
            ]
        );
    }
}

#[cfg(test)]
mod backlinks_scenario {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::links::{backlinks, resolve_link};

    #[test]
    fn every_bullet_linking_to_a_file_with_its_trail_and_subtree() {
        let found = backlinks(
            &AgendaConfig::new(vault_path("backlinks")),
            "notes/target.md",
        );

        let summary: Vec<(&str, &str, &str, Vec<&str>)> = found
            .iter()
            .map(|each| {
                (
                    each.bullet.address.as_str(),
                    each.bullet.path.as_str(),
                    each.bullet.text.as_str(),
                    each.trail.iter().map(|step| step.text.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                (
                    "index.md:10",
                    "0.0.0",
                    "TODO see [[target]] soon",
                    vec!["projects", "reading list"],
                ),
                (
                    "index.md:15",
                    "2",
                    "[the target](notes/target.md) as a markdown link",
                    vec![],
                ),
            ]
        );
        assert_eq!(
            found[0].bullet.body,
            "- a child that also says [[target]]\n- another child"
        );
        assert!(found[0].bullet.task.is_some());
        let trail_paths: Vec<&str> = found[0]
            .trail
            .iter()
            .map(|step| step.path.as_str())
            .collect();
        assert_eq!(trail_paths, vec!["0", "0.0"]);
    }

    #[test]
    fn a_written_link_resolves_from_the_file_it_is_in() {
        let config = AgendaConfig::new(vault_path("backlinks"));

        let wiki = resolve_link(&config, "index.md", "[[target|the one]]").unwrap();
        assert_eq!((wiki.to.as_str(), wiki.resolved), ("notes/target.md", true));

        let relative = resolve_link(&config, "notes/target.md", "[x](../other.md)").unwrap();
        assert_eq!(
            (relative.to.as_str(), relative.resolved),
            ("other.md", true)
        );

        let missing = resolve_link(&config, "index.md", "[[Not Yet]]").unwrap();
        assert_eq!(
            (missing.to.as_str(), missing.resolved),
            ("Not Yet.md", false)
        );

        assert!(resolve_link(&config, "index.md", "[web](https://example.com)").is_none());
    }

    #[test]
    fn a_written_link_is_the_first_in_prose() {
        let config = AgendaConfig::new(vault_path("backlinks"));

        let first = resolve_link(&config, "index.md", "[x](other.md) then [[target]]").unwrap();
        assert_eq!(first.to, "other.md");

        assert!(resolve_link(&config, "index.md", "`[[target]]`").is_none());
    }
}

#[cfg(test)]
mod bullet_backlinks_scenario {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::links::bullet_backlinks;

    #[test]
    fn every_bullet_pointing_at_a_bullet_outside_its_subtree() {
        let found = bullet_backlinks(&AgendaConfig::new(vault_path("bullet-backlinks")), "7");

        let summary: Vec<(&str, &str, &str, bool, Vec<&str>)> = found
            .iter()
            .map(|each| {
                (
                    each.bullet.address.as_str(),
                    each.bullet.path.as_str(),
                    each.bullet.text.as_str(),
                    each.portal,
                    each.trail.iter().map(|step| step.text.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                (
                    "notes/other.md:2",
                    "0.0",
                    "TODO read [[id:7]] later",
                    false,
                    vec!["projects"]
                ),
                (
                    "notes/other.md:4",
                    "0.1",
                    "![[id:7]]",
                    true,
                    vec!["projects"]
                ),
                (
                    "notes/other.md:5",
                    "1",
                    "the old way: see ![[id:7]] inline",
                    false,
                    vec![]
                ),
                (
                    "source.md:12",
                    "1",
                    "a sibling linking [[id:7]] here",
                    false,
                    vec![]
                ),
            ]
        );
        assert_eq!(found[0].bullet.body, "- a child that also says [[id:7]]");
    }

    #[test]
    fn an_id_is_matched_whole_and_a_missing_source_is_still_pointed_at() {
        let config = AgendaConfig::new(vault_path("bullet-backlinks"));
        let addresses: Vec<String> = bullet_backlinks(&config, "70")
            .into_iter()
            .map(|each| each.bullet.address)
            .collect();
        assert_eq!(addresses, vec!["notes/other.md:7"]);
        assert!(bullet_backlinks(&config, "8").is_empty());
    }
}

#[cfg(test)]
mod file_move_scenario {
    use crate::config::AgendaConfig;
    use crate::file_move::{dir_move, file_move};
    use tempfile::TempDir;

    fn copy() -> (TempDir, AgendaConfig) {
        crate::test_support::TempVault::from_whole_scenario("file-move").into_parts()
    }

    fn read(dir: &TempDir, path: &str) -> String {
        std::fs::read_to_string(dir.path().join(path)).unwrap()
    }

    fn bullets(dir: &TempDir, path: &str) -> Vec<String> {
        read(dir, path)
            .lines()
            .filter(|line| line.starts_with("- "))
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn moving_a_file_rewrites_every_link_that_landed_on_it() {
        let (dir, config) = copy();

        let edits = file_move(&config, "notes/plan.md", "archive/2026/plan-old.md", false).unwrap();

        assert!(!dir.path().join("notes/plan.md").exists());
        assert_eq!(
            bullets(&dir, "index.md"),
            vec![
                "- see [[plan-old]], [[plan-old|the plan]] and [[plan-old#goals]]",
                "- embedded ![[plan-old]] and [plan](archive/2026/plan-old.md#goals) and [bare](archive/2026/plan-old)",
                "- `[[plan]]` in code stays, [[topic]] is a topic, ![[id:3]] is a portal",
            ]
        );
        assert!(read(&dir, "index.md").contains("```\n[[plan]]\n```"));
        assert_eq!(
            read(&dir, "archive/2026/plan-old.md"),
            "- the plan links out to [index](../../index.md) and [[topic]] and [[plan-old|itself]]\n\
             - and [a sibling](../../notes/sibling.md)\n"
        );
        assert_eq!(
            read(&dir, "notes/sibling.md"),
            "- a sibling linking [back](../archive/2026/plan-old.md)\n"
        );

        let files: Vec<(&str, usize)> = edits.iter().map(|e| (e.file.as_str(), e.line)).collect();
        assert_eq!(files.len(), 10);
        assert!(files.contains(&("archive/2026/plan-old.md", 2)));
        let first = &edits[0];
        assert_eq!(
            (
                first.file.as_str(),
                first.line,
                first.from.as_str(),
                first.to.as_str()
            ),
            ("index.md", 7, "[[plan]]", "[[plan-old]]")
        );
    }

    #[test]
    fn a_name_taken_by_the_move_keeps_every_other_link_pointing_where_it_did() {
        let (dir, config) = copy();

        file_move(&config, "topic.md", "plan.md", false).unwrap();

        assert_eq!(
            bullets(&dir, "index.md"),
            vec![
                "- see [[notes/plan]], [[notes/plan|the plan]] and [[notes/plan#goals]]",
                "- embedded ![[notes/plan]] and [plan](notes/plan.md#goals) and [bare](notes/plan)",
                "- `[[plan]]` in code stays, [[plan]] is a topic, ![[id:3]] is a portal",
            ]
        );
        assert_eq!(
            read(&dir, "notes/plan.md"),
            "- the plan links out to [index](../index.md) and [[plan]] and [[notes/plan|itself]]\n\
             - and [a sibling](sibling.md)\n"
        );
    }

    #[test]
    fn moving_a_folder_moves_everything_in_it_and_the_links_into_it() {
        let (dir, config) = copy();
        std::fs::write(dir.path().join("notes/photo.png"), [0u8, 159, 146]).unwrap();

        let edits = dir_move(&config, "notes", "archive/notes", false).unwrap();

        assert!(!dir.path().join("notes").exists());
        assert_eq!(
            std::fs::read(dir.path().join("archive/notes/photo.png")).unwrap(),
            vec![0u8, 159, 146]
        );
        assert_eq!(
            bullets(&dir, "index.md"),
            vec![
                "- see [[plan]], [[plan|the plan]] and [[notes/plan#goals]]",
                "- embedded ![[plan]] and [plan](archive/notes/plan.md#goals) and [bare](archive/notes/plan)",
                "- `[[plan]]` in code stays, [[topic]] is a topic, ![[id:3]] is a portal",
            ]
        );
        assert_eq!(
            read(&dir, "archive/notes/plan.md"),
            "- the plan links out to [index](../../index.md) and [[topic]] and [[plan|itself]]\n\
             - and [a sibling](sibling.md)\n"
        );
        assert_eq!(
            read(&dir, "archive/notes/sibling.md"),
            "- a sibling linking [back](plan.md)\n"
        );
        assert!(edits.iter().all(|edit| !edit.file.starts_with("notes/")));
    }

    #[test]
    fn a_folder_dry_run_writes_nothing_and_a_bad_folder_move_is_refused() {
        let (dir, config) = copy();
        let before = read(&dir, "index.md");

        let edits = dir_move(&config, "notes", "archive/notes", true).unwrap();
        assert!(!edits.is_empty());
        assert!(dir.path().join("notes/plan.md").exists());
        assert_eq!(read(&dir, "index.md"), before);

        assert!(dir_move(&config, "notes", "notes/inner", false).is_err());
        assert!(dir_move(&config, "notes", "topic.md", false).is_err());
        assert!(dir_move(&config, "topic.md", "elsewhere", false).is_err());
        assert!(dir_move(&config, "missing", "elsewhere", false).is_err());
        assert!(dir_move(&config, "notes", "../outside", false).is_err());
        assert!(dir.path().join("notes/plan.md").exists());
    }

    #[test]
    fn a_dry_run_answers_the_edits_and_writes_nothing() {
        let (dir, config) = copy();
        let before = read(&dir, "index.md");

        let edits = file_move(&config, "notes/plan.md", "archive/plan.md", true).unwrap();

        assert_eq!(edits.len(), 5);
        assert!(dir.path().join("notes/plan.md").exists());
        assert!(!dir.path().join("archive").exists());
        assert_eq!(read(&dir, "index.md"), before);
    }

    #[test]
    fn a_move_onto_a_file_out_of_the_vault_or_of_a_folder_is_refused() {
        let (dir, config) = copy();

        assert!(file_move(&config, "notes/plan.md", "topic.md", false).is_err());
        assert!(file_move(&config, "notes/plan.md", "../outside.md", false).is_err());
        assert!(file_move(&config, "notes", "elsewhere", false).is_err());
        assert!(file_move(&config, "missing.md", "found.md", false).is_err());
        assert!(file_move(&config, "topic.md", "topic.md", false).is_err());
        assert_eq!(read(&dir, "topic.md"), "- a topic\n");
    }

    #[test]
    fn only_the_links_change_and_every_other_byte_is_kept() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("a.md"), "x").unwrap();
        std::fs::write(
            dir.path().join("b.md"),
            "---\ntitle: b\n---\r\n- see [[a]]  \r\n\tno newline",
        )
        .unwrap();
        let config = AgendaConfig::new(dir.path().to_path_buf());

        file_move(&config, "a.md", "c.md", false).unwrap();

        assert_eq!(
            read(&dir, "b.md"),
            "---\ntitle: b\n---\r\n- see [[c]]  \r\n\tno newline"
        );
        assert_eq!(read(&dir, "c.md"), "x");
    }
}

#[cfg(test)]
mod file_references_scenario {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::links::file_references;

    #[test]
    fn what_deleting_a_file_would_break() {
        let found = file_references(
            &AgendaConfig::new(vault_path("file-references")),
            "target.md",
        );

        let files: Vec<(&str, Vec<&str>)> = found
            .files
            .iter()
            .map(|each| {
                (
                    each.file.as_str(),
                    each.bullets
                        .iter()
                        .map(|b| b.bullet.text.as_str())
                        .collect(),
                )
            })
            .collect();
        assert_eq!(
            files,
            vec![("index.md", vec!["a bullet linking [the target](target.md)"])]
        );

        let portals: Vec<(&str, &str, Vec<&str>)> = found
            .portals
            .iter()
            .map(|each| {
                (
                    each.uid.as_str(),
                    each.text.as_str(),
                    each.references.iter().map(|r| r.address.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(
            portals,
            vec![("7", "the first bullet", vec!["index.md:12", "other.md:1"])]
        );
    }

    /// One pass for every id answers what a search per id would.
    #[test]
    fn one_pass_finds_what_a_search_per_id_does() {
        use crate::search::{search_bullet_links, search_text};
        let config = AgendaConfig::new(vault_path("file-references"));
        let uids = ["7".to_string(), "absent".to_string()]
            .into_iter()
            .collect();
        let found = search_bullet_links(&config, &uids);

        assert_eq!(
            found.get("7").cloned().unwrap_or_default(),
            search_text(&config, "[[id:7]]")
        );
        assert!(!found.contains_key("absent"));
    }
}

/// An overlay: the scenario's directory with `notes.md` and `fresh.md` handed
/// in, as a client holding unwritten edits sends them.
#[cfg(test)]
mod overlay_scenario {
    use super::scenarios::*;
    use crate::bullet::bullet_by_uid;
    use crate::bullet_search::search_bullets;
    use crate::cli::{Args, CliOutput, handle_get_filtered_tasks, output_for};
    use crate::config::AgendaConfig;
    use crate::files::{content_sha256, files_list};
    use clap::Parser;
    use std::collections::BTreeMap;

    const NOTES: &str = "- TODO kept on disk @id(k1)\n- TODO typed in the browser @id(t1)\n- a portal source, edited @id(p1)\n  - its child\n";
    const FRESH: &str = "- TODO born in memory\n";

    fn held() -> BTreeMap<String, String> {
        [("notes.md", NOTES), ("fresh.md", FRESH)]
            .into_iter()
            .map(|(path, content)| (path.to_string(), content.to_string()))
            .collect()
    }

    fn config() -> AgendaConfig {
        AgendaConfig::load_with_overlay(vault_path("overlay"), held()).unwrap()
    }

    fn titles(answer: &serde_json::Value) -> Vec<String> {
        answer
            .as_array()
            .unwrap()
            .iter()
            .map(|task| task["title"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn a_query_reads_the_overlay_over_the_disk() {
        let answer = crate::cli::answer(handle_get_filtered_tasks(
            &config(),
            &Some("state:TODO".to_string()),
            &Some(vec!["title".to_string()]),
            false,
            false,
            false,
        ));

        assert_eq!(
            titles(&answer),
            vec!["born in memory", "kept on disk", "typed in the browser"]
        );
    }

    #[test]
    fn search_bullets_reads_the_overlay_over_the_disk() {
        let config = config();

        let in_notes = |text: &str| -> Vec<String> {
            search_bullets(&config, text, 50)
                .unwrap()
                .matches
                .into_iter()
                .filter(|found| found.file == "notes.md")
                .map(|found| found.address)
                .collect()
        };

        assert_eq!(in_notes("dropped"), Vec::<String>::new());
        assert_eq!(in_notes("typed"), vec!["notes.md:2"]);
    }

    #[test]
    fn a_bullet_reads_the_overlay_over_the_disk() {
        let bullet = bullet_by_uid(&config(), "p1").unwrap();

        assert_eq!(bullet.text, "a portal source, edited @id(p1)");
        assert_eq!(bullet.body, "- its child");
    }

    /// The scenario copied somewhere a broken `--no-write` could only hurt a
    /// copy, with its bytes kept to compare against.
    fn copy() -> (tempfile::TempDir, BTreeMap<String, String>) {
        let vault =
            crate::test_support::TempVault::from_scenario("overlay", &["notes.md", "README.md"]);
        let disk = ["notes.md", "README.md"]
            .iter()
            .map(|name| (name.to_string(), vault.read(name)))
            .collect();
        (vault.into_parts().0, disk)
    }

    fn run(dir: &tempfile::TempDir, args: &[&str]) -> serde_json::Value {
        let vault = dir.path().to_string_lossy().to_string();
        let mut argv = vec!["agenda-core", "--vault-dir", vault.as_str()];
        argv.extend_from_slice(args);
        match output_for(&Args::parse_from(argv)) {
            CliOutput::Json(answer) => answer,
            _ => panic!("expected a JSON answer"),
        }
    }

    fn on_disk(dir: &tempfile::TempDir) -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        for entry in walk(dir.path()) {
            let relative = entry.strip_prefix(dir.path()).unwrap();
            files.insert(
                relative.to_string_lossy().to_string(),
                std::fs::read_to_string(&entry).unwrap(),
            );
        }
        files
    }

    fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                found.extend(walk(&path));
            } else {
                found.push(path);
            }
        }
        found
    }

    fn overlay_json(files: &[(&str, &str)]) -> String {
        let map: BTreeMap<&str, &str> = files.iter().copied().collect();
        serde_json::to_string(&map).unwrap()
    }

    #[test]
    fn set_under_no_write_answers_the_file_and_leaves_the_disk() {
        let (dir, disk) = copy();

        let answer = run(
            &dir,
            &[
                "--overlay",
                "{}",
                "--no-write",
                "set",
                "--uid",
                "k1",
                "--state",
                "DONE",
            ],
        );

        assert_eq!(answer["code"], 200);
        assert_eq!(on_disk(&dir), disk);
        let notes = &answer["files"]["notes.md"];
        assert_eq!(notes["before"], disk["notes.md"].as_str());
        assert_eq!(notes["beforeSha256"], content_sha256(&disk["notes.md"]));
        let after = notes["after"].as_str().unwrap();
        assert!(
            after.starts_with("- DONE kept on disk @id(k1)\n"),
            "{}",
            after
        );
        assert_eq!(answer["files"].as_object().unwrap().len(), 1);
        assert_eq!(answer["task"]["state"], "DONE");
    }

    #[test]
    fn change_under_no_write_starts_from_the_overlay() {
        let (dir, disk) = copy();
        let overlay = overlay_json(&[("notes.md", NOTES)]);

        let answer = run(
            &dir,
            &[
                "--overlay",
                &overlay,
                "--no-write",
                "change",
                "--uid",
                "t1",
                "--state",
                "DONE",
            ],
        );

        assert_eq!(on_disk(&dir), disk);
        assert_eq!(answer["files"]["notes.md"]["before"], NOTES);
        assert_eq!(
            answer["files"]["notes.md"]["after"],
            NOTES.replace("TODO typed in the browser", "DONE typed in the browser")
        );
    }

    #[test]
    fn capture_under_no_write_into_a_missing_file_answers_no_before() {
        let (dir, disk) = copy();

        let answer = run(
            &dir,
            &[
                "--overlay",
                "{}",
                "--no-write",
                "capture",
                "--title",
                "new one",
                "--target",
                "inbox/new.md",
            ],
        );

        assert_eq!(on_disk(&dir), disk);
        let file = &answer["files"]["inbox/new.md"];
        assert_eq!(file["before"], serde_json::Value::Null);
        assert_eq!(file["beforeSha256"], serde_json::Value::Null);
        assert!(
            file["after"]
                .as_str()
                .unwrap()
                .starts_with("* TODO new one @id(")
        );
    }

    /// The sink feeds the source: the task the capture wrote into the overlay
    /// is read back in the same command.
    #[test]
    fn capture_under_no_write_answers_the_task_it_wrote() {
        let (dir, _disk) = copy();

        let answer = run(
            &dir,
            &[
                "--overlay",
                "{}",
                "--no-write",
                "capture",
                "--title",
                "new one",
                "--target",
                "notes.md",
            ],
        );

        assert_eq!(answer["taskId"], "notes.md:5");
        assert_eq!(answer["task"]["title"], "new one");
        assert_eq!(answer["task"]["id"], "notes.md:5");
        assert!(answer["task"]["uid"].is_string());
    }

    /// The overlay is what makes the second id fresh: the first one exists only
    /// in it.
    #[test]
    fn two_index_calls_hand_out_two_ids_when_the_first_is_overlaid() {
        let (dir, disk) = copy();

        let first = run(
            &dir,
            &[
                "--overlay",
                "{}",
                "--no-write",
                "index",
                "--task-id",
                "notes.md:4",
            ],
        );
        let after = first["files"]["notes.md"]["after"].as_str().unwrap();
        let overlay = overlay_json(&[("notes.md", after), ("fresh.md", "- plain\n")]);
        let second = run(
            &dir,
            &[
                "--overlay",
                &overlay,
                "--no-write",
                "index",
                "--task-id",
                "fresh.md:1",
            ],
        );

        assert_eq!(on_disk(&dir), disk);
        assert_eq!(first["written"], true);
        assert_eq!(second["written"], true);
        assert_ne!(first["uid"], second["uid"]);
    }

    #[test]
    fn bullet_set_under_no_write_answers_the_bullet_from_the_overlay() {
        let (dir, disk) = copy();

        let answer = run(
            &dir,
            &[
                "--overlay",
                "{}",
                "--no-write",
                "bullet-set",
                "--uid",
                "p1",
                "--text",
                "renamed",
            ],
        );

        assert_eq!(on_disk(&dir), disk);
        assert_eq!(answer["bullet"]["text"], "renamed @id(p1)");
        let after = answer["files"]["notes.md"]["after"].as_str().unwrap();
        assert!(
            after.contains("- renamed @id(p1)\n  - its child\n"),
            "{}",
            after
        );
    }

    #[test]
    fn capture_under_no_write_writes_the_default_file_into_the_overlay() {
        let (dir, disk) = copy();

        let answer = run(
            &dir,
            &[
                "--overlay",
                "{}",
                "--no-write",
                "capture",
                "--title",
                "added",
            ],
        );

        assert_eq!(on_disk(&dir), disk);
        let file = &answer["files"]["capture.md"];
        assert_eq!(file["before"], serde_json::Value::Null);
        assert!(file["after"].as_str().unwrap().starts_with("* TODO added"));
    }

    /// A write that did not go through has nothing to show.
    #[test]
    fn a_refused_write_answers_no_files() {
        let (dir, _disk) = copy();

        let answer = run(
            &dir,
            &[
                "--overlay",
                "{}",
                "--no-write",
                "set",
                "--uid",
                "nobody",
                "--state",
                "DONE",
            ],
        );

        assert_eq!(answer["code"], 404);
        assert!(answer.get("files").is_none());
    }

    #[test]
    fn moving_deleting_and_whole_file_writes_are_refused_under_no_write() {
        let (dir, disk) = copy();

        for args in [
            vec!["file-move", "--from", "notes.md", "--to", "moved.md"],
            vec!["file-set", "--path", "notes.md", "--content", "- gone"],
            vec!["file-delete", "--path", "notes.md"],
            vec!["file-ensure", "--path", "new.md"],
            vec!["dir-move", "--from", "a", "--to", "b"],
            vec!["index"],
        ] {
            let mut argv = vec!["--overlay", "{}", "--no-write"];
            argv.extend(args.iter().copied());
            let answer = run(&dir, &argv);
            assert_eq!(answer["code"], 400, "{:?}", args);
        }
        assert_eq!(on_disk(&dir), disk);
    }

    /// Writing to disk through an overlay would land content the client has
    /// not written yet, unchecked against what the disk holds now.
    #[test]
    fn a_write_given_an_overlay_needs_no_write() {
        let (dir, disk) = copy();
        let overlay = overlay_json(&[("notes.md", NOTES)]);

        let answer = run(
            &dir,
            &[
                "--overlay",
                &overlay,
                "set",
                "--uid",
                "k1",
                "--state",
                "DONE",
            ],
        );

        assert_eq!(answer["code"], 400);
        assert_eq!(on_disk(&dir), disk);
    }

    #[test]
    fn no_write_needs_an_overlay_and_an_overlay_excludes_input() {
        let (dir, disk) = copy();

        let alone = run(
            &dir,
            &["--no-write", "set", "--uid", "k1", "--state", "DONE"],
        );
        let both = match output_for(&Args::parse_from([
            "agenda-core",
            "--input",
            "{}",
            "--overlay",
            "{}",
            "get",
        ])) {
            CliOutput::Json(answer) => answer,
            _ => panic!("expected a JSON answer"),
        };

        assert_eq!(alone["code"], 400);
        assert_eq!(both["code"], 400);
        assert_eq!(on_disk(&dir), disk);
    }

    /// A read accepts `--no-write` and ignores it.
    #[test]
    fn a_read_ignores_no_write() {
        let (dir, _disk) = copy();

        let answer = run(
            &dir,
            &["--overlay", "{}", "--no-write", "task", "--uid", "k1"],
        );

        assert_eq!(answer["task"]["title"], "kept on disk");
        assert!(answer.get("files").is_none());
    }

    #[test]
    fn a_file_only_in_the_overlay_is_listed() {
        assert_eq!(
            files_list(&config()),
            vec!["README.md", "fresh.md", "notes.md"]
        );
    }
}

/// `change --add-tag` / `--remove-tag`: a menu act changes only the token it
/// names.
#[cfg(test)]
mod change_tags_scenario {
    use crate::cli::handle_change;
    use crate::config::AgendaConfig;
    use crate::task_edit::TagChange;

    fn copy() -> (tempfile::TempDir, AgendaConfig) {
        crate::test_support::TempVault::from_scenario("change-tags", &["tasks.md"]).into_parts()
    }

    fn change(
        config: &AgendaConfig,
        line: usize,
        add: &[&str],
        remove: &[&str],
    ) -> serde_json::Value {
        let add: Vec<String> = add.iter().map(|tag| tag.to_string()).collect();
        let remove: Vec<String> = remove.iter().map(|tag| tag.to_string()).collect();
        let address = format!("tasks.md:{}", line);
        crate::cli::answer(handle_change(
            config,
            Some(&address),
            None,
            None,
            None,
            &TagChange {
                add: &add,
                remove: &remove,
            },
        ))
    }

    fn line(dir: &tempfile::TempDir, number: usize) -> String {
        let content = std::fs::read_to_string(dir.path().join("tasks.md")).unwrap();
        content.lines().nth(number - 1).unwrap().to_string()
    }

    #[test]
    fn an_added_tag_goes_after_the_properties_which_stay() {
        let (dir, config) = copy();

        let answer = change(&config, 1, &["travel"], &[]);

        assert_eq!(answer["code"], 200);
        assert_eq!(
            line(&dir, 1),
            "- TODO Plan the trip @scheduled(2026-10-12) @priority(A) #travel"
        );
        assert_eq!(answer["task"]["tags"], serde_json::json!(["travel"]));
    }

    #[test]
    fn a_removed_tag_takes_the_space_before_it() {
        let (dir, config) = copy();

        change(&config, 2, &[], &["work"]);

        assert_eq!(line(&dir, 2), "- TODO Pack the bag #home @id(c2)");
    }

    #[test]
    fn a_tag_written_twice_is_removed_twice() {
        let (dir, config) = copy();

        change(&config, 3, &[], &["garden"]);

        assert_eq!(line(&dir, 3), "- TODO Water plants #daily");
    }

    #[test]
    fn a_tag_the_line_carries_is_not_added_again() {
        let (dir, config) = copy();
        let before = std::fs::read_to_string(dir.path().join("tasks.md")).unwrap();

        let answer = change(&config, 2, &["home"], &[]);

        assert_eq!(answer["code"], 200);
        assert_eq!(answer["task"]["uid"], "c2");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("tasks.md")).unwrap(),
            before
        );
    }

    #[test]
    fn a_tag_is_matched_whole_and_an_absent_one_is_a_no_op() {
        let (dir, config) = copy();

        change(&config, 4, &[], &["work", "absent"]);

        assert_eq!(line(&dir, 4), "- TODO Fix the #work-life balance");
    }

    #[test]
    fn a_state_a_bad_name_and_a_contradiction_are_refused() {
        let (dir, config) = copy();
        let before = std::fs::read_to_string(dir.path().join("tasks.md")).unwrap();

        let state = change(&config, 1, &["TODO"], &[]);
        let removed_state = change(&config, 1, &[], &["TODO"]);
        let bad_name = change(&config, 1, &["a b"], &[]);
        let hash = change(&config, 1, &["#travel"], &[]);
        let both = change(&config, 1, &["travel"], &["travel"]);

        for answer in [state, removed_state, bad_name, hash, both] {
            assert_eq!(answer["code"], 400, "{}", answer);
        }
        assert_eq!(
            std::fs::read_to_string(dir.path().join("tasks.md")).unwrap(),
            before
        );
    }
}

/// `change` and the tag reader over the tokens a line really carries: a
/// property value as given (R20), a `#tag` in inline code as text and a
/// removal that takes one space (R21).
#[cfg(test)]
mod change_tokens_scenario {
    use crate::cli::{Args, CliOutput, output_for};
    use clap::Parser;

    fn copy(scenario: &str) -> tempfile::TempDir {
        crate::test_support::TempVault::from_scenario(scenario, &["tasks.md"])
            .into_parts()
            .0
    }

    fn run(dir: &tempfile::TempDir, args: &[&str]) -> serde_json::Value {
        let vault = dir.path().to_string_lossy().to_string();
        let mut argv = vec!["agenda-core", "--vault-dir", vault.as_str()];
        argv.extend_from_slice(args);
        match output_for(&Args::parse_from(argv)) {
            CliOutput::Json(answer) => answer,
            _ => panic!("expected a JSON answer"),
        }
    }

    fn line(dir: &tempfile::TempDir, number: usize) -> String {
        let content = std::fs::read_to_string(dir.path().join("tasks.md")).unwrap();
        content.lines().nth(number - 1).unwrap().to_string()
    }

    #[test]
    fn a_property_value_is_written_as_given() {
        let dir = copy("change-property-literal");

        let answer = run(
            &dir,
            &[
                "change",
                "--task-id",
                "tasks.md:1",
                "--property",
                "cost",
                "$5 $0 $$ $name ${1}",
            ],
        );

        assert_eq!(answer["code"], 200, "{}", answer);
        assert_eq!(
            line(&dir, 1),
            "- TODO Pay the rent @cost($5 $0 $$ $name ${1})"
        );
    }

    #[test]
    fn a_tag_in_inline_code_is_text() {
        let dir = copy("code-span-tokens");

        let task = run(&dir, &["task", "--task-id", "tasks.md:1"]);
        let urgent = run(&dir, &["get", "--query", "tag:urgent"]);

        assert_eq!(task["task"]["tags"], serde_json::json!(["ops"]));
        assert_eq!(task["task"]["title"], "Run `grep #urgent` on the logs");
        assert_eq!(urgent, serde_json::json!([]));
    }

    #[test]
    fn removing_a_tag_leaves_the_one_in_code() {
        let dir = copy("code-span-tokens");
        let before = line(&dir, 1);

        run(
            &dir,
            &[
                "change",
                "--task-id",
                "tasks.md:1",
                "--remove-tag",
                "urgent",
            ],
        );

        assert_eq!(line(&dir, 1), before);
    }

    #[test]
    fn a_tag_only_in_code_is_added() {
        let dir = copy("code-span-tokens");

        run(
            &dir,
            &["change", "--task-id", "tasks.md:1", "--add-tag", "urgent"],
        );

        assert_eq!(
            line(&dir, 1),
            "- TODO Run `grep #urgent` on the logs #ops #urgent"
        );
    }

    #[test]
    fn a_removed_property_takes_one_space() {
        let dir = copy("code-span-tokens");

        run(
            &dir,
            &["change", "--task-id", "tasks.md:2", "--property", "due"],
        );

        assert_eq!(line(&dir, 2), "- TODO Call  Bob @who(me)");
    }

    #[test]
    fn a_state_in_code_is_not_the_state() {
        let dir = copy("code-span-tokens");

        let task = run(&dir, &["task", "--task-id", "tasks.md:3"]);
        run(
            &dir,
            &["change", "--task-id", "tasks.md:3", "--state", "TODO"],
        );

        assert_eq!(task["task"]["state"], "DONE");
        assert_eq!(line(&dir, 3), "- TODO Write the `#TODO` docs");
    }

    #[test]
    fn a_property_in_inline_code_is_text() {
        let dir = copy("code-span-tokens");

        let task = run(&dir, &["task", "--task-id", "tasks.md:4"]);

        assert_eq!(task["task"]["properties"], serde_json::json!({}));
        assert_eq!(task["task"]["uid"], serde_json::Value::Null);
        assert_eq!(task["task"]["title"], "Explain `@due(x)` and `@id(abc)`");
    }

    #[test]
    fn a_property_only_in_code_is_added() {
        let dir = copy("code-span-tokens");

        run(
            &dir,
            &[
                "change",
                "--task-id",
                "tasks.md:4",
                "--property",
                "due",
                "2026-10-21",
            ],
        );

        assert_eq!(
            line(&dir, 4),
            "- TODO Explain `@due(x)` and `@id(abc)` @due(2026-10-21)"
        );
    }

    #[test]
    fn removing_a_property_leaves_the_one_in_code() {
        let dir = copy("code-span-tokens");

        run(
            &dir,
            &["change", "--task-id", "tasks.md:5", "--property", "due"],
        );

        assert_eq!(line(&dir, 5), "- TODO Ship `@due(x)` notes");
    }

    #[test]
    fn a_tag_follows_whitespace() {
        let dir = copy("tag-boundaries");

        let tasks = run(&dir, &["get"]);
        let ids: Vec<&str> = tasks
            .as_array()
            .unwrap()
            .iter()
            .map(|task| task["id"].as_str().unwrap())
            .collect();
        let fragment = run(&dir, &["task", "--task-id", "tasks.md:2"]);
        let punctuated = run(&dir, &["task", "--task-id", "tasks.md:3"]);

        assert_eq!(
            ids,
            vec![
                "tasks.md:2",
                "tasks.md:3",
                "tasks.md:7",
                "tasks.md:8",
                "tasks.md:9"
            ]
        );
        assert_eq!(fragment["task"]["tags"], serde_json::json!([]));
        assert_eq!(punctuated["task"]["tags"], serde_json::json!(["urgent"]));
        assert_eq!(
            run(&dir, &["get", "--query", "tag:ops"]),
            serde_json::json!([])
        );
    }

    #[test]
    fn a_tag_inside_a_link_is_no_tag() {
        let dir = copy("tag-boundaries");

        let label = run(&dir, &["task", "--task-id", "tasks.md:7"]);
        let wikilink = run(&dir, &["task", "--task-id", "tasks.md:8"]);
        let after = run(&dir, &["task", "--task-id", "tasks.md:9"]);

        assert_eq!(label["task"]["tags"], serde_json::json!([]));
        assert_eq!(wikilink["task"]["tags"], serde_json::json!([]));
        assert_eq!(after["task"]["tags"], serde_json::json!(["after"]));
        for query in ["tag:inlabel", "tag:inwiki"] {
            assert_eq!(run(&dir, &["get", "--query", query]), serde_json::json!([]));
        }
    }
}

/// A task indented with a tab is still the child it was written as: `set`,
/// `change` and `add` measure and keep the whitespace they find.
#[cfg(test)]
mod tab_indent_scenario {
    use crate::cli::{Args, CliOutput, output_for};
    use clap::Parser;

    fn copy() -> tempfile::TempDir {
        crate::test_support::TempVault::from_scenario("tab-indent", &["tasks.md"])
            .into_parts()
            .0
    }

    fn run(dir: &tempfile::TempDir, args: &[&str]) -> serde_json::Value {
        let vault = dir.path().to_string_lossy().to_string();
        let mut argv = vec!["agenda-core", "--vault-dir", vault.as_str()];
        argv.extend_from_slice(args);
        match output_for(&Args::parse_from(argv)) {
            CliOutput::Json(answer) => answer,
            _ => panic!("expected a JSON answer"),
        }
    }

    fn line(dir: &tempfile::TempDir, number: usize) -> String {
        let content = std::fs::read_to_string(dir.path().join("tasks.md")).unwrap();
        content.lines().nth(number - 1).unwrap().to_string()
    }

    #[test]
    fn set_keeps_a_tab_indent_and_the_parent() {
        let dir = copy();

        let answer = run(&dir, &["set", "--id", "tasks.md:2", "--title", "renamed"]);

        assert_eq!(answer["code"], 200, "{}", answer);
        assert_eq!(line(&dir, 2), "\t- TODO renamed");
        let task = run(&dir, &["task", "--task-id", "tasks.md:2"]);
        assert_eq!(task["task"]["parent"], "tasks.md:1");
    }

    #[test]
    fn change_property_keeps_a_tab_indent() {
        let dir = copy();

        let answer = run(
            &dir,
            &["change", "--task-id", "tasks.md:2", "--property", "k", "v"],
        );

        assert_eq!(answer["code"], 200, "{}", answer);
        assert_eq!(line(&dir, 2), "\t- TODO child one @k(v)");
    }

    #[test]
    fn change_property_splits_a_multibyte_indent_at_a_character() {
        let dir = copy();

        let answer = run(
            &dir,
            &["change", "--task-id", "tasks.md:5", "--property", "k", "v"],
        );

        assert_eq!(answer["code"], 200, "{}", answer);
        assert_eq!(line(&dir, 5), "\u{a0}- TODO no-break indent @k(v)");
    }

    #[test]
    fn capture_inserts_after_the_last_tab_indented_child() {
        let dir = copy();

        let answer = run(
            &dir,
            &["capture", "--title", "new one", "--target", "tasks.md:1"],
        );

        assert_eq!(answer["code"], 200, "{}", answer);
        assert_eq!(line(&dir, 3).trim(), "- TODO child two");
        assert!(line(&dir, 4).contains("new one"), "{}", line(&dir, 4));
        assert_eq!(line(&dir, 5), "- TODO Sibling");
    }
}

#[cfg(test)]
mod one_outline_rule {
    use super::scenarios::*;
    use crate::bullet::bullet_by_address;
    use crate::bullet_search::search_bullets;
    use crate::config::AgendaConfig;
    use crate::repository::MarkdownTaskRepository;
    use crate::task_edit::{TaskFields, task_capture, task_set_fields};
    use std::collections::HashMap;

    const SCENARIO: &str = "one-outline-rule";

    fn config() -> AgendaConfig {
        AgendaConfig::new(vault_path(SCENARIO))
    }

    fn listed_parent(address: &str) -> Option<String> {
        MarkdownTaskRepository::new(&config())
            .load_all_tasks(false)
            .unwrap()
            .into_iter()
            .find(|task| task.id == address)
            .unwrap_or_else(|| panic!("no task at {}", address))
            .parent
    }

    fn child_ids(address: &str) -> Vec<String> {
        crate::repository::MarkdownTaskRepository::new(&config())
            .tree(&crate::test_support::at(address))
            .children
            .into_iter()
            .map(|child| child.id)
            .collect()
    }

    fn copy_of(file: &str) -> (tempfile::TempDir, AgendaConfig) {
        crate::test_support::TempVault::from_scenario(SCENARIO, &[file]).into_parts()
    }

    fn captured_under(file: &str, line: usize) -> String {
        let (_dir, config) = copy_of(file);
        task_capture(
            &config,
            "new",
            &format!("{}:{}", file, line),
            Some("TODO"),
            &HashMap::new(),
            &[],
        )
        .unwrap()
        .to_string()
    }

    fn set_body(file: &str, line: usize, body: &str) -> String {
        let (dir, config) = copy_of(file);
        let fields = TaskFields {
            body: Some(body),
            ..TaskFields::default()
        };
        task_set_fields(
            &config,
            &crate::test_support::at(format!("{}:{}", file, line)),
            &fields,
        )
        .unwrap();
        std::fs::read_to_string(dir.path().join(file)).unwrap()
    }

    #[test]
    fn a_flush_heading_under_a_bullet_is_its_text() {
        let file = "flush-heading.md";
        let a = format!("{}:6", file);
        let b = format!("{}:8", file);

        assert_eq!(child_ids(&a), vec![b.clone()]);
        assert_eq!(
            crate::repository::MarkdownTaskRepository::new(&config())
                .tree(&crate::test_support::at(&a))
                .body,
            "## B\n  - TODO B"
        );
        assert_eq!(listed_parent(&b), Some(a));
        assert_eq!(bullet_by_address(&config(), &b).unwrap().path, "0.0");
        assert_eq!(captured_under(file, 6), format!("{}:9", file));
    }

    #[test]
    fn a_heading_indented_under_a_bullet_is_its_text() {
        let file = "heading-under-bullet.md";
        let a = format!("{}:6", file);
        let step = format!("{}:8", file);

        assert_eq!(child_ids(&a), vec![step.clone()]);
        assert_eq!(
            crate::repository::MarkdownTaskRepository::new(&config())
                .tree(&crate::test_support::at(&a))
                .body,
            "## Plan\n- TODO step"
        );
        assert_eq!(bullet_by_address(&config(), &step).unwrap().path, "0.0");
        assert_eq!(
            bullet_by_address(&config(), &a).unwrap().text,
            "TODO A\n## Plan"
        );
    }

    #[test]
    fn a_flush_fence_under_a_bullet_is_its_text() {
        let file = "flush-fence.md";
        let a = format!("{}:6", file);
        let b = format!("{}:10", file);

        assert_eq!(child_ids(&a), vec![b.clone()]);
        assert_eq!(bullet_by_address(&config(), &b).unwrap().path, "0.0");
        assert_eq!(
            crate::repository::MarkdownTaskRepository::new(&config())
                .tree(&crate::test_support::at(&a))
                .body,
            "```\n- TODO not a task\n```\n  - TODO B"
        );
        let addresses: Vec<String> = MarkdownTaskRepository::new(&config())
            .load_all_tasks(false)
            .unwrap()
            .into_iter()
            .map(|task| task.id)
            .filter(|id| id.starts_with(file))
            .collect();
        assert_eq!(addresses, vec![a, b]);
    }

    #[test]
    fn a_line_opening_with_a_tag_is_no_heading() {
        let file = "tag-line-in-body.md";
        let a = format!("{}:6", file);

        assert_eq!(
            crate::repository::MarkdownTaskRepository::new(&config())
                .tree(&crate::test_support::at(&a))
                .body,
            "#later follow up\n- TODO A1"
        );
        assert_eq!(child_ids(&a), vec![format!("{}:8", file)]);
        assert_eq!(captured_under(file, 6), format!("{}:9", file));
    }

    #[test]
    fn prose_after_a_blank_line_is_the_bullets_text() {
        let file = "prose-after-blank.md";
        let note = bullet_by_address(&config(), &format!("{}:7", file)).unwrap();

        assert_eq!(note.text, "note\nfirst line\n\nlater prose");
        assert_eq!(note.body, "- child");

        let found: Vec<String> = search_bullets(&config(), "later prose", 50)
            .unwrap()
            .matches
            .into_iter()
            .map(|found| found.address)
            .collect();
        assert!(found.contains(&format!("{}:7", file)), "{:?}", found);
        assert!(!found.contains(&format!("{}:10", file)), "{:?}", found);
    }

    #[test]
    fn a_blank_line_inside_a_bullets_text_is_kept_and_written_back() {
        let file = "blank-line-kept.md";

        assert_eq!(
            crate::repository::MarkdownTaskRepository::new(&config())
                .tree(&crate::test_support::at(format!("{}:6", file)))
                .body,
            "first line\n\nlater prose"
        );
        let written = set_body(file, 6, "one\n\ntwo");
        assert!(written.contains("\n\n"), "{}", written);
        assert!(
            written.ends_with("one\n\n    two\n- TODO next\n"),
            "{}",
            written
        );
    }

    #[test]
    fn a_non_bullet_line_closes_nothing_whatever_its_indent() {
        let file = "prose-closes-nothing.md";
        let at = |line: usize| format!("{}:{}", file, line);

        assert_eq!(listed_parent(&at(8)), Some(at(6)));
        assert_eq!(child_ids(&at(6)), vec![at(8)]);
        assert_eq!(listed_parent(&at(12)), Some(at(10)));
        assert_eq!(child_ids(&at(9)), vec![at(10)]);
        assert_eq!(bullet_by_address(&config(), &at(12)).unwrap().path, "1.0.0");
        assert_eq!(
            crate::repository::MarkdownTaskRepository::new(&config())
                .tree(&crate::test_support::at(at(10)))
                .body,
            "between the children\n  - TODO C2"
        );
    }

    #[test]
    fn an_indented_heading_is_in_the_body() {
        let file = "indented-heading-in-body.md";

        assert_eq!(
            crate::repository::MarkdownTaskRepository::new(&config())
                .tree(&crate::test_support::at(format!("{}:6", file)))
                .body,
            "body\n## sub\nmore"
        );
        let written = set_body(file, 6, "new");
        assert!(written.ends_with("- TODO A\n    new\n"), "{}", written);
    }
}

#[cfg(test)]
mod uid_lookup {
    use super::scenarios::*;
    use crate::config::AgendaConfig;
    use crate::index::{bullet_wearing, task_wearing};

    #[test]
    fn one_way_in_answers_where_an_id_is_now() {
        let config = AgendaConfig::new(vault_path("uid-lookup"));

        assert_eq!(bullet_wearing(&config, "5"), Some(("a.md".to_string(), 6)));
        assert_eq!(
            task_wearing(&config, "5")
                .map(|address| address.to_string())
                .as_deref(),
            Some("b.md:1")
        );
        assert_eq!(
            task_wearing(&config, "6")
                .map(|address| address.to_string())
                .as_deref(),
            Some("b.md:2")
        );
        assert_eq!(bullet_wearing(&config, "6"), Some(("b.md".to_string(), 1)));
        assert_eq!(
            task_wearing(&config, "7")
                .map(|address| address.to_string())
                .as_deref(),
            Some("b.md:3")
        );
        assert_eq!(bullet_wearing(&config, "9"), None);
        assert_eq!(task_wearing(&config, "9"), None);
    }
}

/// A bare marker is an empty bullet (OE-FMT-4), and a bullet whose own line opens a
/// code fence hands its text back dedented, so a client writing it back adds the
/// indent once.
#[cfg(test)]
mod bullet_lines {
    use crate::bullet::bullet_by_address;
    use crate::config::AgendaConfig;
    use tempfile::TempDir;

    fn config(content: &str) -> (TempDir, AgendaConfig) {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("a.md"), content).unwrap();
        let config = AgendaConfig::new(dir.path().to_path_buf());
        (dir, config)
    }

    #[test]
    fn a_lone_marker_is_an_empty_bullet() {
        let (_dir, config) = config("- a\n-\n- b\n");
        let empty = bullet_by_address(&config, "a.md:2").unwrap();
        assert_eq!((empty.text.as_str(), empty.path.as_str()), ("", "1"));
        assert_eq!(bullet_by_address(&config, "a.md:3").unwrap().path, "2");
    }

    #[test]
    fn each_marker_kind_alone_or_with_trailing_space_is_empty() {
        let (_dir, config) = config("* \n+\n  -\n");
        for (address, path) in [("a.md:1", "0"), ("a.md:2", "1"), ("a.md:3", "1.0")] {
            let bullet = bullet_by_address(&config, address).unwrap();
            assert_eq!((bullet.text.as_str(), bullet.path.as_str()), ("", path));
        }
    }

    #[test]
    fn a_marker_glued_to_text_or_a_rule_is_not_a_bullet() {
        let (_dir, config) = config("- a\n-x\n--\n***\n---\n- b\n");
        for address in ["a.md:2", "a.md:3", "a.md:4", "a.md:5"] {
            assert!(bullet_by_address(&config, address).is_err(), "{address}");
        }
        assert_eq!(bullet_by_address(&config, "a.md:6").unwrap().path, "1");
    }

    #[test]
    fn a_bullet_opening_a_fence_dedents_its_code() {
        let (_dir, config) = config("- top\n  - ```js\n    let x = 1;\n    ```\n");
        let bullet = bullet_by_address(&config, "a.md:2").unwrap();
        assert_eq!(bullet.text, "```js\nlet x = 1;\n```");
        assert_eq!(bullet.body, "");
    }
}

/// Every file effect, pinned through the CLI before the effects move behind
/// `VaultSource`: what each source refuses, answers and leaves on disk.
#[cfg(test)]
mod file_effects_scenario {
    use super::scenarios::*;
    use crate::cli::{Args, CliOutput, output_for};
    use crate::config::AgendaConfig;
    use crate::files::file_content_put_bytes;
    use clap::Parser;
    use std::collections::BTreeMap;
    use tempfile::TempDir;

    const NOTES: &str = "- TODO a task @id(n1)\n- TODO another\n";

    fn copy() -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        copy_into(&vault_path("file-effects"), dir.path());
        dir
    }

    fn copy_into(from: &std::path::Path, to: &std::path::Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap().flatten() {
            let target = to.join(entry.file_name());
            match entry.path().is_dir() {
                true => copy_into(&entry.path(), &target),
                false => {
                    std::fs::copy(entry.path(), target).unwrap();
                }
            }
        }
    }

    fn bytes_on_disk(dir: &TempDir) -> BTreeMap<String, Vec<u8>> {
        fn walk(root: &std::path::Path, at: &std::path::Path, out: &mut BTreeMap<String, Vec<u8>>) {
            for entry in std::fs::read_dir(at).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(root, &path, out);
                } else {
                    let name = path
                        .strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .to_string();
                    out.insert(name, std::fs::read(&path).unwrap());
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(dir.path(), dir.path(), &mut out);
        out
    }

    fn output(dir: &TempDir, flags: &[&str], args: &[&str]) -> CliOutput {
        let vault = dir.path().to_string_lossy().to_string();
        let mut argv = vec!["agenda-core"];
        if !flags.contains(&"--input") {
            argv.extend(["--vault-dir", vault.as_str()]);
        }
        argv.extend_from_slice(flags);
        argv.extend_from_slice(args);
        output_for(&Args::parse_from(argv))
    }

    fn run(dir: &TempDir, flags: &[&str], args: &[&str]) -> serde_json::Value {
        match output(dir, flags, args) {
            CliOutput::Json(answer) => answer,
            _ => panic!("expected a JSON answer"),
        }
    }

    const WRITERS: &[&[&str]] = &[
        &["set", "--id", "notes.md:1", "--state", "DONE"],
        &["change", "--task-id", "notes.md:1", "--property", "k", "v"],
        &["capture", "--title", "new", "--target", "notes.md:1"],
        &["file-ensure", "--path", "new.md"],
        &["file-put", "--path", "new.md"],
        &["file-set", "--path", "new.md", "--content", "- x"],
        &["file-delete", "--path", "notes.md"],
        &["file-move", "--from", "notes.md", "--to", "moved.md"],
        &["dir-move", "--from", "sub", "--to", "moved"],
        &["index"],
        &["index", "--task-id", "notes.md:2"],
        &["bullet-set", "--uid", "n1", "--text", "- changed"],
        &["bullet-add", "--uid", "n1", "--text", "- child"],
    ];

    #[test]
    fn input_refuses_every_writing_command_and_writes_nothing() {
        let dir = copy();
        let before = bytes_on_disk(&dir);
        let input = r#"{"notes.md":"- TODO a task @id(n1)\n- TODO another\n"}"#;

        for args in WRITERS {
            let answer = run(&dir, &["--input", input], args);
            assert_eq!(answer["code"], 400, "{:?}: {}", args, answer);
        }
        assert_eq!(bytes_on_disk(&dir), before);
    }

    #[test]
    fn overlay_without_no_write_refuses_every_writing_command_and_writes_nothing() {
        let dir = copy();
        let before = bytes_on_disk(&dir);

        for args in WRITERS {
            let answer = run(&dir, &["--overlay", "{}"], args);
            assert_eq!(answer["code"], 400, "{:?}: {}", args, answer);
        }
        assert_eq!(bytes_on_disk(&dir), before);
    }

    #[test]
    fn under_no_write_moves_deletes_whole_file_writes_and_a_full_index_refuse() {
        let dir = copy();
        let before = bytes_on_disk(&dir);
        let refused: Vec<&[&str]> = WRITERS
            .iter()
            .copied()
            .filter(|args| {
                matches!(
                    args[0],
                    "file-ensure"
                        | "file-put"
                        | "file-set"
                        | "file-delete"
                        | "file-move"
                        | "dir-move"
                ) || args == &["index"]
            })
            .collect();
        assert_eq!(refused.len(), 7);

        for args in refused {
            let answer = run(&dir, &["--overlay", "{}", "--no-write"], args);
            assert_eq!(answer["code"], 400, "{:?}: {}", args, answer);
            assert!(answer.get("files").is_none(), "{:?}", args);
        }
        assert_eq!(bytes_on_disk(&dir), before);
    }

    #[test]
    fn under_no_write_every_line_edit_answers_its_file_before_and_after() {
        let dir = copy();
        let before = bytes_on_disk(&dir);
        let cases: &[(&[&str], &str)] = &[
            (
                &["set", "--id", "notes.md:1", "--state", "DONE"],
                "notes.md",
            ),
            (
                &["change", "--task-id", "notes.md:1", "--property", "k", "v"],
                "notes.md",
            ),
            (
                &["capture", "--title", "new", "--target", "notes.md:1"],
                "notes.md",
            ),
            (
                &["bullet-set", "--uid", "n1", "--text", "- changed @id(n1)"],
                "notes.md",
            ),
            (
                &["bullet-add", "--uid", "n1", "--text", "- child"],
                "notes.md",
            ),
            (
                &["bullet-add", "--file", "notes.md", "--text", "- last"],
                "notes.md",
            ),
            (&["index", "--task-id", "notes.md:2"], "notes.md"),
            (&["index", "--file", "notes.md", "--path", "1"], "notes.md"),
        ];

        for (args, file) in cases {
            let answer = run(&dir, &["--overlay", "{}", "--no-write"], args);
            assert_eq!(answer["code"], 200, "{:?}: {}", args, answer);
            let changed = &answer["files"][file];
            assert_eq!(changed["before"], NOTES, "{:?}: {}", args, answer);
            assert_ne!(changed["after"], NOTES, "{:?}: {}", args, answer);
        }
        assert_eq!(bytes_on_disk(&dir), before);
    }

    #[test]
    fn file_ensure_on_an_existing_file_leaves_its_bytes_alone() {
        let dir = copy();
        let before = bytes_on_disk(&dir);

        let answer = run(&dir, &[], &["file-ensure", "--path", "bare.md"]);

        assert_eq!(answer["code"], 200, "{}", answer);
        assert_eq!(bytes_on_disk(&dir), before);
        assert!(!before["bare.md"].ends_with(b"\n"));
    }

    #[test]
    fn file_ensure_on_an_existing_file_is_refused_under_input_and_overlay() {
        let dir = copy();
        let args = ["file-ensure", "--path", "notes.md"];
        let input = r#"{"notes.md":"- TODO a task\n"}"#;

        let handed = run(&dir, &["--input", input], &args);
        let overlaid = run(&dir, &["--overlay", "{}", "--no-write"], &args);

        for answer in [handed, overlaid] {
            assert_eq!(answer["code"], 400, "{}", answer);
            assert!(answer.get("content").is_none(), "{}", answer);
        }
    }

    #[test]
    fn file_ensure_creates_a_missing_file_empty() {
        let dir = copy();

        let answer = run(&dir, &[], &["file-ensure", "--path", "made/new.md"]);

        assert_eq!(answer["code"], 200, "{}", answer);
        assert_eq!(std::fs::read(dir.path().join("made/new.md")).unwrap(), b"");
    }

    #[test]
    fn file_put_writes_the_bytes_it_is_given() {
        let dir = copy();
        let config = AgendaConfig::new(dir.path().to_path_buf());
        let binary: &[u8] = &[0x89, b'P', b'N', b'G', 0, 0xff, 0xfe, b'\r', b'\n'];

        file_content_put_bytes(&config, "img/a.bin", binary).unwrap();
        file_content_put_bytes(&config, "no-newline.md", b"- TODO x").unwrap();

        assert_eq!(std::fs::read(dir.path().join("img/a.bin")).unwrap(), binary);
        assert_eq!(
            std::fs::read(dir.path().join("no-newline.md")).unwrap(),
            b"- TODO x"
        );
        assert!(file_content_put_bytes(&config, "../out.md", b"x").is_err());
    }

    #[test]
    fn file_bytes_answers_the_file_on_disk() {
        let dir = copy();

        match output(&dir, &[], &["file-bytes", "--path", "bare.md"]) {
            CliOutput::Bytes(bytes) => assert_eq!(bytes, b"- TODO bare, no newline at the end"),
            _ => panic!("expected bytes"),
        }
        assert!(matches!(
            output(&dir, &[], &["file-bytes", "--path", "missing.md"]),
            CliOutput::Error(_)
        ));
    }

    #[test]
    fn file_delete_refuses_a_folder_and_a_missing_file_and_removes_a_file() {
        let dir = copy();

        assert_eq!(
            run(&dir, &[], &["file-delete", "--path", "sub"])["code"],
            400
        );
        assert_eq!(
            run(&dir, &[], &["file-delete", "--path", "gone.md"])["code"],
            400
        );
        assert!(dir.path().join("sub/inner.md").exists());

        let answer = run(&dir, &[], &["file-delete", "--path", "bare.md"]);

        assert_eq!(answer["code"], 200, "{}", answer);
        assert!(!dir.path().join("bare.md").exists());
    }

    #[test]
    fn file_move_rewrites_only_the_link_bytes_and_keeps_the_rest() {
        let dir = copy();

        let answer = run(
            &dir,
            &[],
            &["file-move", "--from", "notes.md", "--to", "renamed.md"],
        );

        assert_eq!(answer["code"], 200, "{}", answer);
        assert_eq!(
            std::fs::read(dir.path().join("renamed.md")).unwrap(),
            NOTES.as_bytes()
        );
        assert!(!dir.path().join("notes.md").exists());
        assert_eq!(
            std::fs::read(dir.path().join("sub/inner.md")).unwrap(),
            b"- TODO inner\n- see [[renamed]]\n"
        );
        assert_eq!(
            std::fs::read(dir.path().join("bare.md")).unwrap(),
            b"- TODO bare, no newline at the end"
        );
    }

    #[test]
    fn dir_move_moves_the_folder_and_rewrites_links_into_it() {
        let dir = copy();
        std::fs::write(dir.path().join("linker.md"), "- see [[sub/inner]]\n").unwrap();

        let answer = run(
            &dir,
            &[],
            &["dir-move", "--from", "sub", "--to", "deep/other"],
        );

        assert_eq!(answer["code"], 200, "{}", answer);
        assert!(!dir.path().join("sub").exists());
        assert!(dir.path().join("deep/other/inner.md").exists());
        assert_eq!(
            std::fs::read(dir.path().join("linker.md")).unwrap(),
            b"- see [[inner]]\n"
        );
    }

    #[test]
    fn file_bytes_under_input_answers_the_handed_in_content() {
        let dir = copy();

        match output(
            &dir,
            &["--input", r#"{"a.md":"- handed in\n"}"#],
            &["file-bytes", "--path", "a.md"],
        ) {
            CliOutput::Bytes(bytes) => assert_eq!(bytes, b"- handed in\n"),
            _ => panic!("expected bytes"),
        }
    }

    #[test]
    fn capture_into_an_overlay_leaves_the_id_hint_untouched() {
        let dir = copy();
        let hint = crate::index::sequence_cache_path(dir.path());
        let _ = std::fs::remove_file(&hint);

        let answer = run(
            &dir,
            &["--overlay", "{}", "--no-write"],
            &["capture", "--title", "new", "--target", "notes.md:1"],
        );

        assert_eq!(answer["code"], 200, "{}", answer);
        let touched = hint.exists();
        let _ = std::fs::remove_file(&hint);
        assert!(!touched, "the hint file was written");
    }
}

/// Every writer's exact bytes, whole file in and whole file out, so the move onto
/// one outlined-file edit cannot change a character of what is written.
#[cfg(test)]
mod writers_contract {
    use crate::bullet::{ChildPosition, bullet_add, bullet_append_to_file, bullet_set};
    use crate::index::{IndexRoot, IndexTarget, index_task};
    use crate::task_edit::{
        LineChange, TagChange, TaskFields, task_capture, task_change, task_line_set,
        task_set_fields,
    };
    use crate::test_support::TempVault;
    use std::collections::HashMap;

    fn set(vault: &TempVault, id: &str, fields: &TaskFields) {
        task_set_fields(&vault.config, &crate::test_support::at(id), fields).unwrap();
    }

    fn capture(vault: &TempVault, title: &str, target: &str) -> String {
        task_capture(&vault.config, title, target, None, &HashMap::new(), &[])
            .unwrap()
            .to_string()
    }

    #[test]
    fn set_title_keeps_indent_marker_and_everything_below() {
        let v = TempVault::with_file(
            "a.md",
            "- top\n  - TODO old @priority(1) #t\n    note\n- next\n",
        );
        set(
            &v,
            "a.md:2",
            &TaskFields {
                title: Some("new"),
                ..Default::default()
            },
        );
        assert_eq!(
            v.read("a.md"),
            "- top\n  - TODO new @priority(1) #t\n    note\n- next\n"
        );
    }

    #[test]
    fn set_state_rerenders_the_line() {
        let v = TempVault::with_file("a.md", "+ TODO old @b(2) @a(1) #t\n");
        set(
            &v,
            "a.md:1",
            &TaskFields {
                state: Some("DONE"),
                ..Default::default()
            },
        );
        assert_eq!(v.read("a.md"), "+ DONE old @a(1) @b(2) #t\n");
    }

    #[test]
    fn set_properties_merge_and_sort_and_clear_empties() {
        let v = TempVault::with_file("a.md", "* TODO t @b(2) @a(1)\n");
        let props = HashMap::from([
            ("a".to_string(), "9".to_string()),
            ("c".to_string(), "3".to_string()),
        ]);
        set(
            &v,
            "a.md:1",
            &TaskFields {
                properties: Some(&props),
                ..Default::default()
            },
        );
        assert_eq!(v.read("a.md"), "* TODO t @a(9) @b(2) @c(3)\n");
        set(
            &v,
            "a.md:1",
            &TaskFields {
                clear_properties: true,
                ..Default::default()
            },
        );
        assert_eq!(v.read("a.md"), "* TODO t\n");
    }

    #[test]
    fn set_tags_replace_and_clear_empties() {
        let v = TempVault::with_file("a.md", "* TODO t @p(1) #x #y\n");
        let tags = vec!["z".to_string()];
        set(
            &v,
            "a.md:1",
            &TaskFields {
                tags: Some(&tags),
                ..Default::default()
            },
        );
        assert_eq!(v.read("a.md"), "* TODO t @p(1) #z\n");
        set(
            &v,
            "a.md:1",
            &TaskFields {
                clear_tags: true,
                ..Default::default()
            },
        );
        assert_eq!(v.read("a.md"), "* TODO t @p(1)\n");
    }

    #[test]
    fn set_keeps_the_uid() {
        let v = TempVault::with_file("a.md", "* TODO t @id(7) @p(1)\n");
        set(
            &v,
            "a.md:1",
            &TaskFields {
                title: Some("u"),
                ..Default::default()
            },
        );
        assert_eq!(v.read("a.md"), "* TODO u @id(7) @p(1)\n");
    }

    #[test]
    fn set_body_on_a_task_without_children_writes_at_tab_width() {
        let v = TempVault::with_file("a.md", "- TODO a\n- TODO b\n");
        set(
            &v,
            "a.md:1",
            &TaskFields {
                body: Some("one\n\ntwo"),
                ..Default::default()
            },
        );
        assert_eq!(v.read("a.md"), "- TODO a\n    one\n\n    two\n- TODO b\n");
    }

    #[test]
    fn set_body_replaces_the_children_with_it() {
        let v = TempVault::with_file(
            "a.md",
            "- TODO a\n  note\n  - TODO child\n    - grand\n- TODO b\n",
        );
        set(
            &v,
            "a.md:1",
            &TaskFields {
                body: Some("fresh"),
                ..Default::default()
            },
        );
        assert_eq!(v.read("a.md"), "- TODO a\n    fresh\n- TODO b\n");
    }

    #[test]
    fn set_an_empty_body_removes_the_subtree() {
        let v = TempVault::with_file("a.md", "- TODO a\n  note\n  - TODO child\n- TODO b\n");
        set(
            &v,
            "a.md:1",
            &TaskFields {
                body: Some(""),
                ..Default::default()
            },
        );
        assert_eq!(v.read("a.md"), "- TODO a\n- TODO b\n");
    }

    #[test]
    fn set_body_on_a_nested_task_indents_from_the_task() {
        let v = TempVault::with_file("a.md", "- top\n  - TODO a\n    old\n  - TODO b\n");
        set(
            &v,
            "a.md:2",
            &TaskFields {
                body: Some("x\ny"),
                ..Default::default()
            },
        );
        assert_eq!(
            v.read("a.md"),
            "- top\n  - TODO a\n      x\n      y\n  - TODO b\n"
        );
    }

    #[test]
    fn set_body_in_a_tab_indented_file_counts_a_tab_as_two_columns() {
        let v = TempVault::with_file("a.md", "- top\n\t- TODO a\n\t\told\n\t- TODO b\n");
        set(
            &v,
            "a.md:2",
            &TaskFields {
                body: Some("x"),
                ..Default::default()
            },
        );
        assert_eq!(v.read("a.md"), "- top\n\t- TODO a\n      x\n\t- TODO b\n");
    }

    #[test]
    fn set_body_on_a_task_opening_a_code_fence_replaces_the_fence_too() {
        let v = TempVault::with_file(
            "a.md",
            "- TODO ```js\n    let x = 1;\n    ```\n- TODO next\n",
        );
        set(
            &v,
            "a.md:1",
            &TaskFields {
                body: Some("plain"),
                ..Default::default()
            },
        );
        assert_eq!(v.read("a.md"), "- TODO ```js\n    plain\n- TODO next\n");
    }

    #[test]
    fn set_title_on_a_task_whose_children_hold_a_code_fence_leaves_them() {
        let v = TempVault::with_file("a.md", "- TODO a\n  ```\n  - TODO fake\n  ```\n- TODO b\n");
        set(
            &v,
            "a.md:1",
            &TaskFields {
                title: Some("c"),
                ..Default::default()
            },
        );
        assert_eq!(
            v.read("a.md"),
            "- TODO c\n  ```\n  - TODO fake\n  ```\n- TODO b\n"
        );
    }

    #[test]
    fn a_raw_line_write_replaces_exactly_that_line() {
        let v = TempVault::with_file("a.md", "- TODO a\n  - TODO b\n- TODO c");
        task_line_set(
            &v.config,
            &crate::test_support::at("a.md:2"),
            "  - DONE   odd   spacing",
        )
        .unwrap();
        assert_eq!(
            v.read("a.md"),
            "- TODO a\n  - DONE   odd   spacing\n- TODO c\n"
        );
    }

    #[test]
    fn change_state_property_and_tags_are_token_edits_in_one_write() {
        let v = TempVault::with_file("a.md", "  - TODO  keep   spacing @p(1) #x #y\n  note\n");
        task_change(
            &v.config,
            &crate::test_support::at("a.md:1"),
            &LineChange {
                state: Some("DONE"),
                property: Some(("p", Some("2"))),
                tags: TagChange {
                    add: &["z".to_string()],
                    remove: &["x".to_string()],
                },
            },
        )
        .unwrap();
        assert_eq!(
            v.read("a.md"),
            "  - DONE  keep   spacing @p(2) #y #z\n  note\n"
        );
    }

    #[test]
    fn change_removes_a_property_and_adds_one() {
        let v = TempVault::with_file("a.md", "- TODO a @p(1)\n");
        task_change(
            &v.config,
            &crate::test_support::at("a.md:1"),
            &LineChange {
                property: Some(("p", None)),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(v.read("a.md"), "- TODO a\n");
        task_change(
            &v.config,
            &crate::test_support::at("a.md:1"),
            &LineChange {
                property: Some(("q", Some("5"))),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(v.read("a.md"), "- TODO a @q(5)\n");
    }

    #[test]
    fn change_on_a_task_opening_a_fence_edits_only_its_line() {
        let v = TempVault::with_file("a.md", "- TODO ```js\n  let x;\n  ```\n");
        task_change(
            &v.config,
            &crate::test_support::at("a.md:1"),
            &LineChange {
                state: Some("DONE"),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(v.read("a.md"), "- DONE ```js\n  let x;\n  ```\n");
    }

    #[test]
    fn a_refused_change_leaves_the_file_as_it_was() {
        let v = TempVault::with_file("a.md", "- TODO a\n");
        let both = vec!["t".to_string()];
        let change = LineChange {
            state: Some("DONE"),
            tags: TagChange {
                add: &both,
                remove: &both,
            },
            ..Default::default()
        };
        assert!(task_change(&v.config, &crate::test_support::at("a.md:1"), &change).is_err());
        assert_eq!(v.read("a.md"), "- TODO a\n");
    }

    #[test]
    fn capture_into_a_file_appends_a_top_level_line() {
        let v = TempVault::with_file("a.md", "- TODO a\n");
        assert_eq!(capture(&v, "new", "a.md"), "a.md:2");
        assert_eq!(v.read("a.md"), "- TODO a\n* TODO new\n");
    }

    #[test]
    fn capture_into_a_file_without_a_final_newline_gains_one() {
        let v = TempVault::with_file("a.md", "- TODO a");
        capture(&v, "new", "a.md");
        assert_eq!(v.read("a.md"), "- TODO a\n* TODO new\n");
    }

    #[test]
    fn capture_into_a_missing_file_creates_it() {
        let v = TempVault::new(&[]);
        assert_eq!(capture(&v, "new", "made/n.md"), "made/n.md:1");
        assert_eq!(v.read("made/n.md"), "* TODO new\n");
    }

    #[test]
    fn capture_with_state_properties_and_tags_renders_them() {
        let v = TempVault::with_file("a.md", "");
        let props = HashMap::from([
            ("b".to_string(), "2".to_string()),
            ("a".to_string(), "1".to_string()),
        ]);
        task_capture(
            &v.config,
            "t",
            "a.md",
            Some("DONE"),
            &props,
            &["x".to_string(), "y".to_string()],
        )
        .unwrap();
        assert_eq!(v.read("a.md"), "* DONE t @a(1) @b(2) #x #y\n");
    }

    #[test]
    fn capture_under_a_childless_task_indents_by_two() {
        let v = TempVault::with_file("a.md", "- TODO a\n- TODO b\n");
        assert_eq!(capture(&v, "new", "a.md:1"), "a.md:2");
        assert_eq!(v.read("a.md"), "- TODO a\n  * TODO new\n- TODO b\n");
    }

    #[test]
    fn capture_under_a_task_with_children_takes_their_indent_and_lands_last() {
        let v = TempVault::with_file(
            "a.md",
            "- TODO a\n  note\n  - TODO c\n    - deep\n- TODO b\n",
        );
        assert_eq!(capture(&v, "new", "a.md:1"), "a.md:5");
        assert_eq!(
            v.read("a.md"),
            "- TODO a\n  note\n  - TODO c\n    - deep\n  * TODO new\n- TODO b\n"
        );
    }

    #[test]
    fn capture_under_a_task_in_a_file_without_a_final_newline() {
        let v = TempVault::with_file("a.md", "- TODO a\n  - TODO c");
        capture(&v, "new", "a.md:1");
        assert_eq!(v.read("a.md"), "- TODO a\n  - TODO c\n  * TODO new\n");
    }

    #[test]
    fn capture_under_a_uid_is_the_same_write_as_under_its_address() {
        let v = TempVault::with_file("a.md", "- x\n- TODO a @id(u1)\n  - TODO c\n");
        let (file, index) = crate::index::bullet_wearing(&v.config, "u1").unwrap();
        capture(&v, "new", &format!("{}:{}", file, index + 1));
        assert!(
            v.read("a.md")
                .starts_with("- x\n- TODO a @id(u1)\n  - TODO c\n  * TODO new @id(")
        );
    }

    #[test]
    fn capture_under_a_lone_marker_bullet_indents_by_two() {
        let v = TempVault::with_file("a.md", "-\n- TODO b\n");
        capture(&v, "new", "a.md:1");
        assert_eq!(v.read("a.md"), "-\n  * TODO new\n- TODO b\n");
    }

    #[test]
    fn bullet_set_text_only_keeps_the_subtree_and_the_id() {
        let v = TempVault::with_file("a.md", "  * old @id(b1)\n    more\n    - kid\n- next\n");
        bullet_set(&v.config, "b1", Some("new"), None).unwrap();
        assert_eq!(v.read("a.md"), "  * new @id(b1)\n    - kid\n- next\n");
    }

    #[test]
    fn bullet_set_text_lines_become_continuation_at_the_child_indent() {
        let v = TempVault::with_file("a.md", "- old @id(b1)\n  - kid\n- next\n");
        bullet_set(&v.config, "b1", Some("new\nsecond\n\nthird"), None).unwrap();
        assert_eq!(
            v.read("a.md"),
            "- new @id(b1)\n  second\n\n  third\n  - kid\n- next\n"
        );
    }

    #[test]
    fn bullet_set_body_only_keeps_the_text_and_continuation() {
        let v = TempVault::with_file("a.md", "- text @id(b1)\n  cont\n  - old kid\n- next\n");
        bullet_set(&v.config, "b1", None, Some("- a\n  - b\n\n- c")).unwrap();
        assert_eq!(
            v.read("a.md"),
            "- text @id(b1)\n  cont\n  - a\n    - b\n\n  - c\n- next\n"
        );
    }

    #[test]
    fn bullet_set_empty_body_removes_the_children() {
        let v = TempVault::with_file("a.md", "- text @id(b1)\n  - kid\n- next\n");
        bullet_set(&v.config, "b1", None, Some("")).unwrap();
        assert_eq!(v.read("a.md"), "- text @id(b1)\n- next\n");
    }

    #[test]
    fn bullet_set_both_writes_text_then_body() {
        let v = TempVault::with_file("a.md", "- text @id(b1)\n  - old\n- next\n");
        bullet_set(&v.config, "b1", Some("new\nmore"), Some("- kid")).unwrap();
        assert_eq!(v.read("a.md"), "- new @id(b1)\n  more\n  - kid\n- next\n");
    }

    #[test]
    fn bullet_set_without_children_writes_the_body_at_two() {
        let v = TempVault::with_file("a.md", "- text @id(b1)\n- next\n");
        bullet_set(&v.config, "b1", None, Some("- kid")).unwrap();
        assert_eq!(v.read("a.md"), "- text @id(b1)\n  - kid\n- next\n");
    }

    #[test]
    fn bullet_set_under_a_tab_indented_child_writes_two_spaces() {
        let v = TempVault::with_file("a.md", "- text @id(b1)\n\t- old\n- next\n");
        bullet_set(&v.config, "b1", None, Some("- kid")).unwrap();
        assert_eq!(v.read("a.md"), "- text @id(b1)\n  - kid\n- next\n");
    }

    #[test]
    fn bullet_set_on_a_bullet_opening_a_fence() {
        let v = TempVault::with_file("a.md", "- ```js @id(b1)\n  let x;\n  ```\n- next\n");
        bullet_set(&v.config, "b1", None, Some("")).unwrap();
        assert_eq!(v.read("a.md"), "- ```js @id(b1)\n  let x;\n  ```\n- next\n");
    }

    #[test]
    fn bullet_set_text_on_a_lone_marker_with_an_id() {
        let v = TempVault::with_file("a.md", "- @id(b1)\n- next\n");
        bullet_set(&v.config, "b1", Some("filled"), None).unwrap();
        assert_eq!(v.read("a.md"), "- filled @id(b1)\n- next\n");
    }

    #[test]
    fn bullet_set_drops_a_text_id_it_must_put_back() {
        let v = TempVault::with_file("a.md", "- old @id(b1) @p(1)\n");
        bullet_set(&v.config, "b1", Some("new @id(zz)"), None).unwrap();
        assert_eq!(v.read("a.md"), "- new @id(b1)\n");
    }

    #[test]
    fn bullet_add_first_lands_before_the_first_child_after_continuation() {
        let v = TempVault::with_file(
            "a.md",
            "* p @id(p1)\n  cont\n  - k1\n    - deep\n  - k2\n- next\n",
        );
        bullet_add(&v.config, "p1", "new", ChildPosition::First).unwrap();
        assert_eq!(
            v.read("a.md"),
            "* p @id(p1)\n  cont\n  * new\n  - k1\n    - deep\n  - k2\n- next\n"
        );
    }

    #[test]
    fn bullet_add_last_lands_after_the_whole_subtree() {
        let v = TempVault::with_file("a.md", "* p @id(p1)\n  - k1\n    - deep\n\n- next\n");
        bullet_add(&v.config, "p1", "new", ChildPosition::Last).unwrap();
        assert_eq!(
            v.read("a.md"),
            "* p @id(p1)\n  - k1\n    - deep\n  * new\n\n- next\n"
        );
    }

    #[test]
    fn bullet_add_under_a_childless_bullet_without_a_final_newline_indents_by_two() {
        let v = TempVault::with_file("a.md", "- p @id(p1)");
        bullet_add(&v.config, "p1", "new", ChildPosition::Last).unwrap();
        assert_eq!(v.read("a.md"), "- p @id(p1)\n  - new\n");
    }

    #[test]
    fn bullet_add_under_a_lone_marker_takes_its_marker_and_indents_by_two() {
        let v = TempVault::with_file("a.md", "+ @id(p1)\n");
        bullet_add(&v.config, "p1", "new", ChildPosition::First).unwrap();
        assert_eq!(v.read("a.md"), "+ @id(p1)\n  + new\n");
    }

    #[test]
    fn bullet_add_last_skips_a_fence_in_the_subtree() {
        let v = TempVault::with_file("a.md", "- p @id(p1)\n  ```\n  - fake\n  ```\n- next\n");
        bullet_add(&v.config, "p1", "new", ChildPosition::Last).unwrap();
        assert_eq!(
            v.read("a.md"),
            "- p @id(p1)\n  ```\n  - fake\n  ```\n  - new\n- next\n"
        );
    }

    #[test]
    fn bullet_append_to_a_file_goes_after_its_last_written_line() {
        let v = TempVault::with_file("a.md", "- a\n  - b\n\n\n");
        bullet_append_to_file(&v.config, "a.md", "new").unwrap();
        assert_eq!(v.read("a.md"), "- a\n  - b\n- new\n\n\n");
    }

    #[test]
    fn index_a_task_by_address_writes_only_its_line() {
        let v = TempVault::with_file("a.md", "- x\n\t- TODO a #t\n\t\tbody\n");
        index_task(&v.config, &IndexTarget::address("a.md:2")).unwrap();
        assert_eq!(v.read("a.md"), "- x\n\t- TODO a #t @id(1)\n\t\tbody\n");
    }

    #[test]
    fn index_a_bullet_by_file_and_path_and_a_lone_marker() {
        let v = TempVault::with_file("a.md", "- a\n-\n  - c\n");
        let second = IndexTarget {
            root: IndexRoot::File("a.md".to_string()),
            path: vec![1],
        };
        index_task(&v.config, &second).unwrap();
        assert_eq!(v.read("a.md"), "- a\n- @id(1)\n  - c\n");
    }

    #[test]
    fn index_a_bullet_opening_a_fence_writes_the_id_on_its_line() {
        let v = TempVault::with_file("a.md", "- ```js\n  let x;\n  ```\n");
        index_task(&v.config, &IndexTarget::address("a.md:1")).unwrap();
        assert_eq!(v.read("a.md"), "- ```js @id(1)\n  let x;\n  ```\n");
    }
}

/// The vault scan's file set: which files are the vault, and what a search of
/// it answers.
#[cfg(test)]
mod scan_contract {
    use crate::bullet_search::search_bullets;
    use crate::config::AgendaConfig;
    use crate::grep::tasks_grep;
    use crate::query::GrepStrategy;
    use crate::test_support::TempVault;
    use std::collections::BTreeMap;

    fn ids(config: &AgendaConfig) -> Vec<String> {
        tasks_grep(config, &GrepStrategy::All.lines(&config.states))
            .unwrap()
            .iter()
            .map(|address| address.to_string())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    #[test]
    fn b2_a_task_in_a_txt_file_is_not_listed() {
        let v = TempVault::new(&[("a.md", "- TODO in md\n"), ("n.txt", "- TODO in txt\n")]);
        assert_eq!(ids(&v.config), vec!["a.md:1"]);
    }

    #[test]
    fn b2_a_task_in_a_gitignored_folder_is_listed() {
        let v = TempVault::new(&[
            (".git/HEAD", "ref: refs/heads/main\n"),
            (".gitignore", "hidden/\n"),
            ("a.md", "- TODO kept\n"),
            ("hidden/b.md", "- TODO in an ignored folder\n"),
        ]);
        assert_eq!(ids(&v.config), vec!["a.md:1", "hidden/b.md:1"]);
    }

    #[test]
    fn b2_a_symlinked_folder_is_walked_once() {
        let v = TempVault::new(&[("real/x.md", "- TODO once\n")]);
        std::os::unix::fs::symlink(v.path().join("real"), v.path().join("link")).unwrap();
        assert_eq!(ids(&v.config), vec!["link/x.md:1"]);
    }

    #[test]
    fn memory_lists_every_file_it_was_handed_non_md_included() {
        let files: BTreeMap<String, String> = [
            ("a.md".to_string(), "- TODO in md\n".to_string()),
            ("n.txt".to_string(), "- TODO in txt\n".to_string()),
        ]
        .into();
        let config = AgendaConfig::from_content(files);
        assert_eq!(ids(&config), vec!["a.md:1", "n.txt:1"]);
        let found = search_bullets(&config, "in txt", 50).unwrap();
        assert_eq!(found.matches.len(), 1);
        assert_eq!(found.matches[0].address, "n.txt:1");
    }

    #[test]
    fn search_bullets_ties_fall_back_to_vault_order_across_files() {
        let v = TempVault::new(&[
            ("b.md", "- the zebra herd\n"),
            ("a.md", "- the zebra herd\n- another zebra herd\n"),
            ("sub/c.md", "- the zebra herd\n"),
            ("a0.md", "- stray zebra and herd apart\n"),
        ]);
        let found = search_bullets(&v.config, "zebra herd", 50).unwrap();
        let addresses: Vec<&str> = found.matches.iter().map(|m| m.address.as_str()).collect();
        assert_eq!(
            addresses,
            vec!["a.md:1", "a.md:2", "b.md:1", "sub/c.md:1", "a0.md:1"]
        );
    }
}

/// What `get` answers for a query, pinned before the query module owns the read pipeline
/// (the `Query` contract, 2026-12-06).
#[cfg(test)]
mod query_contract {
    use crate::cli::handle_get_filtered_tasks;
    use crate::query::{GrepStrategy, analyze_query, parse_and_filter, parse_query};
    use crate::repository::MarkdownTaskRepository;
    use crate::test_support::TempVault;
    use serde_json::Value;

    fn get(vault: &TempVault, query: &str, children: bool, ancestors: bool) -> Value {
        crate::cli::answer(handle_get_filtered_tasks(
            &vault.config,
            &Some(query.to_string()),
            &None,
            children,
            ancestors,
            false,
        ))
    }

    fn titles(answer: &Value) -> Vec<String> {
        answer
            .as_array()
            .unwrap()
            .iter()
            .map(|task| task["title"].as_str().unwrap().to_string())
            .collect()
    }

    fn garden() -> TempVault {
        TempVault::new(&[(
            "tasks.md",
            "* TODO garden @id(1)\n  * TODO weed\n  * DONE plant\n* TODO house @id(2)\n  * TODO paint\n",
        )])
    }

    fn strategy(query: &str) -> GrepStrategy {
        analyze_query(&parse_query(query).unwrap())
    }

    fn files(names: &[&str]) -> GrepStrategy {
        GrepStrategy::Files {
            files: names.iter().map(|name| name.to_string()).collect(),
        }
    }

    #[test]
    fn c3_a_file_term_reads_only_that_file() {
        assert_eq!(strategy("file:a.md"), files(&["a.md"]));
        assert_eq!(strategy("file:a.md AND tag:x"), files(&["a.md"]));
        assert_eq!(strategy("file:a.md AND file:b.md"), files(&[]));
        assert_eq!(strategy("file:b.md OR file:a.md"), files(&["a.md", "b.md"]));
    }

    #[test]
    fn c3_a_file_term_never_narrows_what_it_cannot_bound() {
        assert_eq!(strategy("-file:a.md"), GrepStrategy::All);
        assert_eq!(strategy("file:a.md OR tag:x"), GrepStrategy::All);
        assert_eq!(strategy("tag:x OR file:a.md"), GrepStrategy::All);
        assert_eq!(strategy("-file:a.md AND file:b.md"), files(&["b.md"]));
    }

    #[test]
    fn c3_a_file_that_is_not_in_the_vault_answers_nothing() {
        let v = TempVault::new(&[("a.md", "* TODO in a\n"), ("notes.txt", "* TODO in text\n")]);
        assert!(titles(&get(&v, "file:missing.md", false, false)).is_empty());
        assert!(titles(&get(&v, "file:notes.txt", false, false)).is_empty());
        assert_eq!(titles(&get(&v, "file:a.md", false, false)), vec!["in a"]);
    }

    #[test]
    fn c3_parent_reads_the_parents_file_and_finds_children_there() {
        let v = TempVault::new(&[
            ("a.md", "* TODO other @id(7)\n  * TODO not mine\n"),
            ("b.md", "* TODO garden @id(1)\n  * TODO weed\n"),
        ]);
        assert_eq!(titles(&get(&v, "parent:1", false, false)), vec!["weed"]);
        assert_eq!(
            titles(&get(&v, "parent:1 OR parent:7", false, false)),
            vec!["not mine", "weed"]
        );
        assert_eq!(
            titles(&get(&v, "-parent:1 AND file:a.md", false, false)),
            vec!["other", "not mine"]
        );
        assert!(titles(&get(&v, "parent:9", false, false)).is_empty());
    }

    #[test]
    fn c1_parent_through_the_cli_resolves_the_id() {
        let v = garden();
        assert_eq!(
            titles(&get(&v, "parent:1", false, false)),
            vec!["weed", "plant"]
        );
        assert_eq!(
            titles(&get(&v, "-parent:1 AND state:DONE", false, false)),
            Vec::<String>::new()
        );
        assert_eq!(
            titles(&get(&v, "-parent:1 AND -state:DONE", false, false)),
            vec!["garden", "house", "paint"]
        );
    }

    #[test]
    fn c1_parent_through_the_test_helper_matches_nothing() {
        let v = garden();
        let tasks = MarkdownTaskRepository::new(&v.config)
            .load_all_tasks(false)
            .unwrap();
        assert!(parse_and_filter("parent:1", &tasks).unwrap().is_empty());
        assert_eq!(
            parse_and_filter("-parent:1", &tasks).unwrap().len(),
            tasks.len()
        );
    }

    fn two_files() -> TempVault {
        TempVault::new(&[
            ("a.md", "* TODO in a\n* DONE done in a\n"),
            ("sub/b.md", "* TODO in b\n"),
            ("c.md", "* TODO in c #x\n"),
        ])
    }

    #[test]
    fn c1_file_names_one_file() {
        let v = two_files();
        assert_eq!(
            titles(&get(&v, "file:sub/b.md", false, false)),
            vec!["in b"]
        );
        assert_eq!(
            titles(&get(&v, "file:a.md OR file:c.md", false, false)),
            vec!["in a", "done in a", "in c"]
        );
    }

    #[test]
    fn c1_a_negated_file_answers_every_other_file() {
        let v = two_files();
        assert_eq!(
            analyze_query(&parse_query("-file:a.md").unwrap()),
            GrepStrategy::All
        );
        assert_eq!(
            titles(&get(&v, "-file:a.md", false, false)),
            vec!["in c", "in b"]
        );
        assert_eq!(
            titles(&get(&v, "-file:a.md AND state:TODO", false, false)),
            vec!["in c", "in b"]
        );
        assert_eq!(
            titles(&get(&v, "file:a.md AND -file:a.md", false, false)),
            Vec::<String>::new()
        );
    }

    #[test]
    fn c1_a_union_of_unlike_terms_reads_both_sides() {
        let v = TempVault::new(&[
            ("a.md", "* TODO tagged #x\n* TODO other\n"),
            ("b.md", "* TODO dated @due(2026-07-06)\n* TODO plain\n"),
        ]);
        let expr = parse_query("tag:x OR property:due").unwrap();
        assert!(matches!(analyze_query(&expr), GrepStrategy::Union { .. }));
        assert_eq!(
            titles(&get(&v, "tag:x OR property:due", false, false)),
            vec!["tagged", "dated"]
        );
    }

    #[test]
    fn c1_a_date_matches_a_datetime_but_a_datetime_matches_only_itself() {
        let v = TempVault::new(&[(
            "a.md",
            "* TODO plain @scheduled(2026-07-06)\n* TODO timed @scheduled(2026-07-06T10:00)\n* TODO later @scheduled(2026-07-06T11:00)\n* TODO other day @scheduled(2026-07-07T10:00)\n",
        )]);
        assert_eq!(
            titles(&get(&v, "property:scheduled=2026-07-06", false, false)),
            vec!["timed", "later", "plain"]
        );
        assert_eq!(
            titles(&get(
                &v,
                "property:scheduled=2026-07-06T10:00",
                false,
                false
            )),
            vec!["timed"]
        );
    }

    #[test]
    fn c1_include_children_and_ancestors_keep_the_sorted_order_together() {
        let v = TempVault::new(&[(
            "a.md",
            "* TODO root a\n  * NEXT mid a\n    * TODO leaf a\n* TODO root b\n  * NEXT mid b\n",
        )]);
        let answer = get(&v, "state:NEXT", true, true);
        let roots = titles(&answer);
        assert_eq!(roots, vec!["root a", "root b"]);
        assert_eq!(titles(&answer[0]["children"]), vec!["mid a"],);
        assert_eq!(
            titles(&answer[0]["children"][0]["children"]),
            vec!["leaf a"]
        );
    }

    #[test]
    fn c1_a_bad_query_answers_a_400_with_the_position() {
        let v = garden();
        let answers: Vec<String> = ["tag:", "(tag:a", "tag:a AND", "foo:bar", ""]
            .iter()
            .map(|q| get(&v, q, false, false).to_string())
            .collect();
        assert_eq!(
            answers,
            vec![
                r#"{"code":400,"error":"query error at position 4: expected value for tag but reached end of input"}"#,
                r#"{"code":400,"error":"query error at position 6: expected ')' but reached end of input"}"#,
                r#"{"code":400,"error":"query error at position 9: unexpected end of input"}"#,
                r#"{"code":400,"error":"query error at position 0: unexpected token \"ident\""}"#,
                r#"{"code":400,"error":"query error at position 0: empty query"}"#,
            ]
        );
    }
}

/// `Query` answers what `get` answers, for every shape the contract pinned (the `Query` contract, 2026-12-06).
#[cfg(test)]
mod query_type {
    use crate::cli::handle_get_filtered_tasks;
    use crate::query::{Include, Query};
    use crate::test_support::TempVault;
    use serde_json::{Value, json};

    fn through_query(v: &TempVault, text: &str, children: bool, ancestors: bool) -> Value {
        let query = Query::prepare(&v.config, text).unwrap();
        let include = Include {
            children,
            ancestors,
            ..Include::default()
        };
        json!(query.tasks(&include).unwrap())
    }

    fn through_get(v: &TempVault, text: &str, children: bool, ancestors: bool) -> Value {
        crate::cli::answer(handle_get_filtered_tasks(
            &v.config,
            &Some(text.to_string()),
            &None,
            children,
            ancestors,
            false,
        ))
    }

    fn titles(answer: &Value) -> Vec<String> {
        answer
            .as_array()
            .unwrap()
            .iter()
            .map(|task| task["title"].as_str().unwrap().to_string())
            .collect()
    }

    fn vault() -> TempVault {
        TempVault::new(&[
            (
                "tasks.md",
                "* TODO garden @id(1) #x\n  * TODO weed\n  * DONE plant\n* TODO house @id(2)\n  * NEXT paint @due(2026-07-06T10:00)\n    * TODO leaf\n",
            ),
            ("sub/b.md", "* TODO in b @due(2026-07-06)\n* TODO plain\n"),
        ])
    }

    #[test]
    fn parent_is_resolved_without_the_caller_doing_anything() {
        let v = vault();
        assert_eq!(
            titles(&through_query(&v, "parent:1", false, false)),
            vec!["weed", "plant"]
        );
        assert_eq!(
            titles(&through_query(&v, "-parent:1 AND state:DONE", false, false)),
            Vec::<String>::new()
        );
    }

    #[test]
    fn every_shape_answers_what_get_answers() {
        let v = vault();
        for text in [
            "parent:1",
            "-parent:1",
            "file:sub/b.md",
            "-file:sub/b.md",
            "file:tasks.md OR file:sub/b.md",
            "tag:x OR property:due",
            "property:due=2026-07-06",
            "property:due=2026-07-06T10:00",
            "state:NEXT",
            "-state:DONE AND title:A",
            "tag:x",
        ] {
            for (children, ancestors) in
                [(false, false), (true, false), (false, true), (true, true)]
            {
                assert_eq!(
                    through_query(&v, text, children, ancestors),
                    through_get(&v, text, children, ancestors),
                    "{text} children={children} ancestors={ancestors}"
                );
            }
        }
    }

    #[test]
    fn a_date_matches_a_datetime_but_a_datetime_matches_only_itself() {
        let v = vault();
        assert_eq!(
            titles(&through_query(&v, "property:due=2026-07-06", false, false)),
            vec!["in b", "paint"]
        );
        assert_eq!(
            titles(&through_query(
                &v,
                "property:due=2026-07-06T10:00",
                false,
                false
            )),
            vec!["paint"]
        );
    }

    #[test]
    fn sort_is_asked_through_include() {
        let v = TempVault::new(&[(
            "a.md",
            "* TODO b @due(2026-02-01)\n* TODO a @due(2026-01-01)\n",
        )]);
        let include = Include {
            sort: vec!["due".to_string()],
            ..Include::default()
        };
        let query = Query::prepare(&v.config, "property:due").unwrap();
        assert_eq!(
            titles(&json!(query.tasks(&include).unwrap())),
            vec!["a", "b"]
        );
    }

    #[test]
    fn everything_has_no_filter() {
        let v = vault();
        let all = Query::everything(&v.config)
            .tasks(&Include::default())
            .unwrap();
        assert_eq!(all.len(), 8);
    }

    #[test]
    fn a_task_set_is_filtered_by_the_same_query() {
        let v = vault();
        let query = Query::prepare(&v.config, "parent:1 AND state:DONE").unwrap();
        let children = crate::repository::MarkdownTaskRepository::new(&v.config)
            .children(&crate::test_support::at("tasks.md:1"));
        assert_eq!(titles(&json!(query.filter(children))), vec!["plant"]);
    }

    #[test]
    fn a_bad_query_keeps_its_position() {
        let v = vault();
        let error = Query::prepare(&v.config, "tag:").err().unwrap();
        assert_eq!(
            error.to_string(),
            "query error at position 4: expected value for tag but reached end of input"
        );
    }
}

/// The compare-and-swap a portal's push to another file needs (handoff 2026-12-12, S6/S7): the
/// hash is the one `file-get` answers for the file the bullet is in, as `file-set --expect-sha256`
/// takes it.
#[cfg(test)]
mod bullet_set_expect_scenario {
    use crate::cli::{Args, CliOutput, output_for};
    use crate::files::content_sha256;
    use clap::Parser;
    use serde_json::Value;
    use tempfile::TempDir;

    const NOTES: &str = "notes.md";

    fn copy() -> TempDir {
        crate::test_support::TempVault::from_scenario("bullet-set-expect", &[NOTES, "other.md"])
            .into_parts()
            .0
    }

    /// `try_parse_from`: before S7 the flag is unknown, and `parse_from` would exit the test binary.
    fn run(dir: &TempDir, args: &[&str]) -> Value {
        let vault = dir.path().to_string_lossy().to_string();
        let mut argv = vec!["agenda-core", "--vault-dir", vault.as_str()];
        argv.extend_from_slice(args);
        let parsed = Args::try_parse_from(argv).unwrap_or_else(|e| panic!("{e}"));
        match output_for(&parsed) {
            CliOutput::Json(answer) => answer,
            _ => panic!("expected a JSON answer"),
        }
    }

    fn read(dir: &TempDir, name: &str) -> String {
        std::fs::read_to_string(dir.path().join(name)).unwrap()
    }

    fn write(dir: &TempDir, name: &str, content: &str) {
        std::fs::write(dir.path().join(name), content).unwrap();
    }

    fn sha_of(dir: &TempDir, name: &str) -> String {
        let answer = run(dir, &["file-get", "--path", name]);
        answer["sha256"].as_str().unwrap().to_string()
    }

    fn set_body(dir: &TempDir, hash: &str, body: &str) -> Value {
        run(
            dir,
            &[
                "bullet-set",
                "--uid",
                "s1",
                "--body",
                body,
                "--expect-sha256",
                hash,
            ],
        )
    }

    fn assert_refused(answer: &Value, dir: &TempDir, expected: &[(&str, &str)]) {
        assert_eq!(answer["code"], 409, "{answer}");
        assert!(answer.get("bullet").is_none(), "{answer}");
        for (name, content) in expected {
            assert_eq!(&read(dir, name), content, "{name}");
        }
    }

    // ---- contract today: without the flag nothing changed --------------------------------

    /// What S7 must not change: a `bullet-set` without `--expect-sha256` still writes over
    /// whatever the file says now.
    #[test]
    fn without_the_flag_bullet_set_writes_over_a_file_changed_since_any_read() {
        let dir = copy();
        let changed = read(&dir, NOTES).replace("second child", "second child, outside");
        write(&dir, NOTES, &changed);

        let answer = run(&dir, &["bullet-set", "--uid", "s1", "--body", "- mine"]);

        assert_eq!(answer["code"], 200, "{answer}");
        let notes = read(&dir, NOTES);
        assert!(
            notes.contains("- Source @id(s1)\n  - mine\n- another note\n"),
            "{notes}"
        );
        assert!(!notes.contains("outside"), "{notes}");
    }

    /// A CRLF file keeps every line, in order, when a bullet in it is written (it comes back LF):
    /// what the hash of the next read is taken over.
    #[test]
    fn bullet_set_on_a_crlf_file_keeps_its_lines_and_their_order() {
        let dir = copy();
        write(
            &dir,
            NOTES,
            "- Source @id(s1)\r\n  - first child\r\n- another note\r\n",
        );

        let answer = run(
            &dir,
            &["bullet-set", "--uid", "s1", "--text", "Source edited"],
        );

        assert_eq!(answer["code"], 200, "{answer}");
        assert_eq!(
            read(&dir, NOTES),
            "- Source edited @id(s1)\n  - first child\n- another note\n"
        );
    }

    /// The bullet `bullet --uid` reads and the one `bullet-set` writes are the same when an id is
    /// worn twice: the first file in sorted order, so a hash read with one names the other's file.
    #[test]
    fn an_id_worn_in_two_files_is_read_and_written_in_the_same_one() {
        let dir = copy();
        write(&dir, "a.md", "- copy @id(s1)\n");

        let read_answer = run(&dir, &["bullet", "--uid", "s1"]);
        let set_answer = run(
            &dir,
            &["bullet-set", "--uid", "s1", "--text", "copy edited"],
        );

        assert_eq!(read_answer["bullet"]["address"], "a.md:1");
        assert_eq!(set_answer["bullet"]["address"], "a.md:1");
        assert!(read(&dir, NOTES).contains("- Source @id(s1)\n"));
    }

    // ---- S7 -------------------------------------------------------------------------------

    #[test]
    fn s7_a_hash_of_the_file_as_it_is_writes_and_answers_the_bullet() {
        let dir = copy();
        let hash = sha_of(&dir, NOTES);

        let answer = set_body(&dir, &hash, "- mine");

        assert_eq!(answer["code"], 200, "{answer}");
        assert_eq!(answer["bullet"]["body"], "- mine");
        assert!(read(&dir, NOTES).contains("- Source @id(s1)\n  - mine\n- another note\n"));
    }

    #[test]
    fn s7_a_file_changed_since_the_read_answers_file_sets_409_and_writes_nothing() {
        let dir = copy();
        let hash = sha_of(&dir, NOTES);
        let changed = read(&dir, NOTES).replace("second child", "second child, outside");
        write(&dir, NOTES, &changed);

        let answer = set_body(&dir, &hash, "- mine");

        assert_refused(&answer, &dir, &[(NOTES, &changed)]);
        assert_eq!(answer["error"], "notes.md changed since it was read");
    }

    /// A change elsewhere in the file counts: the hash is of the whole file, not of the bullet.
    #[test]
    fn s7_a_change_outside_the_bullets_subtree_is_a_change_too() {
        let dir = copy();
        let hash = sha_of(&dir, NOTES);
        let changed = read(&dir, NOTES).replace("another note", "another note, outside");
        write(&dir, NOTES, &changed);

        assert_refused(&set_body(&dir, &hash, "- mine"), &dir, &[(NOTES, &changed)]);
    }

    #[test]
    fn s7_the_id_moved_to_another_line_since_the_read_answers_409() {
        let dir = copy();
        let hash = sha_of(&dir, NOTES);
        let original = read(&dir, NOTES);
        let moved = original.replace(
            "- Source @id(s1)\n  - first child\n  - second child\n- another note\n",
            "- another note\n- Source @id(s1)\n  - first child\n  - second child\n",
        );
        assert_ne!(moved, original);
        write(&dir, NOTES, &moved);

        assert_refused(&set_body(&dir, &hash, "- mine"), &dir, &[(NOTES, &moved)]);
    }

    /// The bullet now lives in `other.md`: the hash read of `notes.md` matches neither file.
    #[test]
    fn s7_the_id_moved_to_another_file_since_the_read_answers_409_and_neither_is_written() {
        let dir = copy();
        let hash = sha_of(&dir, NOTES);
        let notes =
            read(&dir, NOTES).replace("- Source @id(s1)\n  - first child\n  - second child\n", "");
        let other = "- elsewhere\n- Source @id(s1)\n  - first child\n  - second child\n";
        write(&dir, NOTES, &notes);
        write(&dir, "other.md", other);

        assert_refused(
            &set_body(&dir, &hash, "- mine"),
            &dir,
            &[(NOTES, &notes), ("other.md", other)],
        );
    }

    /// A copy of the bullet in a file sorted before it now answers for the id.
    #[test]
    fn s7_the_id_copied_into_an_earlier_file_since_the_read_answers_409() {
        let dir = copy();
        let hash = sha_of(&dir, NOTES);
        let original = read(&dir, NOTES);
        write(&dir, "a.md", "- copy @id(s1)\n");

        assert_refused(
            &set_body(&dir, &hash, "- mine"),
            &dir,
            &[(NOTES, &original), ("a.md", "- copy @id(s1)\n")],
        );
    }

    /// 409, not the 400 "No bullet with id" a write without the flag answers: the source moved on, and
    /// the client re-reads and finds it gone.
    #[test]
    fn s7_the_bullet_deleted_since_the_read_answers_409_and_nothing_is_written() {
        let dir = copy();
        let hash = sha_of(&dir, NOTES);
        let deleted = "- another note\n";
        write(&dir, NOTES, deleted);

        let answer = set_body(&dir, &hash, "- mine");

        assert_refused(&answer, &dir, &[(NOTES, deleted)]);
    }

    #[test]
    fn s7_the_file_deleted_since_the_read_answers_409_and_no_file_is_made() {
        let dir = copy();
        let hash = sha_of(&dir, NOTES);
        std::fs::remove_file(dir.path().join(NOTES)).unwrap();

        let answer = set_body(&dir, &hash, "- mine");

        assert_eq!(answer["code"], 409, "{answer}");
        assert!(!dir.path().join(NOTES).exists());
    }

    /// Content, not time: the same bytes written again (a checkout, a sync tool) are the file read.
    #[test]
    fn s7_the_same_bytes_written_again_since_the_read_still_write() {
        let dir = copy();
        let hash = sha_of(&dir, NOTES);
        let same = read(&dir, NOTES);
        write(&dir, NOTES, &same);

        assert_eq!(set_body(&dir, &hash, "- mine")["code"], 200);
    }

    /// The hash is of the content as read, `\r` included: an untouched CRLF file is never a
    /// mismatch (else a portal's push meets 409 on every retry).
    #[test]
    fn s7_a_crlf_file_untouched_since_the_read_writes() {
        let dir = copy();
        write(
            &dir,
            NOTES,
            "- Source @id(s1)\r\n  - first child\r\n- another note\r\n",
        );
        let hash = sha_of(&dir, NOTES);
        assert_eq!(
            hash,
            content_sha256("- Source @id(s1)\r\n  - first child\r\n- another note\r\n")
        );

        let answer = set_body(&dir, &hash, "- mine");

        assert_eq!(answer["code"], 200, "{answer}");
        assert_eq!(
            read(&dir, NOTES),
            "- Source @id(s1)\n  - mine\n- another note\n"
        );
    }

    /// The BOM is part of what was read, and of the hash.
    #[test]
    fn s7_a_file_with_a_bom_untouched_since_the_read_writes() {
        let dir = copy();
        write(
            &dir,
            NOTES,
            "\u{feff}- first line\n- Source @id(s1)\n  - first child\n",
        );
        let hash = sha_of(&dir, NOTES);

        let answer = set_body(&dir, &hash, "- mine");

        assert_eq!(answer["code"], 200, "{answer}");
        assert_eq!(
            read(&dir, NOTES),
            "\u{feff}- first line\n- Source @id(s1)\n  - mine\n"
        );
    }

    /// A BOM before the first line once hid its bullet, so a portal to it was drawn as removed.
    #[test]
    fn a_bullet_on_the_first_line_after_a_bom_resolves_by_uid() {
        let dir = copy();
        write(&dir, NOTES, "\u{feff}- Source @id(s1)\n  - first child\n");

        let answer = run(&dir, &["bullet", "--uid", "s1"]);

        assert_eq!(answer["bullet"]["address"], "notes.md:1", "{answer}");
        assert_eq!(answer["bullet"]["text"], "Source @id(s1)", "{answer}");
    }

    /// The BOM is the file's, not the line's: a write to the first line keeps it.
    #[test]
    fn a_write_to_the_first_line_after_a_bom_keeps_the_bom() {
        let dir = copy();
        write(&dir, NOTES, "\u{feff}- Source @id(s1)\n  - first child\n");

        let answer = run(
            &dir,
            &["bullet-set", "--uid", "s1", "--text", "Source edited"],
        );

        assert_eq!(answer["code"], 200, "{answer}");
        assert_eq!(
            read(&dir, NOTES),
            "\u{feff}- Source edited @id(s1)\n  - first child\n"
        );
    }

    /// `bullet --uid` and `file-get` answer one hash for one file, whatever its bytes.
    #[test]
    fn bullet_uid_and_file_get_hash_a_file_alike() {
        let contents: [&[u8]; 2] = [
            b"- Source @id(s1)\n  - caf\xe9 \xff\n",
            "\u{feff}- Source @id(s1)\r\n  - child\r\n".as_bytes(),
        ];
        for bytes in contents {
            let dir = copy();
            std::fs::write(dir.path().join(NOTES), bytes).unwrap();

            let bullet = run(&dir, &["bullet", "--uid", "s1"]);

            assert_eq!(bullet["sha256"], sha_of(&dir, NOTES), "{bytes:?}");
        }
    }

    /// A hash core did not answer (another case, not hex, empty) is a mismatch, as in `file-set`.
    #[test]
    fn s7_a_hash_core_never_answered_is_a_mismatch() {
        let dir = copy();
        let original = read(&dir, NOTES);
        let upper = sha_of(&dir, NOTES).to_uppercase();

        for hash in [upper.as_str(), "not-a-hash", ""] {
            assert_refused(&set_body(&dir, hash, "- mine"), &dir, &[(NOTES, &original)]);
        }
    }

    /// The hash a client sends comes from the same read as the words it merges over: `bullet`
    /// answers the `sha256` of the file it read, the one `file-get` answers.
    #[test]
    fn s7_bullet_by_uid_answers_the_sha256_of_its_file() {
        let dir = copy();

        let answer = run(&dir, &["bullet", "--uid", "s1"]);

        assert_eq!(answer["sha256"], sha_of(&dir, NOTES), "{answer}");
    }

    /// Under `--overlay --no-write` the file read is the overlay's: its hash is what is compared,
    /// and a 409 answers no `files`.
    #[test]
    fn s7_under_no_write_the_hash_compared_is_the_overlays() {
        let dir = copy();
        let disk = read(&dir, NOTES);
        let held = disk.replace("second child", "second child, held");
        let overlay = serde_json::json!({ NOTES: held }).to_string();
        let held_hash = content_sha256(&held);
        let disk_hash = content_sha256(&disk);
        let under = |hash: &str| {
            run(
                &dir,
                &[
                    "--overlay",
                    &overlay,
                    "--no-write",
                    "bullet-set",
                    "--uid",
                    "s1",
                    "--body",
                    "- mine",
                    "--expect-sha256",
                    hash,
                ],
            )
        };

        let written = under(&held_hash);
        let refused = under(&disk_hash);

        assert_eq!(written["code"], 200, "{written}");
        assert!(
            written["files"][NOTES]["after"]
                .as_str()
                .unwrap()
                .contains("  - mine\n")
        );
        assert_eq!(refused["code"], 409, "{refused}");
        assert!(refused.get("files").is_none(), "{refused}");
        assert_eq!(read(&dir, NOTES), disk);
    }

    #[test]
    fn s7_the_flag_with_neither_text_nor_body_is_still_a_400() {
        let dir = copy();
        let hash = sha_of(&dir, NOTES);

        let answer = run(
            &dir,
            &["bullet-set", "--uid", "s1", "--expect-sha256", &hash],
        );

        assert_eq!(answer["code"], 400, "{answer}");
    }
}

/// `change --state` with a word outside the vocabulary: refused, nothing written.
#[cfg(test)]
mod change_unknown_state {
    use crate::cli::handle_change;
    use crate::task_edit::TagChange;
    use crate::test_support::TempVault;

    fn change(vault: &TempVault, state: &str) -> serde_json::Value {
        crate::cli::answer(handle_change(
            &vault.config,
            Some("tasks.md:1"),
            None,
            Some(state),
            None,
            &TagChange::default(),
        ))
    }

    #[test]
    fn a_state_that_is_not_a_state_is_refused_and_nothing_is_written() {
        let vault = TempVault::from_scenario("change-unknown-state", &["tasks.md"]);
        let before = vault.read("tasks.md");

        let answer = change(&vault, "BOGUS");

        assert_eq!(answer["code"], 400, "{answer}");
        assert_eq!(vault.read("tasks.md"), before);

        let answer = change(&vault, "DONE");

        assert_eq!(answer["code"], 200, "{answer}");
        assert!(vault.read("tasks.md").starts_with("- DONE keep me\n"));
    }
}

/// A vault that is not a directory is refused at config load, by every command.
#[cfg(test)]
mod missing_vault {
    use super::scenarios::*;
    use crate::cli::{Args, CliOutput, output_for};
    use clap::Parser;

    fn answer(vault: &std::path::Path, command: &str) -> serde_json::Value {
        let vault = vault.to_string_lossy().to_string();
        match output_for(&Args::parse_from([
            "agenda-core",
            "--vault-dir",
            &vault,
            command,
        ])) {
            CliOutput::Json(answer) => answer,
            _ => panic!("expected a JSON answer"),
        }
    }

    #[test]
    fn a_vault_that_is_not_a_directory_is_refused() {
        let absent = answer(&vault_path("missing-vault").join("absent"), "get");
        assert_eq!(absent["code"], 400, "{absent}");
        assert!(absent["error"].as_str().unwrap().contains("absent"));

        let file = answer(
            &vault_path("missing-vault").join("not-a-folder.md"),
            "states",
        );
        assert_eq!(file["code"], 400, "{file}");

        let folder = answer(&vault_path("missing-vault"), "get");
        assert!(folder.is_array(), "{folder}");
    }
}

/// `set --property` refuses an argument in neither property form.
#[cfg(test)]
mod set_property_bogus {
    use crate::cli::{Args, CliOutput, output_for};
    use crate::test_support::TempVault;
    use clap::Parser;

    fn set(vault: &TempVault, properties: &[&str]) -> serde_json::Value {
        let dir = vault.path().to_string_lossy().to_string();
        let mut argv = vec![
            "agenda-core",
            "--vault-dir",
            &dir,
            "set",
            "--id",
            "tasks.md:1",
        ];
        argv.push("--property");
        argv.extend(properties);
        match output_for(&Args::parse_from(argv)) {
            CliOutput::Json(answer) => answer,
            _ => panic!("expected a JSON answer"),
        }
    }

    #[test]
    fn an_argument_that_is_no_property_is_refused_and_nothing_is_written() {
        let vault = TempVault::from_scenario("set-property-bogus", &["tasks.md"]);
        let before = vault.read("tasks.md");

        let alone = set(&vault, &["bogus"]);
        assert_eq!(alone["code"], 400, "{alone}");
        assert!(alone["error"].as_str().unwrap().contains("bogus"));

        let beside = set(&vault, &["ok=1", "bogus"]);
        assert_eq!(beside["code"], 400, "{beside}");
        assert_eq!(vault.read("tasks.md"), before);

        let both = set(&vault, &["due=2026-12-13", "size(L)"]);
        assert_eq!(both["code"], 200, "{both}");
        let first = vault.read("tasks.md").lines().next().unwrap().to_string();
        assert!(first.contains("@due(2026-12-13)"), "{first}");
        assert!(first.contains("@size(L)"), "{first}");
    }
}

/// A tree's nodes carry a body only when `--include-body` asks for one.
#[cfg(test)]
mod tree_body {
    use super::scenarios::*;
    use crate::cli::handle_get_filtered_tasks;
    use crate::config::AgendaConfig;
    use serde_json::Value;

    fn get(query: &str, children: bool, ancestors: bool, body: bool) -> Value {
        let config = AgendaConfig::new(vault_path("tree-body"));
        let answer = crate::cli::answer(handle_get_filtered_tasks(
            &config,
            &Some(query.to_string()),
            &None,
            children,
            ancestors,
            body,
        ));
        answer[0].clone()
    }

    #[test]
    fn without_the_flag_no_node_carries_a_body() {
        let up = get("tag:pick", false, true, false);
        assert_eq!(up["title"], "parent");
        assert_eq!(up["body"], "");
        assert_eq!(up["children"][0]["body"], "");

        let down = get("state:TODO", true, false, false);
        assert_eq!(down["body"], "");
        assert_eq!(down["children"][0]["body"], "");
    }

    #[test]
    fn with_the_flag_every_node_carries_its_body() {
        let up = get("tag:pick", false, true, true);
        assert!(up["body"].as_str().unwrap().starts_with("parent prose"));
        assert_eq!(up["children"][0]["body"], "child prose");

        let down = get("state:TODO", true, false, true);
        assert!(down["body"].as_str().unwrap().starts_with("parent prose"));
        assert_eq!(down["children"][0]["body"], "child prose");
    }
}

/// A `:` in a filename: an address splits on its last `:`.
#[cfg(test)]
mod colon_filename {
    use crate::cli::{Args, CliOutput, output_for};
    use crate::test_support::TempVault;
    use clap::Parser;
    use serde_json::Value;

    const FILE: &str = "2026-10-17 10:00.md";

    fn run(vault: &TempVault, args: &[&str]) -> Value {
        let dir = vault.path().to_string_lossy().to_string();
        let mut argv = vec!["agenda-core", "--vault-dir", &dir];
        argv.extend(args);
        match output_for(&Args::parse_from(argv)) {
            CliOutput::Json(answer) => answer,
            _ => panic!("expected a JSON answer"),
        }
    }

    #[test]
    fn a_file_with_a_colon_in_its_name_is_read_and_written() {
        let vault = TempVault::from_whole_scenario("colon-filename");
        let first = format!("{FILE}:1");
        let second = format!("{FILE}:2");

        let listed = run(&vault, &["get"]);
        let ids: Vec<&str> = listed
            .as_array()
            .unwrap()
            .iter()
            .map(|task| task["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, vec![first.as_str(), second.as_str()], "{listed}");

        let one = run(&vault, &["task", "--task-id", &first]);
        assert_eq!(one["task"]["title"], "meeting at ten", "{one}");
        assert_eq!(one["task"]["children"][0]["id"], second.as_str());

        let changed = run(&vault, &["change", "--task-id", &second, "--state", "DONE"]);
        assert_eq!(changed["code"], 200, "{changed}");
        assert!(vault.read(FILE).contains("    - DONE write the notes\n"));

        let linked = run(&vault, &["backlinks", "--path", FILE]);
        assert_eq!(linked["backlinks"].as_array().unwrap().len(), 1, "{linked}");

        let no_line = run(&vault, &["task", "--task-id", FILE]);
        assert_eq!(no_line["code"], 400, "{no_line}");
    }
}
