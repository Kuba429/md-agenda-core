use crate::config::AgendaConfig;
use crate::line;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// The word right after the bullet marker, when `config.states` knows it: `* TODO title`.
/// Only a bullet carries one; a `#TODO` anywhere on the line is an ordinary tag.
pub(crate) fn written_state<'a>(
    config: &AgendaConfig,
    line: &'a str,
) -> Option<line::LeadWord<'a>> {
    line::lead_word(line).filter(|word| config.is_valid_state(word.name))
}

pub fn state_of(config: &AgendaConfig, line: &str) -> Option<String> {
    written_state(config, line).map(|word| word.name.to_string())
}

pub fn is_false(v: &bool) -> bool {
    !v
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Task {
    pub title: String,
    pub state: String,
    pub tags: Vec<String>,
    pub raw: String,
    pub body: String,
    pub id: String,
    pub parent: Option<String>,
    pub children: Vec<Task>,
    pub properties: IndexMap<String, String>,
    /// Not in `properties`: there every client would draw it as a chip and
    /// `--remove-properties` would wipe it.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub uid: Option<String>,
    #[serde(skip_serializing_if = "is_false", default)]
    pub _ancestor: bool,
}

impl Task {
    pub fn tags_populate(&mut self, config: &AgendaConfig) {
        self.state = state_of(config, &self.raw).unwrap_or_default();
        self.tags = line::tags(&self.raw)
            .into_iter()
            .map(|written| written.name.to_string())
            .collect();

        let mut props = IndexMap::new();
        for written in line::properties(&self.raw) {
            props.insert(written.key.to_string(), written.value.to_string());
        }
        self.uid = props.shift_remove(line::ID_PROPERTY);
        self.properties = props;
    }

    pub fn from_string(config: &AgendaConfig, line: &str, id: &str) -> Task {
        let mut t = Task {
            tags: vec![],
            state: "".to_string(),
            raw: line.to_string(),
            title: "".to_string(),
            body: String::new(),
            id: id.to_string(),
            parent: None,
            children: vec![],
            properties: IndexMap::new(),
            uid: None,
            _ancestor: false,
        };
        t.tags_populate(config);

        let mut annotations: Vec<std::ops::Range<usize>> = line::tags(line)
            .into_iter()
            .map(|tag| tag.range)
            .chain(line::properties(line).into_iter().map(|prop| prop.range))
            .chain(written_state(config, line).map(|word| word.range))
            .collect();
        annotations.sort_by_key(|range| range.start);
        let mut cleaned = String::new();
        let mut from = 0;
        for range in annotations {
            cleaned.push_str(&line[from..range.start]);
            from = range.end;
        }
        cleaned.push_str(&line[from..]);

        t.title = line::bullet_text(&cleaned).trim().to_string();
        t
    }
}

impl PartialEq for Task {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for Task {}

pub fn has_state(config: &AgendaConfig, line: &str) -> bool {
    written_state(config, line).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn test_config() -> AgendaConfig {
        AgendaConfig::new(PathBuf::from("."))
    }

    #[test]
    fn test_the_state_is_the_configured_word_after_the_marker() {
        let config = test_config();

        assert_eq!(state_of(&config, "- TODO a"), Some("TODO".to_string()));
        assert_eq!(
            state_of(&config, "\t* IN_PROGRESS a"),
            Some("IN_PROGRESS".to_string())
        );
        assert_eq!(state_of(&config, "- URGENT a"), None);
        assert_eq!(state_of(&config, "- todo a"), None);
        assert_eq!(state_of(&config, "- a TODO"), None);
        assert_eq!(state_of(&config, "TODO a"), None);
    }

    #[test]
    fn test_a_state_hashtag_is_an_ordinary_tag() {
        let config = test_config();

        assert_eq!(state_of(&config, "- a #TODO"), None);

        let task = Task::from_string(&config, "- DONE a #TODO", "f.md:1");
        assert_eq!(task.state, "DONE");
        assert_eq!(task.tags, vec!["TODO"]);
        assert_eq!(task.title, "a");
    }

    #[test]
    fn test_a_state_is_a_whole_word() {
        let config = test_config();

        let task = Task::from_string(&config, "- TODOLIST a", "f.md:1");
        assert_eq!(task.state, "");
        assert_eq!(task.title, "TODOLIST a");
    }

    #[test]
    fn test_a_second_uppercase_tag_is_still_a_tag() {
        let config = test_config();

        let task = Task::from_string(&config, "- TODO thing #URGENT", "f.md:1");

        assert_eq!(task.state, "TODO");
        assert_eq!(task.tags, vec!["URGENT"]);
    }

    #[test]
    fn test_a_custom_vocabulary_parses_its_own_states() {
        let mut config = test_config();
        config.states = vec!["OPEN".to_string(), "SHIPPED".to_string()];

        let task = Task::from_string(&config, "- OPEN thing #TODO", "f.md:1");

        assert_eq!(task.state, "OPEN");
        assert_eq!(task.tags, vec!["TODO"]);
    }

    #[test]
    fn test_task_from_string_basic() {
        let task = Task::from_string(&test_config(), "* TODO Buy milk @priority(1)", "test.md:1");
        assert_eq!(task.title, "Buy milk");
        assert_eq!(task.state, "TODO");
        assert_eq!(task.id, "test.md:1");
        assert!(task.tags.is_empty());
        assert_eq!(task.properties.get("priority"), Some(&"1".to_string()));
    }

    #[test]
    fn test_task_from_string_with_tags() {
        let task = Task::from_string(&test_config(), "* Fix bug #bug #high-priority", "test.md:2");
        assert_eq!(task.title, "Fix bug");
        assert!(task.state.is_empty());
        assert!(task.tags.contains(&"bug".to_string()));
        assert!(task.tags.contains(&"high-priority".to_string()));
    }

    #[test]
    fn test_task_from_string_strips_bullet() {
        let task = Task::from_string(&test_config(), "- Task with dash", "test.md:1");
        assert_eq!(task.title, "Task with dash");

        let task2 = Task::from_string(&test_config(), "+ Task with plus", "test.md:2");
        assert_eq!(task2.title, "Task with plus");
    }

    #[test]
    fn test_a_heading_is_never_a_task() {
        assert!(!has_state(&test_config(), "# TODO Heading"));
        assert!(!has_state(&test_config(), "## Heading #TODO"));
    }

    #[test]
    fn test_task_from_string_multiple_properties() {
        let task = Task::from_string(
            &test_config(),
            "* TODO Complex task @priority(2) @scheduled(2024-01-15)",
            "test.md:1",
        );
        assert_eq!(task.state, "TODO");
        assert_eq!(task.properties.get("priority"), Some(&"2".to_string()));
        assert_eq!(
            task.properties.get("scheduled"),
            Some(&"2024-01-15".to_string())
        );
    }

    #[test]
    fn test_uid_is_what_line_uid_reads_on_every_vault_line() {
        let config = test_config();
        let mut lines = 0;
        for scenario in std::fs::read_dir("test-vault").unwrap().flatten() {
            let Ok(files) = std::fs::read_dir(scenario.path()) else {
                continue;
            };
            for file in files.flatten() {
                let Ok(text) = std::fs::read_to_string(file.path()) else {
                    continue;
                };
                for line in text.lines() {
                    lines += 1;
                    assert_eq!(
                        Task::from_string(&config, line, "").uid.as_deref(),
                        line::uid(line),
                        "{line}"
                    );
                }
            }
        }
        assert!(lines > 100);
    }

    #[test]
    fn test_has_state() {
        let config = test_config();

        assert!(has_state(&config, "- TODO"));
        assert!(has_state(&config, "* DONE #something"));
        assert!(!has_state(&config, "- todo"));
        assert!(!has_state(&config, "- #TODO"));
        assert!(!has_state(&config, "- \\TODO escaped"));
    }

    #[test]
    fn test_task_id_equality() {
        let task1 = Task::from_string(&test_config(), "* test", "file.md:1");
        let task2 = Task::from_string(&test_config(), "* test", "file.md:1");
        let task3 = Task::from_string(&test_config(), "* test", "file.md:2");

        assert_eq!(task1, task2);
        assert_ne!(task1, task3);
    }
}
