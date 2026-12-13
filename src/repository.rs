//! Every read of tasks: the listing a query loads, and one task, its tree, its
//! children and its parent, all over the file's `Outline`. Writes are
//! `task_edit.rs`; the order is `sort.rs`.

use crate::config::AgendaConfig;
use crate::grep::{TaskAddress, tasks_grep};
use crate::index::task_wearing;
use crate::line;
use crate::outline::Outline;
use crate::outlined_file::OutlinedFile;
use crate::query::GrepStrategy;
use crate::task::{Task, has_state};
use indexmap::{IndexMap, IndexSet};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};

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

    /// The task at an address with its whole subtree; `None` when the line is
    /// not a task.
    pub fn task(&self, address: &TaskAddress) -> Option<Task> {
        task_at(self.config, address)
    }

    /// The first task in vault order wearing `@id(uid)`, with its subtree.
    pub fn task_by_uid(&self, uid: &str) -> Option<Task> {
        task_wearing(self.config, uid).map(|address| self.tree(&address))
    }

    /// The line at an address read as a task with its subtree, whatever it is —
    /// an empty task when the file has no such line.
    pub fn tree(&self, address: &TaskAddress) -> Task {
        resolve_task_tree(self.config, address)
    }

    /// The tasks whose nearest task above is this one, without their subtrees.
    pub fn children(&self, parent: &TaskAddress) -> Vec<Task> {
        task_get_direct_children(self.config, parent)
    }

    /// The nearest task above this one, with its subtree.
    pub fn parent(&self, child: &TaskAddress) -> Option<Task> {
        task_parent_get(self.config, child)
    }

    /// Each task as its whole subtree, dropping those under another one.
    pub fn trees(&self, tasks: Vec<Task>) -> Vec<Task> {
        tasks_resolve_trees(self.config, tasks)
    }

    /// The tasks under the ancestors that hold them, as a forest.
    pub fn with_ancestors(&self, tasks: Vec<Task>) -> Vec<Task> {
        tasks_attach_ancestors(self.config, tasks)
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

fn task_at(config: &AgendaConfig, address: &TaskAddress) -> Option<Task> {
    let (file, index) = load_at(config, address).ok()?;
    let line = file.line(index);
    let is_bullet = file.outline().is_bullet(index);
    if !is_bullet || !has_state(config, line) {
        return None;
    }
    Some(resolve_task_tree(config, address))
}

impl OutlinedFile {
    /// The 0-based line an address names, when the file has it.
    fn index_of(&self, address: &TaskAddress) -> Option<usize> {
        Some(address.index()).filter(|&index| index < self.lines().len())
    }

    fn address(&self, index: usize) -> String {
        format!("{}:{}", self.filename(), index + 1)
    }

    /// The task on line `index` with its body and parent, no children.
    fn task(&self, config: &AgendaConfig, index: usize) -> Task {
        let mut task = Task::from_string(config, self.line(index), &self.address(index));
        task.body = body_in(self.outline(), self.lines(), index);
        task.parent = parent_task_line(config, self.outline(), self.lines(), index)
            .map(|parent| self.address(parent));
        task
    }

    /// The task on line `index` with its whole subtree.
    fn tree(&self, config: &AgendaConfig, index: usize) -> Task {
        let mut task = self.task(config, index);
        task.children = child_task_lines(config, self.outline(), self.lines(), index)
            .into_iter()
            .map(|child| self.tree(config, child))
            .collect();
        task
    }

    fn has_matched_ancestor(&self, index: usize, matched: &HashSet<&str>) -> bool {
        self.outline()
            .ancestors(index)
            .any(|at| matched.contains(self.address(at).as_str()))
    }
}

/// The files one answer has read, each read once.
struct OutlinedFiles<'a> {
    config: &'a AgendaConfig,
    read: HashMap<String, Option<OutlinedFile>>,
}

impl<'a> OutlinedFiles<'a> {
    fn new(config: &'a AgendaConfig) -> Self {
        OutlinedFiles {
            config,
            read: HashMap::new(),
        }
    }

