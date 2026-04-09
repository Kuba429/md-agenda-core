use crate::config::AgendaConfig;
use crate::task::Task;
use rayon::prelude::*;

pub trait TaskRepository: Send + Sync {
    fn load_tasks(&self) -> Result<Vec<Task>, String>;
    fn save_tasks(&self, tasks: &[Task]) -> Result<(), String>;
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
}

impl TaskRepository for MarkdownTaskRepository {
    fn load_tasks(&self) -> Result<Vec<Task>, String> {
        use crate::fs_utils::file_lines_get_result;
        use crate::grep::tasks_grep;
        use crate::task::{task_get_from_lines, task_line_get, tasks_group_by_filename};
        use std::collections::HashSet;

        let mut exclude_set = HashSet::new();
        exclude_set.insert("DONE".to_string());
        exclude_set.insert("CANCELLED".to_string());

        let rg_result = tasks_grep(&self.config, Some(&exclude_set)).map_err(|e| e.to_string())?;

        let task_ids: HashSet<String> = rg_result
            .lines()
            .filter_map(|line| {
                let mut parts = line.splitn(3, ':');
                let filename = parts.next()?;
                let line_nr = parts.next()?;
                Some(format!("{}:{}", filename, line_nr))
            })
            .collect();

        let grouped = tasks_group_by_filename(&task_ids);

        let mut filenames: Vec<_> = grouped.keys().cloned().collect();
        filenames.sort();

        let mut indexed_tasks: Vec<(usize, Task)> = filenames
            .par_iter()
            .enumerate()
            .filter_map(|(idx, filename)| {
                let tasks = grouped.get(filename)?;
                let lines = match file_lines_get_result(filename) {
                    Ok(l) => l,
                    Err(_) => return None,
                };

                let mut sorted_tasks: Vec<String> =
                    tasks.iter().map(|s| (*s).to_string()).collect();
                sorted_tasks.sort_by_key(|id| task_line_get(id));

                let parsed_tasks: Vec<Task> = sorted_tasks
                    .iter()
                    .filter_map(|t_id| task_get_from_lines(t_id, &lines, &task_ids))
                    .collect();

                if parsed_tasks.is_empty() {
                    None
                } else {
                    Some((idx, parsed_tasks))
                }
            })
            .collect::<Vec<_>>()
            .into_iter()
            .flat_map(|(idx, tasks)| tasks.into_iter().map(move |t| (idx, t)))
            .collect();

        indexed_tasks.sort_by_key(|(idx, _)| *idx);

        let res: Vec<Task> = indexed_tasks.into_iter().map(|(_, t)| t).collect();

        Ok(res)
    }

    fn save_tasks(&self, _tasks: &[Task]) -> Result<(), String> {
        Ok(())
    }
}
