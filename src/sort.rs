//! The one sort `get` answers in: the vault's `sort`, or the criteria asked for.

use crate::config::AgendaConfig;
use crate::task::Task;
use std::borrow::Cow;

/// `state`, `tag:<name>` (carriers first), or a property name compared as text.
fn compare_by(criterion: &str, a: &Task, b: &Task) -> std::cmp::Ordering {
    if criterion == "state" {
        return a.state.cmp(&b.state);
    }

    if let Some(tag) = criterion.strip_prefix("tag:") {
        let a_has = a.tags.iter().any(|t| t == tag);
        let b_has = b.tags.iter().any(|t| t == tag);
        // `false < true`, so comparing b to a is what puts the carriers first.
        return b_has.cmp(&a_has);
    }

    match (a.properties.get(criterion), b.properties.get(criterion)) {
        (Some(left), Some(right)) => sortable_value(left).cmp(&sortable_value(right)),
        // A task that has the property at all comes before one that does not.
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

/// A bare date sorts as the end of its day, after "09:00 on the 1st".
fn sortable_value(value: &str) -> Cow<'_, str> {
    if value.contains('-') && !value.contains('T') {
        return Cow::Owned(format!("{}TZZ:ZZ", value));
    }
    Cow::Borrowed(value)
}

/// Stable: tasks no criterion separates keep the order they arrived in.
pub fn tasks_sort(config: &AgendaConfig, tasks: &mut [Task], criteria: &[String]) {
    let criteria = if criteria.is_empty() {
        &config.sort[..]
    } else {
        criteria
    };

    tasks.sort_by(|a, b| {
        for criterion in criteria {
            let ordering = compare_by(criterion, a, b);
            if ordering != std::cmp::Ordering::Equal {
                return ordering;
            }
        }
        std::cmp::Ordering::Equal
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use indexmap::IndexMap;
    use std::path::PathBuf;

    fn test_config() -> AgendaConfig {
        AgendaConfig::new(PathBuf::from("."))
    }

    fn sortable(title: &str, state: &str, tags: &[&str], properties: &[(&str, &str)]) -> Task {
        let mut props = IndexMap::new();
        for (key, value) in properties {
            props.insert(key.to_string(), value.to_string());
        }
        Task {
            title: title.to_string(),
            state: state.to_string(),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            raw: String::new(),
            body: String::new(),
            id: format!("test.md:{}", title.len()),
            parent: None,
            children: vec![],
            properties: props,
            uid: None,
            _ancestor: false,
        }
    }

    fn titles(tasks: &[Task]) -> Vec<&str> {
        tasks.iter().map(|t| t.title.as_str()).collect()
    }

    #[test]
    fn test_tasks_sort_by_tag_puts_carriers_first() {
        let mut tasks = vec![
            sortable("plain", "TODO", &[], &[]),
            sortable("batched", "TODO", &["batch"], &[]),
            sortable("other", "TODO", &["urgent"], &[]),
        ];

        tasks_sort(&test_config(), &mut tasks, &["tag:batch".to_string()]);

        assert_eq!(titles(&tasks), vec!["batched", "plain", "other"]);
    }

    #[test]
    fn test_tasks_sort_by_an_absent_tag_changes_nothing() {
        let mut tasks = vec![
            sortable("first", "TODO", &[], &[]),
            sortable("second", "TODO", &["batch"], &[]),
        ];

        tasks_sort(&test_config(), &mut tasks, &["tag:nobody".to_string()]);

        assert_eq!(titles(&tasks), vec!["first", "second"]);
    }

    #[test]
    fn test_tasks_sort_falls_back_to_the_vaults_own_criteria() {
        let mut config = test_config();
        config.sort = vec!["tag:batch".to_string()];

        let mut tasks = vec![
            sortable("plain", "TODO", &[], &[]),
            sortable("batched", "TODO", &["batch"], &[]),
        ];

        tasks_sort(&config, &mut tasks, &[]);

        assert_eq!(titles(&tasks), vec!["batched", "plain"]);
    }

    #[test]
    fn test_the_default_criteria_are_scheduled_then_priority() {
        assert_eq!(test_config().sort, vec!["scheduled", "priority"]);
    }

    #[test]
    fn test_a_bare_date_sorts_after_a_timed_one_on_the_same_day() {
        let mut tasks = vec![
            sortable("all day", "TODO", &[], &[("scheduled", "2026-01-01")]),
            sortable("at nine", "TODO", &[], &[("scheduled", "2026-01-01T09:00")]),
        ];

        tasks_sort(&test_config(), &mut tasks, &["scheduled".to_string()]);

        assert_eq!(titles(&tasks), vec!["at nine", "all day"]);
    }

    #[test]
    fn test_a_task_without_the_property_sorts_last() {
        let mut tasks = vec![
            sortable("none", "TODO", &[], &[]),
            sortable("has one", "TODO", &[], &[("priority", "A")]),
        ];

        tasks_sort(&test_config(), &mut tasks, &["priority".to_string()]);

        assert_eq!(titles(&tasks), vec!["has one", "none"]);
    }

    #[test]
    fn test_tasks_sort_by_state() {
        let mut tasks = vec![
            Task {
                title: "Task A".to_string(),
                state: "DONE".to_string(),
                tags: vec![],
                raw: "* DONE Task A".to_string(),
                body: String::new(),
                id: "test.md:1".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::new(),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Task B".to_string(),
                state: "TODO".to_string(),
                tags: vec![],
                raw: "* TODO Task B".to_string(),
                body: String::new(),
                id: "test.md:2".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::new(),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Task C".to_string(),
                state: "IN_PROGRESS".to_string(),
                tags: vec![],
                raw: "* IN_PROGRESS Task C".to_string(),
                body: String::new(),
                id: "test.md:3".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::new(),
                uid: None,
                _ancestor: false,
            },
        ];

        tasks_sort(&test_config(), &mut tasks, &["state".to_string()]);

        assert_eq!(tasks[0].state, "DONE");
        assert_eq!(tasks[1].state, "IN_PROGRESS");
        assert_eq!(tasks[2].state, "TODO");
    }

    #[test]
    fn test_tasks_sort_by_priority_then_state() {
        let mut tasks = vec![
            Task {
                title: "Task A".to_string(),
                state: "TODO".to_string(),
                tags: vec![],
                raw: "* TODO Task A @priority(2)".to_string(),
                body: String::new(),
                id: "test.md:1".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::from([("priority".to_string(), "2".to_string())]),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Task B".to_string(),
                state: "TODO".to_string(),
                tags: vec![],
                raw: "* TODO Task B @priority(1)".to_string(),
                body: String::new(),
                id: "test.md:2".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::from([("priority".to_string(), "1".to_string())]),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Task C".to_string(),
                state: "TODO".to_string(),
                tags: vec![],
                raw: "* TODO Task C @priority(1)".to_string(),
                body: String::new(),
                id: "test.md:3".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::from([("priority".to_string(), "1".to_string())]),
                uid: None,
                _ancestor: false,
            },
        ];

        tasks_sort(
            &test_config(),
            &mut tasks,
            &["priority".to_string(), "state".to_string()],
        );

        assert_eq!(tasks[0].properties.get("priority"), Some(&"1".to_string()));
        assert_eq!(tasks[1].properties.get("priority"), Some(&"1".to_string()));
        assert_eq!(tasks[2].properties.get("priority"), Some(&"2".to_string()));
    }

    #[test]
    fn test_tasks_sort_by_scheduled() {
        let mut tasks = vec![
            Task {
                title: "Task A".to_string(),
                state: "TODO".to_string(),
                tags: vec![],
                raw: "* TODO Task A @scheduled(2024-02-01)".to_string(),
                body: String::new(),
                id: "test.md:1".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::from([("scheduled".to_string(), "2024-02-01".to_string())]),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Task B".to_string(),
                state: "TODO".to_string(),
                tags: vec![],
                raw: "* TODO Task B @scheduled(2024-01-15)".to_string(),
                body: String::new(),
                id: "test.md:2".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::from([("scheduled".to_string(), "2024-01-15".to_string())]),
                uid: None,
                _ancestor: false,
            },
        ];

        tasks_sort(&test_config(), &mut tasks, &["scheduled".to_string()]);

        assert_eq!(tasks[0].title, "Task B");
        assert_eq!(tasks[1].title, "Task A");
    }
}
