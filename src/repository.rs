use crate::config::AgendaConfig;
use crate::task::Task;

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
        use crate::fs_utils::file_lines_get;
        use crate::grep::tasks_grep;
        use crate::task::{
            task_filename_get, task_get_from_lines, task_line_get, tasks_group_by_filename,
        };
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

        let mut res: Vec<Task> = vec![];

        let mut filenames: Vec<_> = grouped.keys().cloned().collect();
        filenames.sort();

        for filename in filenames {
            let tasks = &grouped[&filename];
            let lines = file_lines_get(&filename);

            let mut sorted_tasks = tasks.clone();
            sorted_tasks.sort_by_key(|id| task_line_get(id));

            for t_id in sorted_tasks {
                let t = task_get_from_lines(t_id, &lines, &task_ids);
                if let Some(task) = t {
                    res.push(task);
                }
            }
        }

        Ok(res)
    }

    fn save_tasks(&self, _tasks: &[Task]) -> Result<(), String> {
        Ok(())
    }
}