    fn of(&mut self, address: &TaskAddress) -> Option<&OutlinedFile> {
        let config = self.config;
        self.read
            .entry(address.file.clone())
            .or_insert_with_key(|filename| OutlinedFile::read(&config.source, filename))
            .as_ref()
    }
}

fn compute_parent(
    config: &AgendaConfig,
    address: &TaskAddress,
    file: &OutlinedFile,
) -> Option<TaskAddress> {
    let index = file.index_of(address)?;
    let parent = parent_task_line(config, file.outline(), file.lines(), index)?;
    Some(TaskAddress {
        file: address.file.clone(),
        line: parent + 1,
    })
}

/// The nearest task above the bullet at `index` — the bullets between are
/// plain ones a task may sit under.
fn parent_task_line(
    config: &AgendaConfig,
    outline: &Outline,
    lines: &[String],
    index: usize,
) -> Option<usize> {
    if !outline.is_bullet(index) {
        return None;
    }
    outline
        .ancestors(index)
        .find(|&at| has_state(config, &lines[at]))
}

fn task_parent_get(config: &AgendaConfig, child: &TaskAddress) -> Option<Task> {
    let (file, _) = load_at(config, child).ok()?;
    let parent = compute_parent(config, child, &file)?;
    Some(resolve_task_tree(config, &parent))
}

#[cfg(test)]
fn parse_task_body(task_id: &str, file_lines: &[String]) -> String {
    let line_nr = TaskAddress::parse(task_id).map_or(0, |address| address.line);
    if line_nr == 0 || line_nr > file_lines.len() {
        return String::new();
    }
    let file = OutlinedFile::from_lines("", file_lines.to_vec());
    body_in(file.outline(), file.lines(), line_nr - 1)
}

/// The subtree under line `index`, dedented: `Outline::end` is the one
/// definition of where it stops, read by this and by the `--body` write alike.
fn body_in(outline: &Outline, lines: &[String], index: usize) -> String {
    let end = outline.end(index);
    dedent_lines(&lines[index + 1..end], &outline.code()[index + 1..end])
}

