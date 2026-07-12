use crate::config::AgendaConfig;
use crate::query::GrepStrategy;
use crate::task::{
    compute_parent, parse_task_body, task_get_from_lines, task_line_get, tasks_group_by_filename,
    Task,
};
use rayon::prelude::*;
use std::collections::HashSet;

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

    pub fn load_all_tasks(&self, include_body: bool) -> Result<Vec<Task>, String> {
        use crate::grep::tasks_grep;

        let excluded: HashSet<String> = HashSet::new();
        let rg_result = tasks_grep(&self.config, Some(&excluded)).map_err(|e| e.to_string())?;
        self.parse_task_ids(rg_result, include_body)
    }

    pub fn load_tasks_for_query(
        &self,
        strategy: &GrepStrategy,
        include_body: bool,
    ) -> Result<Vec<Task>, String> {
        use crate::grep::{tasks_grep, tasks_grep_include, tasks_grep_multi_tag, tasks_grep_property, tasks_grep_regex, tasks_grep_tag};
        use crate::query::strategy_regex;

        let rg_result = match strategy {
            GrepStrategy::All => {
                let excluded: HashSet<String> = HashSet::new();
                tasks_grep(&self.config, Some(&excluded)).map_err(|e| e.to_string())?
            }
            GrepStrategy::Tag { tag } => {
                tasks_grep_tag(&self.config, tag, None).map_err(|e| e.to_string())?
            }
            GrepStrategy::MultiTag { tags } => {
                tasks_grep_multi_tag(&self.config, tags, None).map_err(|e| e.to_string())?
            }
            GrepStrategy::IncludeState { states } => {
                tasks_grep_include(&self.config, states).map_err(|e| e.to_string())?
            }
            GrepStrategy::ExcludeState { exclude } => {
                tasks_grep(&self.config, Some(exclude)).map_err(|e| e.to_string())?
            }
            GrepStrategy::Property { property } => {
                tasks_grep_property(&self.config, property).map_err(|e| e.to_string())?
            }
            GrepStrategy::Union { .. } => {
                tasks_grep_regex(&self.config, &strategy_regex(strategy)).map_err(|e| e.to_string())?
            }
        };

        self.parse_task_ids(rg_result, include_body)
    }

    fn parse_task_ids(&self, rg_result: String, include_body: bool) -> Result<Vec<Task>, String> {
        use crate::fs_utils::file_lines_get_result;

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

        let vault_dir = self.config.vault_dir.clone();

        let mut filenames: Vec<_> = grouped.keys().cloned().collect();
        filenames.sort();

        let mut indexed_tasks: Vec<(usize, Task)> = filenames
            .par_iter()
            .enumerate()
            .filter_map(|(idx, filename)| {
                let tasks = grouped.get(filename)?;
                let full_path = vault_dir.join(filename);
                let lines = match file_lines_get_result(full_path.to_string_lossy().as_ref()) {
                    Ok(l) => l,
                    Err(_) => return None,
                };

                let mut sorted_tasks: Vec<String> =
                    tasks.iter().map(|s| (*s).to_string()).collect();
                sorted_tasks.sort_by_key(|id| task_line_get(id));

                let parsed_tasks: Vec<Task> = sorted_tasks
                    .iter()
                    .filter_map(|t_id| {
                        let mut task = task_get_from_lines(t_id, &lines, &task_ids)?;
                        task.parent = compute_parent(t_id, &lines);
                        if include_body {
                            task.body = parse_task_body(t_id, &lines);
                        }
                        Some(task)
                    })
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
}

impl TaskRepository for MarkdownTaskRepository {
    fn load_tasks(&self) -> Result<Vec<Task>, String> {
        self.load_all_tasks(false)
    }

    fn save_tasks(&self, _tasks: &[Task]) -> Result<(), String> {
        Ok(())
    }
}
