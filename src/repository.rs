use crate::config::AgendaConfig;
use crate::grep::{TaskAddress, tasks_grep};
use crate::query::GrepStrategy;
use crate::task::{Task, compute_parent, parse_task_body, task_get_from_lines};
use indexmap::IndexMap;
use rayon::prelude::*;

pub trait TaskRepository: Send + Sync {
    fn load_tasks(&self) -> Result<Vec<Task>, String>;
}

pub struct MarkdownTaskRepository {
    config: AgendaConfig,
}

impl MarkdownTaskRepository {
    pub fn new(config: AgendaConfig) -> Self {
        MarkdownTaskRepository { config }
    }

    pub fn config(&self) -> &AgendaConfig {
        &self.config
    }

    pub fn load_all_tasks(&self, include_body: bool) -> Result<Vec<Task>, String> {
        self.load_tasks_for_query(&GrepStrategy::All, include_body)
    }

    pub fn load_tasks_for_query(
        &self,
        strategy: &GrepStrategy,
        include_body: bool,
    ) -> Result<Vec<Task>, String> {
        let addresses = tasks_grep(&self.config, strategy).map_err(|e| e.to_string())?;
        Ok(self.parse(addresses, include_body))
    }

    /// The tasks at these addresses, in vault order: files sorted by name, lines
    /// top to bottom.
    fn parse(&self, addresses: Vec<TaskAddress>, include_body: bool) -> Vec<Task> {
        let mut by_file: IndexMap<String, Vec<usize>> = IndexMap::new();
        for address in &addresses {
            by_file
                .entry(address.file.clone())
                .or_default()
                .push(address.line);
        }
        by_file.sort_keys();

        let source = &self.config.source;

        let files: Vec<(String, Vec<usize>)> = by_file.into_iter().collect();

        let per_file: Vec<Vec<Task>> = files
            .par_iter()
            .map(|(filename, lines_matched)| {
                let Some(lines) = source.read_lines(filename) else {
                    return Vec::new();
                };

                let mut line_numbers = lines_matched.clone();
                line_numbers.sort_unstable();
                line_numbers.dedup();

                line_numbers
                    .iter()
                    .filter_map(|line_nr| {
                        let id = format!("{}:{}", filename, line_nr);
                        let mut task = task_get_from_lines(&self.config, &id, &lines)?;
                        task.parent = compute_parent(&self.config, &id, &lines);
                        if include_body {
                            task.body = parse_task_body(&id, &lines);
                        }
                        Some(task)
                    })
                    .collect()
            })
            .collect();

        per_file.into_iter().flatten().collect()
    }
}

impl TaskRepository for MarkdownTaskRepository {
    fn load_tasks(&self) -> Result<Vec<Task>, String> {
        self.load_all_tasks(false)
    }
}

/// The task wearing this durable id, resolved like `get --task-id` once found.
///
/// A whole-vault scan, deliberately: a `@id(...)` can be anywhere, and the point
/// of asking by id rather than by address is that the caller does *not* know
/// where the task is any more.
pub fn task_address_by_uid(config: &AgendaConfig, wanted: &str) -> Option<String> {
    MarkdownTaskRepository::new(config.clone())
        .load_all_tasks(false)
        .unwrap_or_default()
        .into_iter()
        .find(|task| task.uid.as_deref() == Some(wanted))
        .map(|task| task.id)
}