/// Blank lines and flush-left code must not drag the dedent down to zero; with no prose
/// line to measure (a bullet that opens a fence), the code lines are measured instead.
pub(crate) fn dedent_lines(raw_lines: &[String], code: &[bool]) -> String {
    if raw_lines.is_empty() {
        return String::new();
    }

    let indent_of = |only_prose: bool| {
        raw_lines
            .iter()
            .zip(code)
            .filter(|(line, is_code)| !(line.trim().is_empty() || only_prose && **is_code))
            .map(|(line, _)| line::indent(line))
            .min()
    };
    let min_indent = indent_of(true).or_else(|| indent_of(false)).unwrap_or(0);

    raw_lines
        .iter()
        .map(|line| {
            if line.trim().is_empty() {
                String::new()
            } else {
                line::strip_indent(line, min_indent).to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn resolve_task_tree(config: &AgendaConfig, address: &TaskAddress) -> Task {
    let file = OutlinedFile::read(&config.source, &address.file);
    match file
        .as_ref()
        .and_then(|file| Some((file, file.index_of(address)?)))
    {
        Some((file, index)) => file.tree(config, index),
        None => Task::from_string(config, "", &address.to_string()),
    }
}

fn task_get_direct_children(config: &AgendaConfig, parent_id: &TaskAddress) -> Vec<Task> {
    let Ok((file, parent)) = load_at(config, parent_id) else {
        return vec![];
    };

    child_task_lines(config, file.outline(), file.lines(), parent)
        .into_iter()
        .map(|line_idx| {
            let child_id = format!("{}:{}", file.filename(), line_idx + 1);
            let mut child = Task::from_string(config, file.line(line_idx), &child_id);
            child.parent = Some(parent_id.to_string());
            child
        })
        .collect()
}

/// Expands each task into its full subtree, leaving a forest of unique roots: a
/// task under another matched task is in that one's subtree already, so it is
/// skipped before any tree is built. Each file is read once.
fn tasks_resolve_trees(config: &AgendaConfig, tasks: Vec<Task>) -> Vec<Task> {
    let matched: HashSet<&str> = tasks.iter().map(|task| task.id.as_str()).collect();
    let mut files = OutlinedFiles::new(config);
    let mut roots = Vec::new();
    for task in &tasks {
        let address = TaskAddress::parse(&task.id).ok();
        let found = address.as_ref().and_then(|address| {
            let file = files.of(address)?;
            Some((file, file.index_of(address)?))
        });
        match found {
            Some((file, index)) if file.has_matched_ancestor(index, &matched) => {}
            Some((file, index)) => roots.push(file.tree(config, index)),
            None => roots.push(Task::from_string(config, "", &task.id)),
        }
    }
    roots
}

/// Rebuilds the ancestor chain above the matched tasks: loads every missing
/// parent up to the roots, marked `_ancestor`, and answers the forest in the
/// order of the matches — a root stands where its first match stands, and
/// siblings likewise. A matched task keeps the subtree `--include-children`
/// resolved for it.
fn tasks_attach_ancestors(config: &AgendaConfig, tasks: Vec<Task>) -> Vec<Task> {
    let mut by_id: IndexMap<String, Task> = tasks
        .into_iter()
        .map(|task| (task.id.clone(), task))
        .collect();
    let matched: Vec<String> = by_id.keys().cloned().collect();

    let mut files = OutlinedFiles::new(config);
    let mut first_seen: IndexSet<String> = IndexSet::new();
    for id in matched {
        let mut at = id;
        while first_seen.insert(at.clone()) {
            let Some(parent_id) = by_id[&at].parent.clone() else {
                break;
            };
            if !by_id.contains_key(&parent_id) {
                let loaded = TaskAddress::parse(&parent_id).ok().and_then(|address| {
                    let file = files.of(&address)?;
                    Some(file.task(config, file.index_of(&address)?))
                });
                let Some(mut parent) = loaded else {
                    break;
                };
                parent._ancestor = true;
                by_id.insert(parent_id.clone(), parent);
            }
            at = parent_id;
        }
    }

    let mut children_of: HashMap<String, Vec<Task>> = HashMap::new();
    let mut roots: Vec<Task> = Vec::new();
    for id in &first_seen {
        let Some(task) = by_id.swap_remove(id) else {
            continue;
        };
        match task
            .parent
            .as_ref()
            .filter(|parent| first_seen.contains(*parent))
        {
            Some(parent) => children_of.entry(parent.clone()).or_default().push(task),
            None => roots.push(task),
        }
    }

    for root in &mut roots {
        attach_children(root, &mut children_of);
    }
    roots
}

fn attach_children(task: &mut Task, children_of: &mut HashMap<String, Vec<Task>>) {
    let Some(mut children) = children_of.remove(&task.id) else {
        return;
    };
    for child in &mut children {
        attach_children(child, children_of);
    }
    task.children.extend(children);
}

/// The file an address names and the 0-based line it points at.
pub(crate) fn load_at(
    config: &AgendaConfig,
    address: &TaskAddress,
) -> Result<(OutlinedFile, usize), String> {
    let file = OutlinedFile::load(&config.source, &address.file);
    match file.index_of(address) {
        Some(index) => Ok((file, index)),
        None => Err(format!("Invalid task ID: {}", address)),
    }
}

/// The 0-based lines of the tasks whose nearest task above is the one at
/// `parent_line_nr` (1-based) — under plain bullets in between, too.
#[cfg(test)]
fn scan_direct_child_lines(
    config: &AgendaConfig,
    lines: &[String],
    parent_line_nr: usize,
) -> Vec<usize> {
    let file = OutlinedFile::from_lines("", lines.to_vec());
    child_task_lines(config, file.outline(), lines, parent_line_nr - 1)
}

fn child_task_lines(
    config: &AgendaConfig,
    outline: &Outline,
    lines: &[String],
    parent: usize,
) -> Vec<usize> {
    (parent + 1..outline.end(parent))
        .filter(|&i| {
            has_state(config, &lines[i])
                && parent_task_line(config, outline, lines, i) == Some(parent)
        })
        .collect()
}

fn task_get_from_lines(
    config: &AgendaConfig,
    address: &TaskAddress,
    file_lines: &[String],
) -> Option<Task> {
    let line = file_lines.get(address.index())?;
    Some(Task::from_string(config, line, &address.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn test_config() -> AgendaConfig {
        AgendaConfig::new(PathBuf::from("."))
    }

    #[test]
    fn test_subtask_insert_index_counts_a_tab_as_indent() {
        let lines: Vec<String> = ["- p", "\t- a", "\t- b", "- q"]
            .iter()
            .map(|l| l.to_string())
            .collect();
        assert_eq!(
            OutlinedFile::from_lines("f.md", lines.clone())
                .outline()
                .end(0),
            3
        );
    }

    #[test]
    fn test_dedent_lines_removes_columns_not_bytes() {
        let raw: Vec<String> = ["\t\ta", "\t\t\tb", "    c"]
            .iter()
            .map(|l| l.to_string())
            .collect();
        let code = vec![false; raw.len()];
        assert_eq!(dedent_lines(&raw, &code), "a\n\tb\nc");
    }

    #[test]
    fn test_parse_task_body_single_child() {
        let lines = vec![
            "- TODO Parent".to_string(),
            "  - DONE Child".to_string(),
            "- TODO Sibling".to_string(),
        ];
        let body = parse_task_body("test.md:1", &lines);
        assert_eq!(body, "- DONE Child");
    }

    #[test]
    fn test_parse_task_body_multiline_body() {
        let lines = vec![
            "- TODO Parent".to_string(),
            "  - DONE Child".to_string(),
            "  Some note text".to_string(),
            "  > A quote".to_string(),
            "- TODO Sibling".to_string(),
        ];
        let body = parse_task_body("test.md:1", &lines);
        assert_eq!(body, "- DONE Child\nSome note text\n> A quote");
    }

    #[test]
    fn test_parse_task_body_stops_at_same_indent() {
        let lines = vec![
            "- TODO Parent".to_string(),
            "  - DONE Child".to_string(),
            "- TODO Sibling".to_string(),
        ];
        let body = parse_task_body("test.md:1", &lines);
        assert_eq!(body, "- DONE Child");
    }

    #[test]
    fn test_parse_task_body_stops_at_less_indent() {
        let lines = vec![
            "  - TODO Indented parent".to_string(),
            "    - DONE Child".to_string(),
            "- TODO Root task".to_string(),
        ];
        let body = parse_task_body("test.md:1", &lines);
        assert_eq!(body, "- DONE Child");
    }

    #[test]
    fn test_parse_task_body_no_body() {
        let lines = vec!["- TODO Parent".to_string(), "- TODO Sibling".to_string()];
        let body = parse_task_body("test.md:1", &lines);
        assert_eq!(body, "");
    }

    #[test]
    fn test_parse_task_body_end_of_file() {
        let lines = vec!["- TODO Parent".to_string(), "  - DONE Child".to_string()];
        let body = parse_task_body("test.md:1", &lines);
        assert_eq!(body, "- DONE Child");
    }

    #[test]
    fn test_parse_task_body_preserves_nested_indent() {
        let lines = vec![
            "- TODO Parent".to_string(),
            "  - DONE Child".to_string(),
            "    - TODO Grandchild".to_string(),
            "- TODO Sibling".to_string(),
        ];
        let body = parse_task_body("test.md:1", &lines);
        assert_eq!(body, "- DONE Child\n  - TODO Grandchild");
    }

    #[test]
    fn test_parse_task_body_indented_task() {
        let lines = vec![
            "  - TODO Parent".to_string(),
            "    - DONE Child".to_string(),
            "    Some note".to_string(),
            "- TODO Root".to_string(),
        ];
        let body = parse_task_body("test.md:1", &lines);
        assert_eq!(body, "- DONE Child\nSome note");
    }

    fn lines_of(text: &str) -> Vec<String> {
        text.split('\n').map(str::to_string).collect()
    }

    #[test]
    fn test_scan_direct_children_steps_over_blank_lines() {
        let lines =
            lines_of("- TODO parent\n  - TODO a\n\n  - TODO b\n\n\n  - TODO c\n- TODO sibling");
        assert_eq!(
            scan_direct_child_lines(&test_config(), &lines, 1),
            vec![1, 3, 6]
        );
    }

    #[test]
    fn test_scan_direct_children_steps_over_a_blank_line_inside_a_child() {
        let lines =
            lines_of("- TODO parent\n  - TODO a\n    - TODO a1\n\n    - TODO a2\n  - TODO b");
        assert_eq!(
            scan_direct_child_lines(&test_config(), &lines, 1),
            vec![1, 5]
        );
        assert_eq!(
            scan_direct_child_lines(&test_config(), &lines, 2),
            vec![2, 4]
        );
    }

    #[test]
    fn test_scan_direct_children_steps_over_code_blocks() {
        let lines = lines_of(
            "- TODO parent\n  - TODO a\n    - ```\n\n- TODO flush left code\n# comment\n      ```\n  - TODO b\n  ```\n  - TODO fake\n  ```\n  - TODO c",
        );
        assert_eq!(
            scan_direct_child_lines(&test_config(), &lines, 1),
            vec![1, 7, 11]
        );
        assert_eq!(
            scan_direct_child_lines(&test_config(), &lines, 2),
            Vec::<usize>::new()
        );
    }

    #[test]
    fn test_compute_parent_steps_over_code_that_looks_like_a_heading() {
        let lines = lines_of(
            "- TODO parent\n  ```\n# not a heading\n- TODO not a task\n  ```\n  - TODO child",
        );
        assert_eq!(
            compute_parent(
                &test_config(),
                &crate::test_support::at("f.md:6"),
                &OutlinedFile::from_lines("f.md", lines.clone())
            ),
            Some(crate::test_support::at("f.md:1"))
        );
    }

    #[test]
    fn test_compute_parent_of_a_line_inside_code_is_none() {
        let lines = lines_of("- TODO parent\n  ```\n  - TODO example\n  ```");
        assert_eq!(
            compute_parent(
                &test_config(),
                &crate::test_support::at("f.md:3"),
                &OutlinedFile::from_lines("f.md", lines.clone())
            ),
            None
        );
    }

    #[test]
    fn test_body_end_includes_code_whatever_its_indent() {
        let lines =
            lines_of("- TODO task\n  ```\nflush left\n\n  ```\n  - TODO child\n- TODO next");
        assert_eq!(
            OutlinedFile::from_lines("f.md", lines.clone())
                .outline()
                .end(0),
            6
        );
    }

    #[test]
    fn test_parse_task_body_keeps_a_code_block_with_blank_lines() {
        let lines = lines_of(
            "- TODO task\n  - ```ts\n    const a = 1;\n\n    ```\n  - TODO child\n- TODO next",
        );
        assert_eq!(
            parse_task_body("f.md:1", &lines),
            "- ```ts\n  const a = 1;\n\n  ```\n- TODO child"
        );
    }

    #[test]
    fn test_parse_task_body_dedent_ignores_flush_left_code() {
        let lines =
            lines_of("- TODO task\n    ```\nflush left\n      deeper\n    ```\n    - TODO child");
        assert_eq!(
            parse_task_body("f.md:1", &lines),
            "```\nflush left\n  deeper\n```\n- TODO child"
        );
    }

    #[test]
    fn test_subtask_insert_index_skips_code() {
        let lines = lines_of(
            "- TODO parent\n  - TODO child\n    ```\n# comment\n- bullet\n    ```\n- TODO sibling",
        );
        assert_eq!(
            OutlinedFile::from_lines("f.md", lines.clone())
                .outline()
                .end(0),
            6
        );
    }
}
