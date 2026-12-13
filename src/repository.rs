use crate::config::AgendaConfig;
use crate::grep::{TaskAddress, tasks_grep};
use crate::outline::Outline;
use crate::query::GrepStrategy;
use crate::task::{Task, body_in, parent_task_line, task_get_from_lines};
use indexmap::IndexMap;
use rayon::prelude::*;

/// Unused today, kept on purpose: LOG.md, *Deep modules* (a non-Markdown backend).
#[allow(dead_code)]
pub trait TaskRepository: Send + Sync {
    fn load_tasks(&self) -> Result<Vec<Task>, String>;
}

pub struct MarkdownTaskRepository<'a> {
    config: &'a AgendaConfig,
}

impl<'a> MarkdownTaskRepository<'a> {
    pub fn new(config: &'a AgendaConfig) -> Self {
        MarkdownTaskRepository { config }
    }

    #[cfg(test)]
    pub fn load_all_tasks(&self, include_body: bool) -> Result<Vec<Task>, String> {
        self.load_tasks_for_query(&GrepStrategy::All, include_body)
    }

    pub fn load_tasks_for_query(
        &self,
        strategy: &GrepStrategy,
        include_body: bool,
    ) -> Result<Vec<Task>, String> {
        let addresses = tasks_grep(self.config, &strategy.lines(&self.config.states))
            .map_err(|e| e.to_string())?;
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
                let outline = Outline::of(&lines);

                line_numbers
                    .iter()
                    .filter_map(|&line| {
                        let address = TaskAddress {
                            file: filename.clone(),
                            line,
                        };
                        let mut task = task_get_from_lines(self.config, &address, &lines)?;
                        let index = address.index();
                        task.parent = parent_task_line(self.config, &outline, &lines, index)
                            .map(|parent| format!("{}:{}", filename, parent + 1));
                        if include_body {
                            task.body = body_in(&outline, &lines, index);
                        }
                        Some(task)
                    })
                    .collect()
            })
            .collect();

        per_file.into_iter().flatten().collect()
    }
}

impl TaskRepository for MarkdownTaskRepository<'_> {
    fn load_tasks(&self) -> Result<Vec<Task>, String> {
        self.load_tasks_for_query(&GrepStrategy::All, false)
    }
}
