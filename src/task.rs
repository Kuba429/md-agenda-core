use crate::code_block::code_lines;
use crate::config::AgendaConfig;
use crate::fs_utils::{file_line_insert, file_lines_get, file_lines_write};
use crate::grep::{TaskAddress, tasks_grep};
use crate::query::GrepStrategy;
use crate::repository::TaskRepository;
use indexmap::IndexMap;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

pub static TAG_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"#(\w|-)+").unwrap());
pub static HEADING_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(?m)\s*#+\s").unwrap());
pub static IS_ONLY_META_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?m)^\s*((@\w+\(.*\)|#\w+)\s*)+$").unwrap());
pub static PROP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"@(\w+)\(([^)]*)\)").unwrap());

/// The state tag on a line, if it has one — the first tag the vault's
/// vocabulary recognises.
///
/// `config.states` is the vocabulary (see `config.rs`) and this is the only
/// thing that decides. It used to be "every letter is uppercase", which is a
/// different question with different answers: `#TODOLIST` counted as a state,
/// and on a line carrying more than one uppercase tag the *last* one won — so
/// `- thing #TODO #URGENT` reported its state as `URGENT` and lost the `TODO`
/// from its tags as well.
pub fn state_tag(config: &AgendaConfig, line: &str) -> Option<String> {
    TAG_RE
        .find_iter(line)
        .map(|m| m.as_str()[1..].to_string())
        .find(|tag| config.is_valid_state(tag))
}

pub fn is_false(v: &bool) -> bool {
    !v
}

/// The property a task's durable identity is written as, `@id(...)`.
///
/// A task's address is `path:line`, which changes the moment a line is inserted
/// above it — fine for reaching a task *now*, useless for saying that this task
/// and that one are the same task in two versions of a file. This is the second
/// thing, written into the line so it survives every edit, every reorder and a
/// move between files, and it is written **only** by `agenda-core index`.
pub const ID_PROPERTY: &str = "id";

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
    /// The task's durable identity, when it has been indexed. Hoisted out of
    /// `properties` rather than left in it: as a property it would render as a
    /// chip in every client, need hiding in each of them separately, and be
    /// wiped by `--remove-properties`. As a field it is invisible by default and
    /// nothing has to remember it exists.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub uid: Option<String>,
    #[serde(skip_serializing_if = "is_false", default)]
    pub _ancestor: bool,
}

impl Task {
    pub fn tags_populate(&mut self, config: &AgendaConfig) {
        let mut state_taken = false;
        TAG_RE.find_iter(&self.raw).for_each(|i| {
            let tag = (i.as_str())[1..].to_string();
            // The *first* recognised state is the line's state. A second one is
            // an ordinary tag: a line cannot be in two states, and silently
            // letting the last one win is what made `#TODO #URGENT` an URGENT
            // task with no TODO anywhere.
            if !state_taken && config.is_valid_state(&tag) {
                state_taken = true;
                self.state = tag;
            } else {
                self.tags.push(tag);
            }
        });

        let mut props = IndexMap::new();
        PROP_RE.find_iter(&self.raw).for_each(|m| {
            if let Some(captures) = PROP_RE.captures(m.as_str()) {
                let key = captures
                    .get(1)
                    .map(|c| c.as_str().to_string())
                    .unwrap_or_default();
                let value = captures
                    .get(2)
                    .map(|c| c.as_str().to_string())
                    .unwrap_or_default();
                props.insert(key, value);
            }
        });
        self.uid = props.shift_remove(ID_PROPERTY);
        self.properties = props;
    }

    pub fn from_string(config: &AgendaConfig, line: &str, id: &str) -> Task {
        let line = line_strip(line);
        let mut t = Task {
            tags: vec![],
            state: "".to_string(),
            raw: line.clone(),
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

        let mut cleaned = TAG_RE.replace_all(&line, "").to_string();
        cleaned = PROP_RE.replace_all(&cleaned, "").to_string();

        let mut title = cleaned.trim_start().to_string();
        if let Some(stripped) = title
            .strip_prefix("* ")
            .or_else(|| title.strip_prefix("- "))
            .or_else(|| title.strip_prefix("+ "))
        {
            title = stripped.to_string();
        }

        t.title = title.trim().to_string();
        t
    }
}

impl PartialEq for Task {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for Task {}

pub fn line_strip(line: &str) -> String {
    HEADING_RE.replace(line, "").to_string()
}

/// Whether the line carries a state the vault recognises — whether it is a task.
pub fn has_state(config: &AgendaConfig, line: &str) -> bool {
    state_tag(config, line).is_some()
}

pub fn is_only_meta(config: &AgendaConfig, line: &str) -> bool {
    if has_state(config, line) {
        return false;
    }
    IS_ONLY_META_RE.is_match(line)
}

pub fn task_get_by_id(config: &AgendaConfig, task_id: &str) -> Task {
    resolve_task_tree(config, task_id)
}

pub fn task_get_flat(config: &AgendaConfig, task_id: &str) -> Option<Task> {
    let file = TaskFileRef::load(config, task_id).ok()?;
    let mut task = Task::from_string(config, file.task_line(), task_id);
    task.body = parse_task_body(task_id, &file.lines);
    task.parent = compute_parent(config, task_id, &file.lines);
    Some(task)
}

pub fn compute_parent(
    config: &AgendaConfig,
    task_id: &str,
    file_lines: &[String],
) -> Option<String> {
    let filename = task_filename_get(task_id);
    let line_nr = task_line_get(task_id);
    if line_nr == 0 || line_nr > file_lines.len() {
        return None;
    }

    let current_line = &file_lines[line_nr - 1];
    let code = code_lines(file_lines);
    if code[line_nr - 1] || !is_line_bullet(current_line) {
        return None;
    }

    let current_indent = compute_line_indent(current_line);
    let mut search_indent = current_indent;

    for i in (0..(line_nr - 1)).rev() {
        if code[i] {
            continue;
        }
        let line = &file_lines[i];

        if is_line_heading(line) {
            break;
        }

        if !is_line_bullet(line) {
            continue;
        }

        let indent = compute_line_indent(line);

        if indent < search_indent {
            if has_state(config, line) {
                return Some(format!("{}:{}", filename, i + 1));
            } else {
                search_indent = indent;
                continue;
            }
        }
    }

    None
}

pub fn task_parent_get(config: &AgendaConfig, child_id: &str) -> Option<Task> {
    let file = TaskFileRef::load(config, child_id).ok()?;
    let parent_id = compute_parent(config, child_id, &file.lines)?;
    Some(task_get_by_id(config, &parent_id))
}

pub fn compute_line_indent(line: &str) -> usize {
    let mut indent = 0;
    for c in line.chars() {
        if c == ' ' {
            indent += 1;
        } else if c == '\t' {
            indent += 2; // TODO: make tab width configurable
        } else {
            break;
        }
    }
    indent
}

/// Index one past the last line of the body that starts at `body_start`
/// (0-based, the line after the task line).
///
/// A blank line does not end a body — a body may be paragraphed — but only if
/// indented content follows it. Trailing blank lines belong to the file, not
/// the task, so they are excluded. A line inside a fenced code block is content
/// whatever its indent: a snippet pasted flush left is still the task's. Both
/// the reader (`parse_task_body`) and the writer (`task_set_fields`) must agree
/// on this or a `--body` write would leave orphaned lines behind.
pub fn body_end(file_lines: &[String], body_start: usize, task_indent: usize) -> usize {
    let code = code_lines(file_lines);
    let mut end = body_start;
    let mut i = body_start;

    while i < file_lines.len() {
        let line = &file_lines[i];

        if !code[i] && line.trim().is_empty() {
            i += 1;
            continue;
        }

        if !code[i] && compute_line_indent(line) <= task_indent {
            break;
        }

        i += 1;
        end = i;
    }

    end
}

pub fn parse_task_body(task_id: &str, file_lines: &[String]) -> String {
    let line_nr = task_line_get(task_id);
    if line_nr == 0 || line_nr > file_lines.len() {
        return String::new();
    }

    let task_line = &file_lines[line_nr - 1];
    let task_indent = compute_line_indent(task_line);

    let end = body_end(file_lines, line_nr, task_indent);
    let code = code_lines(file_lines);
    dedent_lines(&file_lines[line_nr..end], &code[line_nr..end])
}

/// The lines with their shared indentation taken off, joined with newlines.
///
/// Blank lines carry no indent, and code can sit flush left: neither may drag
/// the dedent down to zero. The one rule for turning a run of file lines into
/// a body a client can parse, shared by a task's body and a bullet's subtree.
pub(crate) fn dedent_lines(raw_lines: &[String], code: &[bool]) -> String {
    if raw_lines.is_empty() {
        return String::new();
    }

    let min_indent = raw_lines
        .iter()
        .zip(code)
        .filter(|(line, is_code)| !**is_code && !line.trim().is_empty())
        .map(|(line, _)| compute_line_indent(line))
        .min()
        .unwrap_or(0);

    raw_lines
        .iter()
        .map(|line| {
            if line.trim().is_empty() {
                String::new()
            } else {
                let leading = line.len() - line.trim_start().len();
                line[min_indent.min(leading)..].to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn resolve_task_tree(config: &AgendaConfig, task_id: &str) -> Task {
    let Ok(file) = TaskFileRef::load(config, task_id) else {
        return Task::from_string(config, "", task_id);
    };

    let mut task = Task::from_string(config, file.task_line(), task_id);
    task.body = parse_task_body(task_id, &file.lines);
    task.parent = compute_parent(config, task_id, &file.lines);

    task.children = scan_direct_child_lines(config, &file.lines, file.line_nr)
        .into_iter()
        .map(|line_idx| {
            let child_id = format!("{}:{}", file.filename, line_idx + 1);
            let mut child = resolve_task_tree(config, &child_id);
            child.parent = Some(task.id.clone());
            child
        })
        .collect();

    task
}

pub fn task_get_direct_children(config: &AgendaConfig, parent_id: &str) -> Vec<Task> {
    let Ok(file) = TaskFileRef::load(config, parent_id) else {
        return vec![];
    };

    scan_direct_child_lines(config, &file.lines, file.line_nr)
        .into_iter()
        .map(|line_idx| {
            let child_id = format!("{}:{}", file.filename, line_idx + 1);
            let mut child = Task::from_string(config, &file.lines[line_idx], &child_id);
            child.parent = Some(parent_id.to_string());
            child
        })
        .collect()
}

/// Expands each task into its full subtree and drops tasks that already appear
/// as a descendant of another matched task, leaving a forest of unique roots.
pub fn tasks_resolve_trees(config: &AgendaConfig, tasks: Vec<Task>) -> Vec<Task> {
    let trees: Vec<Task> = tasks
        .iter()
        .map(|task| resolve_task_tree(config, &task.id))
        .collect();

    let mut non_roots: HashSet<String> = HashSet::new();
    for tree in &trees {
        collect_descendant_ids(tree, &mut non_roots);
    }

    trees
        .into_iter()
        .filter(|t| !non_roots.contains(&t.id))
        .collect()
}

fn collect_descendant_ids(task: &Task, ids: &mut HashSet<String>) {
    for child in &task.children {
        ids.insert(child.id.clone());
        collect_descendant_ids(child, ids);
    }
}

/// Rebuilds the ancestor chain above the matched tasks: loads every missing
/// parent up to the roots, marks nodes that were not part of the original
/// match with `_ancestor`, and returns the forest roots with children attached.
pub fn tasks_attach_ancestors(config: &AgendaConfig, mut tasks: Vec<Task>) -> Vec<Task> {
    use std::collections::HashMap;

    let matched_ids: HashSet<String> = tasks.iter().map(|t| t.id.clone()).collect();

    let mut all_tasks: HashMap<String, Task> = tasks.drain(..).map(|t| (t.id.clone(), t)).collect();

    let mut to_walk: Vec<String> = all_tasks.keys().cloned().collect();
    while let Some(id) = to_walk.pop() {
        let Some(task) = all_tasks.get(&id) else {
            continue;
        };
        let Some(parent_id) = task.parent.clone() else {
            continue;
        };
        if all_tasks.contains_key(&parent_id) {
            continue;
        }
        if let Some(mut parent) = task_get_flat(config, &parent_id) {
            parent._ancestor = true;
            to_walk.push(parent.id.clone());
            all_tasks.insert(parent.id.clone(), parent);
        }
    }

    let mut children_map: HashMap<String, Vec<Task>> = HashMap::new();
    let mut roots: Vec<Task> = Vec::new();

    let all_ids: HashSet<String> = all_tasks.keys().cloned().collect();

    for (_, mut task) in all_tasks {
        task.children = Vec::new();
        if let Some(ref parent_id) = task.parent
            && all_ids.contains(parent_id)
        {
            children_map
                .entry(parent_id.clone())
                .or_default()
                .push(task);
            continue;
        }
        roots.push(task);
    }

    for root in &mut roots {
        if !matched_ids.contains(&root.id) && !root._ancestor {
            root._ancestor = true;
        }
        attach_children(root, &children_map, &matched_ids);
    }

    roots
}

fn attach_children(
    task: &mut Task,
    children_map: &std::collections::HashMap<String, Vec<Task>>,
    matched_ids: &HashSet<String>,
) {
    let Some(children) = children_map.get(&task.id) else {
        return;
    };
    task.children = children.clone();
    for child in &mut task.children {
        if !matched_ids.contains(&child.id) && !child._ancestor {
            child._ancestor = true;
        }
        attach_children(child, children_map, matched_ids);
    }
}

pub fn flatten_and_collect(tasks: &[Task]) -> (Vec<&Task>, HashSet<&str>) {
    let mut flat: Vec<&Task> = Vec::with_capacity(tasks.len());
    let mut child_ids: HashSet<&str> = HashSet::new();
    let mut stack: Vec<&Task> = tasks.iter().collect();

    while let Some(task) = stack.pop() {
        flat.push(task);
        for child in &task.children {
            child_ids.insert(&child.id);
            stack.push(child);
        }
    }

    (flat, child_ids)
}

pub fn task_filename_get(task_id: &str) -> String {
    task_id.split(':').next().unwrap_or("").to_string()
}

pub fn task_line_get(task_id: &str) -> usize {
    task_id
        .split(':')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

/// The file a task lives in, loaded and validated: the single entry point for
/// "resolve this `filename:line` id to its file". Every function that reads or
/// mutates a task's file goes through this instead of re-deriving the path and
/// re-checking bounds itself.
struct TaskFileRef {
    filename: String,
    full_path: PathBuf,
    /// 1-based line number of the task line inside `lines`.
    line_nr: usize,
    lines: Vec<String>,
}

impl TaskFileRef {
    fn load(config: &AgendaConfig, task_id: &str) -> Result<TaskFileRef, String> {
        let filename = task_filename_get(task_id);
        let line_nr = task_line_get(task_id);
        let full_path = config.vault_dir.join(&filename);
        let lines = config.source.read_lines(&filename).unwrap_or_default();
        if line_nr == 0 || line_nr > lines.len() {
            return Err(format!("Invalid task ID: {}", task_id));
        }
        Ok(TaskFileRef {
            filename,
            full_path,
            line_nr,
            lines,
        })
    }

    /// Loads a task to write to, refusing an address that no longer holds one.
    ///
    /// An address is `path:line`, and a line inserted above a task moves it. A
    /// client holding the old address would otherwise write onto whatever sits
    /// there now — a plain bullet took a whole task body as its own subtree.
    fn load_task(config: &AgendaConfig, task_id: &str) -> Result<TaskFileRef, String> {
        let file = TaskFileRef::load(config, task_id)?;
        if !has_state(config, file.task_line()) {
            return Err(format!(
                "No task at {} any more — the file has changed; nothing was written",
                task_id
            ));
        }
        Ok(file)
    }

    fn task_line(&self) -> &String {
        &self.lines[self.line_nr - 1]
    }

    fn write(&self) -> Result<(), String> {
        file_lines_write(self.full_path.to_string_lossy().as_ref(), &self.lines)
            .map_err(|e| e.to_string())
    }
}

/// Renders a task back into its markdown line: bullet, state, title, the
/// identity when there is one, then properties (sorted by key for deterministic
/// output), then tags.
///
/// `uid` is written back first and separately because it is not in
/// `properties` — a rewrite that forgot it would silently strip a task's
/// identity, which is worse than never having given it one.
fn task_line_render<'a>(
    bullet: &str,
    state: &str,
    title: &str,
    uid: Option<&str>,
    properties: impl Iterator<Item = (&'a String, &'a String)>,
    tags: &[String],
) -> String {
    let mut line = format!("{} #{} {}", bullet, state, title);

    if let Some(uid) = uid {
        line.push_str(&format!(" @{}({})", ID_PROPERTY, uid));
    }

    let mut sorted_props: Vec<(&str, &str)> =
        properties.map(|(k, v)| (k.as_str(), v.as_str())).collect();
    sorted_props.sort_by_key(|(key, _)| *key);
    for (key, value) in sorted_props {
        line.push_str(&format!(" @{}({})", key, value));
    }

    for tag in tags {
        line.push_str(&format!(" #{}", tag));
    }

    line
}

/// Whether a line's indentation says anything about the outline. A blank line
/// has no indentation to read, and a line inside a code block has the
/// snippet's; both belong to whatever subtree they sit in.
fn shapes_outline(lines: &[String], code: &[bool], i: usize) -> bool {
    !code[i] && !lines[i].trim().is_empty()
}

/// Returns the 0-based line indexes of the direct child tasks of the task at
/// `parent_line_nr` (1-based): bullet task lines one nesting level deeper,
/// skipping over each child's own subtree.
fn scan_direct_child_lines(
    config: &AgendaConfig,
    lines: &[String],
    parent_line_nr: usize,
) -> Vec<usize> {
    let parent_indent = compute_line_indent(&lines[parent_line_nr - 1]);
    let code = code_lines(lines);
    let mut child_indexes = Vec::new();
    let mut i = parent_line_nr; // 0-based index of the line after the parent

    while i < lines.len() {
        if !shapes_outline(lines, &code, i) {
            i += 1;
            continue;
        }

        let line = &lines[i];
        let line_indent = compute_line_indent(line);

        if line_indent <= parent_indent {
            break;
        }

        if is_line_bullet(line) && has_state(config, line) {
            child_indexes.push(i);

            // skip past this child's subtree
            let child_indent = line_indent;
            i += 1;
            while i < lines.len()
                && (!shapes_outline(lines, &code, i)
                    || compute_line_indent(&lines[i]) > child_indent)
            {
                i += 1;
            }
        } else {
            i += 1;
        }
    }

    child_indexes
}

/// Finds the 0-based index where a new subtask of the task at `parent_idx`
/// should be inserted: at the end of the parent's block, before the next
/// heading or before the next bullet at the parent's level or shallower.
fn subtask_insert_index(lines: &[String], parent_idx: usize, parent_indent: usize) -> usize {
    let code = code_lines(lines);
    for i in (parent_idx + 1)..lines.len() {
        if code[i] {
            continue;
        }
        let line = &lines[i];

        if line.trim_start().starts_with('#') {
            return i;
        }

        if is_line_bullet(line) && line.chars().take_while(|c| *c == ' ').count() <= parent_indent {
            return i;
        }
    }
    lines.len()
}

/// The absolute indent a new subtask under the parent at `parent_idx` should
/// take. Follows the file's own convention first: if the parent already has a
/// child bullet, the new subtask matches its indentation rather than imposing a
/// fixed step. `config.subtask_indent` is the fallback used only when the parent
/// has no child to copy — so existing vaults keep their layout and a vault that
/// indents subtasks its own way is honoured without a config change.
pub(crate) fn child_indent(
    lines: &[String],
    parent_idx: usize,
    parent_indent: usize,
    config: &AgendaConfig,
) -> usize {
    let code = code_lines(lines);
    for (i, line) in lines.iter().enumerate().skip(parent_idx + 1) {
        if !shapes_outline(lines, &code, i) {
            continue;
        }
        let indent = compute_line_indent(line);
        if indent <= parent_indent {
            break; // left the parent's subtree
        }
        if is_line_bullet(line) {
            return indent;
        }
    }
    parent_indent + config.subtask_indent as usize
}

pub fn tasks_group_by_filename(task_ids: &HashSet<String>) -> IndexMap<String, Vec<&str>> {
    let mut acc: IndexMap<String, Vec<&str>> = IndexMap::new();

    for task_id in task_ids {
        acc.entry(task_filename_get(task_id))
            .or_default()
            .push(task_id);
    }

    acc
}

pub fn is_line_bullet(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("* ") || trimmed.starts_with("- ") || trimmed.starts_with("+ ")
}

fn is_line_heading(line: &str) -> bool {
    line.trim_start().starts_with("# ")
}

// fn is_task_line(line: &str) -> bool {
//     TAG_RE.is_match(line)
// }

/// The task on `task_id`'s line, or None when the id points past the file.
pub fn task_get_from_lines(
    config: &AgendaConfig,
    task_id: &str,
    file_lines: &[String],
) -> Option<Task> {
    let line_nr = task_line_get(task_id);
    if line_nr == 0 || line_nr > file_lines.len() {
        return None;
    }
    Some(Task::from_string(config, &file_lines[line_nr - 1], task_id))
}

pub fn tasks_get(config: &AgendaConfig) -> Vec<Task> {
    let repo = crate::repository::MarkdownTaskRepository::new(config.clone());
    repo.load_tasks().unwrap_or_default()
}

/// How one criterion orders two tasks.
///
/// `state` compares the state as written. `tag:<name>` puts the tasks carrying
/// that tag first, which is how a "these come first" list is expressed without a
/// second sort flag. Anything else is a property name, compared as text — with a
/// bare date treated as the end of its day, so `2026-01-01` sorts after
/// `2026-01-01T09:00` rather than before it.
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

/// A property value as it sorts. A date with no time of day is pushed to the end
/// of its day, so "sometime on the 1st" comes after "09:00 on the 1st".
fn sortable_value(value: &str) -> String {
    if value.contains('-') && !value.contains('T') {
        return format!("{}TZZ:ZZ", value);
    }
    value.to_string()
}

/// Sorts tasks by `criteria`, or by the vault's own default when none is given.
///
/// Criteria are read left to right: the first that separates two tasks decides,
/// and tasks no criterion separates keep the order they arrived in.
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

pub fn tasks_filter_by_tag(tasks: &[Task], tag: &str) -> Vec<Task> {
    tasks
        .iter()
        .filter(|t| t.tags.contains(&tag.to_string()))
        .cloned()
        .collect()
}

pub fn tasks_filter_by_property(tasks: &[Task], property: &str, value: Option<&str>) -> Vec<Task> {
    tasks
        .iter()
        .filter(|t| {
            if let Some(v) = value {
                t.properties
                    .get(property)
                    .map(|pv| pv.split('T').next().unwrap_or(pv.as_str()) == v)
                    .unwrap_or(false)
            } else {
                t.properties.contains_key(property)
            }
        })
        .cloned()
        .collect()
}

pub fn tasks_filter_by_states(tasks: &[Task], exclude_states: &[String]) -> Vec<Task> {
    tasks
        .iter()
        .filter(|t| !exclude_states.contains(&t.state))
        .cloned()
        .collect()
}

pub fn tasks_filter_by_states_included(tasks: &[Task], include_states: &[String]) -> Vec<Task> {
    tasks
        .iter()
        .filter(|t| include_states.contains(&t.state))
        .cloned()
        .collect()
}

pub fn tasks_filter_by_title(tasks: &[Task], query: &str) -> Vec<Task> {
    let query_lower = query.to_lowercase();
    tasks
        .iter()
        .filter(|t| t.title.to_lowercase().contains(&query_lower))
        .cloned()
        .collect()
}

pub fn tasks_ids_get(config: &AgendaConfig) -> HashSet<String> {
    tasks_grep(config, &GrepStrategy::All)
        .unwrap_or_default()
        .iter()
        .map(TaskAddress::id)
        .collect()
}

pub fn task_line_set(config: &AgendaConfig, id: &str, line: &str) -> Result<String, String> {
    let mut file = TaskFileRef::load_task(config, id)?;
    file.lines[file.line_nr - 1] = line.to_string();
    file.write()?;
    Ok(line.to_string())
}

/// What a `set` writes, named rather than positional.
///
/// Every field is optional in its own way — `None` means "leave it alone", and
/// the two `clear_*` flags mean "empty it", which is a different instruction
/// from writing an empty list. As a run of positional `Option<&str>` arguments
/// these were indistinguishable at a call site: seven of them in a row, and
/// adding one meant touching every caller to add another `None`.
#[derive(Default, Clone, Copy)]
pub struct TaskFields<'a> {
    pub title: Option<&'a str>,
    pub state: Option<&'a str>,
    pub properties: Option<&'a std::collections::HashMap<String, String>>,
    pub tags: Option<&'a [String]>,
    pub clear_tags: bool,
    pub clear_properties: bool,
    pub body: Option<&'a str>,
}

impl TaskFields<'_> {
    /// Whether anything at all was asked for. A `set` naming no field has
    /// nothing to do, and one naming a field *and* a whole line is ambiguous —
    /// both are refused by the caller, which needs to ask this to tell them apart.
    pub fn any_set(&self) -> bool {
        self.title.is_some()
            || self.state.is_some()
            || self.properties.is_some()
            || self.tags.is_some()
            || self.clear_tags
            || self.clear_properties
            || self.body.is_some()
    }
}

pub fn task_set_fields(
    config: &AgendaConfig,
    task_id: &str,
    fields: &TaskFields,
) -> Result<Task, String> {
    let TaskFields {
        title,
        state,
        properties,
        tags,
        clear_tags,
        clear_properties,
        body,
    } = *fields;

    if let Some(s) = state
        && !config.is_valid_state(s)
    {
        return Err(format!("Invalid state: {}", s));
    }

    let mut file = TaskFileRef::load_task(config, task_id)?;

    let original_line = file.task_line();
    let task_indent = compute_line_indent(original_line);

    let indent: String = original_line.chars().take_while(|c| *c == ' ').collect();

    let trimmed = original_line.trim_start();
    let bullet = if trimmed.starts_with("- ") {
        "-"
    } else if trimmed.starts_with("+ ") {
        "+"
    } else {
        "*"
    };

    let mut task = Task::from_string(config, original_line, task_id);

    if let Some(c) = title {
        task.title = c.to_string();
    }

    if let Some(s) = state {
        task.state = s.to_string();
    }

    if clear_properties {
        task.properties.clear();
    } else if let Some(props) = properties {
        for (key, value) in props {
            task.properties.insert(key.clone(), value.clone());
        }
    }

    if clear_tags {
        task.tags.clear();
    } else if let Some(t) = tags {
        task.tags = t.to_vec();
    }

    let new_line = format!(
        "{}{}",
        indent,
        task_line_render(
            bullet,
            &task.state,
            &task.title,
            task.uid.as_deref(),
            task.properties.iter(),
            &task.tags,
        )
    );

    file.lines[file.line_nr - 1] = new_line.clone();

    if let Some(body_content) = body {
        let body_indent_base = task_indent + config.tab_width as usize;
        let body_start = file.line_nr;
        let body_end = body_end(&file.lines, body_start, task_indent);
        if body_end > body_start {
            file.lines.drain(body_start..body_end);
        }
        if !body_content.is_empty() {
            let new_body_lines: Vec<String> = body_content
                .split('\n')
                .map(|line| {
                    if line.is_empty() {
                        String::new()
                    } else {
                        format!("{}{}", " ".repeat(body_indent_base), line)
                    }
                })
                .collect();
            for (i, new_line) in new_body_lines.iter().enumerate() {
                file.lines.insert(body_start + i, new_line.clone());
            }
        }
        task.body = body_content.to_string();
    }

    file.write()?;

    task.raw = new_line;
    Ok(task)
}

pub fn task_add(config: &AgendaConfig, title: &str, parent: Option<&str>) -> Result<(), String> {
    // Same rule as `task_capture`: a task made in an indexed vault is born with
    // an identity, and a vault with no ids stays that way until an index pass.
    let line_to_insert = match crate::index::mint_id(config) {
        Some(uid) => format!(
            "* #{} {} @{}({})",
            config.default_state, title, ID_PROPERTY, uid
        ),
        None => format!("* #{} {}", config.default_state, title),
    };

    if let Some(parent_id) = parent {
        let file = TaskFileRef::load(config, parent_id)
            .map_err(|e| format!("failed to add subtask: {}", e))?;

        let parent_idx = file.line_nr - 1;
        let parent_indent = compute_line_indent(file.task_line());
        let subtask_indent = child_indent(&file.lines, parent_idx, parent_indent, config);

        let indented_line = format!("{}{}", " ".repeat(subtask_indent), line_to_insert);
        let insert_idx = subtask_insert_index(&file.lines, parent_idx, parent_indent);

        file_line_insert(
            file.full_path.to_string_lossy().as_ref(),
            Some(insert_idx + 1),
            &indented_line,
        )
        .map_err(|e| format!("failed to add subtask: {}", e))
    } else {
        let agenda_file = config.default_file_string();
        file_line_insert(&agenda_file, None, &line_to_insert)
            .map_err(|e| format!("failed to add task: {}", e))
    }
}

/// The line with its state tag swapped for `new_state`, matched as a whole tag.
///
/// Replacing the *substring* `#TODO` rewrites a `#TODOLIST` tag as `#DONELIST`,
/// which is a silent edit to the user's own words.
fn line_with_state(config: &AgendaConfig, line: &str, new_state: &str) -> String {
    let existing = TAG_RE
        .find_iter(line)
        .find(|m| config.is_valid_state(&m.as_str()[1..]));

    if let Some(found) = existing {
        return format!(
            "{}#{}{}",
            &line[..found.start()],
            new_state,
            &line[found.end()..]
        );
    }

    // No state yet: before the first tag, so the state reads first, or at the end.
    match line.find('#') {
        Some(pos) => format!("{}#{} {}", &line[..pos], new_state, &line[pos..]),
        None => format!("{} #{}", line, new_state),
    }
}

pub fn task_change_state(
    config: &AgendaConfig,
    task_id: &str,
    new_state: &str,
) -> Result<(), String> {
    let mut file = TaskFileRef::load_task(config, task_id)?;

    let updated = line_with_state(config, file.task_line(), new_state);
    file.lines[file.line_nr - 1] = updated;
    file.write()
}

pub fn task_change_property(
    config: &AgendaConfig,
    task_id: &str,
    key: &str,
    value: Option<&str>,
) -> Result<(), String> {
    let mut file = TaskFileRef::load_task(config, task_id)?;

    let original_line = file.task_line();

    let (indent, content) = original_line
        .chars()
        .enumerate()
        .find(|(_, c)| !c.is_whitespace())
        .map(|(idx, _)| original_line.split_at(idx))
        .unwrap_or(("", original_line));

    let mut new_content = content.to_string();

    let prop_re = regex::Regex::new(&format!(r"@{}\([^)]*\)", regex::escape(key)))
        .map_err(|e| e.to_string())?;

    if let Some(val) = value {
        // if property exists -> replace its value; otherwise append it
        if prop_re.is_match(&new_content) {
            new_content = prop_re
                .replace_all(&new_content, format!("@{}({})", key, val))
                .to_string();
        } else if new_content.ends_with(' ') {
            new_content.push_str(&format!("@{}({})", key, val));
        } else {
            new_content.push_str(&format!(" @{}({})", key, val));
        }
    } else {
        // remove the property if value is None
        new_content = prop_re.replace_all(&new_content, "").to_string();
        new_content = new_content.replace("  ", " ").trim_end().to_string();
    }

    file.lines[file.line_nr - 1] = format!("{}{}", indent, new_content);
    file.write()
}

pub fn task_capture(
    config: &AgendaConfig,
    task_title: &str,
    target: &str,
    state: Option<&str>,
    properties: &std::collections::HashMap<String, String>,
    tags: &[String],
) -> Result<String, String> {
    let resolved_state = match state {
        Some(s) => {
            if !config.is_valid_state(s) {
                return Err(format!("Invalid state: {}", s));
            }
            s.to_string()
        }
        None => config.default_state.clone(),
    };

    // Born with an identity, when the vault already has them: a task created
    // between two index passes is otherwise unpairable in a diff until someone
    // runs one. `mint_id` answers `None` for a vault that has never been indexed
    // — see its doc for why a capture must not be what starts writing ids.
    let uid = crate::index::mint_id(config);
    let task_line = task_line_render(
        "*",
        &resolved_state,
        task_title,
        uid.as_deref(),
        properties.iter(),
        tags,
    );

    // A target containing ':' is a bullet's address; otherwise it's a filename.
    if target.contains(':') {
        capture_as_subtask(config, target, &task_line)
    } else {
        capture_into_file(config, target, task_line)
    }
}

fn capture_as_subtask(
    config: &AgendaConfig,
    parent_id: &str,
    task_line: &str,
) -> Result<String, String> {
    let mut file = TaskFileRef::load(config, parent_id).map_err(|_| {
        if task_line_get(parent_id) == 0 {
            format!("Invalid task ID: {}", parent_id)
        } else {
            format!("Parent bullet not found: {}", parent_id)
        }
    })?;

    // Any bullet, not only a task. A client's destination is a path of plain
    // bullets — a year, a day, an hour — and the task goes under the last of them;
    // where it lands is the same question either way. A line that is no bullet at
    // all is still refused: there is nothing there to be under.
    if !is_line_bullet(file.task_line()) {
        return Err(format!("Target is not a bullet: {}", parent_id));
    }

    let parent_idx = file.line_nr - 1;
    let parent_indent = compute_line_indent(file.task_line());
    let subtask_indent = child_indent(&file.lines, parent_idx, parent_indent, config);

    let indented_line = format!("{}{}", " ".repeat(subtask_indent), task_line);
    let insert_idx = subtask_insert_index(&file.lines, parent_idx, parent_indent);

    file.lines.insert(insert_idx, indented_line);
    file.write()?;

    Ok(format!("{}:{}", file.filename, insert_idx + 1))
}

fn capture_into_file(
    config: &AgendaConfig,
    filename: &str,
    task_line: String,
) -> Result<String, String> {
    let full_path = config.vault_dir.join(filename);
    let full_path_str = full_path.to_string_lossy().to_string();

    let mut lines = file_lines_get(&full_path_str);
    lines.push(task_line);

    file_lines_write(&full_path_str, &lines).map_err(|e| e.to_string())?;

    Ok(format!("{}:{}", filename, lines.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A config over the default vocabulary, for the parsing tests.
    fn test_config() -> AgendaConfig {
        AgendaConfig::new(PathBuf::from("."))
    }

    /// The vocabulary decides, not the shape of the word. An uppercase tag the
    /// config does not list is a tag.
    #[test]
    fn test_state_tag_is_the_configured_vocabulary() {
        let config = test_config();

        assert_eq!(state_tag(&config, "- a #TODO"), Some("TODO".to_string()));
        assert_eq!(
            state_tag(&config, "- a #IN_PROGRESS"),
            Some("IN_PROGRESS".to_string())
        );
        assert_eq!(state_tag(&config, "- a #URGENT"), None);
        assert_eq!(state_tag(&config, "- a #todo"), None);
        assert_eq!(state_tag(&config, "- a #task"), None);
    }

    /// The bug this replaced: `#TODOLIST` is a tag, not the `TODO` state.
    #[test]
    fn test_a_state_is_a_whole_tag() {
        let config = test_config();

        assert_eq!(state_tag(&config, "- a #TODOLIST"), None);

        let task = Task::from_string(&config, "- a #TODOLIST", "f.md:1");
        assert_eq!(task.state, "");
        assert_eq!(task.tags, vec!["TODOLIST"]);
    }

    /// The first recognised state wins, and a second uppercase tag stays a tag —
    /// the last one used to win and take the real state with it.
    #[test]
    fn test_a_second_uppercase_tag_is_still_a_tag() {
        let config = test_config();

        let task = Task::from_string(&config, "- thing #TODO #URGENT", "f.md:1");

        assert_eq!(task.state, "TODO");
        assert_eq!(task.tags, vec!["URGENT"]);
    }

    #[test]
    fn test_a_custom_vocabulary_parses_its_own_states() {
        let mut config = test_config();
        config.states = vec!["OPEN".to_string(), "SHIPPED".to_string()];

        let task = Task::from_string(&config, "- thing #OPEN #TODO", "f.md:1");

        assert_eq!(task.state, "OPEN");
        assert_eq!(task.tags, vec!["TODO"]);
    }

    #[test]
    fn test_compute_line_indent_spaces() {
        assert_eq!(compute_line_indent("  hello"), 2);
        assert_eq!(compute_line_indent("    hello"), 4);
        assert_eq!(compute_line_indent("hello"), 0);
    }

    #[test]
    fn test_compute_line_indent_tabs() {
        assert_eq!(compute_line_indent("\thello"), 2);
        assert_eq!(compute_line_indent("\t\thello"), 4);
    }

    #[test]
    fn test_compute_line_indent_mixed() {
        assert_eq!(compute_line_indent(" \thello"), 3);
    }

    #[test]
    fn test_child_indent_matches_existing_child() {
        let config = AgendaConfig::new(PathBuf::from("."));
        // Parent already indents its child by 3; a new subtask copies that,
        // not the 2-space config fallback.
        let lines = vec![
            "* #TODO parent".to_string(),
            "   * #TODO existing child".to_string(),
        ];
        assert_eq!(child_indent(&lines, 0, 0, &config), 3);
    }

    #[test]
    fn test_child_indent_falls_back_to_config() {
        let config = AgendaConfig::new(PathBuf::from("."));
        // No child bullet to copy — a body line and a sibling are ignored — so
        // the fallback subtask_indent (2) applies.
        let lines = vec![
            "* #TODO parent".to_string(),
            "    body prose, not a bullet".to_string(),
            "* #TODO sibling".to_string(),
        ];
        assert_eq!(
            child_indent(&lines, 0, 0, &config),
            config.subtask_indent as usize
        );
    }

    #[test]
    fn test_child_indent_skips_deeper_grandchild() {
        let config = AgendaConfig::new(PathBuf::from("."));
        // The first bullet deeper than the parent is the direct child at 2; a
        // deeper grandchild does not override it.
        let lines = vec![
            "  * #TODO parent".to_string(),
            "    * #TODO child".to_string(),
            "      * #TODO grandchild".to_string(),
        ];
        assert_eq!(child_indent(&lines, 0, 2, &config), 4);
    }

    #[test]
    fn test_parse_task_body_single_child() {
        let lines = vec![
            "- Parent #TODO".to_string(),
            "  - Child #DONE".to_string(),
            "- Sibling #TODO".to_string(),
        ];
        let body = parse_task_body("test.md:1", &lines);
        assert_eq!(body, "- Child #DONE");
    }

    #[test]
    fn test_parse_task_body_multiline_body() {
        let lines = vec![
            "- Parent #TODO".to_string(),
            "  - Child #DONE".to_string(),
            "  Some note text".to_string(),
            "  > A quote".to_string(),
            "- Sibling #TODO".to_string(),
        ];
        let body = parse_task_body("test.md:1", &lines);
        assert_eq!(body, "- Child #DONE\nSome note text\n> A quote");
    }

    #[test]
    fn test_parse_task_body_stops_at_same_indent() {
        let lines = vec![
            "- Parent #TODO".to_string(),
            "  - Child #DONE".to_string(),
            "- Sibling #TODO".to_string(),
        ];
        let body = parse_task_body("test.md:1", &lines);
        assert_eq!(body, "- Child #DONE");
    }

    #[test]
    fn test_parse_task_body_stops_at_less_indent() {
        let lines = vec![
            "  - Indented parent #TODO".to_string(),
            "    - Child #DONE".to_string(),
            "- Root task #TODO".to_string(),
        ];
        let body = parse_task_body("test.md:1", &lines);
        assert_eq!(body, "- Child #DONE");
    }

    #[test]
    fn test_parse_task_body_no_body() {
        let lines = vec!["- Parent #TODO".to_string(), "- Sibling #TODO".to_string()];
        let body = parse_task_body("test.md:1", &lines);
        assert_eq!(body, "");
    }

    #[test]
    fn test_parse_task_body_end_of_file() {
        let lines = vec!["- Parent #TODO".to_string(), "  - Child #DONE".to_string()];
        let body = parse_task_body("test.md:1", &lines);
        assert_eq!(body, "- Child #DONE");
    }

    #[test]
    fn test_parse_task_body_preserves_nested_indent() {
        let lines = vec![
            "- Parent #TODO".to_string(),
            "  - Child #DONE".to_string(),
            "    - Grandchild #TODO".to_string(),
            "- Sibling #TODO".to_string(),
        ];
        let body = parse_task_body("test.md:1", &lines);
        assert_eq!(body, "- Child #DONE\n  - Grandchild #TODO");
    }

    #[test]
    fn test_parse_task_body_indented_task() {
        let lines = vec![
            "  - Parent #TODO".to_string(),
            "    - Child #DONE".to_string(),
            "    Some note".to_string(),
            "- Root #TODO".to_string(),
        ];
        let body = parse_task_body("test.md:1", &lines);
        assert_eq!(body, "- Child #DONE\nSome note");
    }

    #[test]
    fn test_task_from_string_basic() {
        let task = Task::from_string(&test_config(), "* Buy milk #TODO @priority(1)", "test.md:1");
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
    fn test_task_from_string_strips_heading() {
        let task = Task::from_string(&test_config(), "# Heading line #TODO", "test.md:1");
        assert_eq!(task.title, "Heading line");
    }

    #[test]
    fn test_task_from_string_multiple_properties() {
        let task = Task::from_string(
            &test_config(),
            "* Complex task #TODO @priority(2) @scheduled(2024-01-15)",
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
    fn test_line_strip() {
        assert_eq!(line_strip("# Title"), "Title");
        assert_eq!(line_strip("## Subtitle"), "Subtitle");
        assert_eq!(line_strip("No heading"), "No heading");
    }

    #[test]
    fn test_has_state() {
        let config = test_config();

        assert!(has_state(&config, "#TODO"));
        assert!(has_state(&config, "#DONE #something"));
        assert!(!has_state(&config, "#todo"));
        assert!(!has_state(&config, "#tag"));
    }

    #[test]
    fn test_is_only_meta() {
        assert!(!is_only_meta(&test_config(), "#TODO @priority(1)")); // has state, so false
        assert!(is_only_meta(&test_config(), "#tag1 #tag2"));
        assert!(is_only_meta(&test_config(), "@scheduled(2024-01-01)"));
        assert!(!is_only_meta(&test_config(), "* Actual task #TODO"));
        assert!(!is_only_meta(&test_config(), "Just text"));
    }

    #[test]
    fn test_task_filename_get() {
        assert_eq!(task_filename_get("path/to/file.md:42"), "path/to/file.md");
        assert_eq!(task_filename_get("simple.md:1"), "simple.md");
    }

    #[test]
    fn test_task_line_get() {
        assert_eq!(task_line_get("file.md:42"), 42);
        assert_eq!(task_line_get("file.md:1"), 1);
    }

    #[test]
    fn test_task_id_equality() {
        let task1 = Task::from_string(&test_config(), "* test", "file.md:1");
        let task2 = Task::from_string(&test_config(), "* test", "file.md:1");
        let task3 = Task::from_string(&test_config(), "* test", "file.md:2");

        assert_eq!(task1, task2);
        assert_ne!(task1, task3);
    }

    #[test]
    fn test_tasks_filter_by_tag() {
        let tasks = vec![
            Task {
                title: "Task 1".to_string(),
                state: "TODO".to_string(),
                tags: vec!["bug".to_string(), "urgent".to_string()],
                raw: "* Task 1 #TODO #bug #urgent".to_string(),
                body: String::new(),
                id: "test.md:1".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::new(),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Task 2".to_string(),
                state: "TODO".to_string(),
                tags: vec!["feature".to_string()],
                raw: "* Task 2 #TODO #feature".to_string(),
                body: String::new(),
                id: "test.md:2".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::new(),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Task 3".to_string(),
                state: "TODO".to_string(),
                tags: vec![],
                raw: "* Task 3 #TODO".to_string(),
                body: String::new(),
                id: "test.md:3".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::new(),
                uid: None,
                _ancestor: false,
            },
        ];

        let filtered = tasks_filter_by_tag(&tasks, "bug");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].title, "Task 1");

        let filtered_feature = tasks_filter_by_tag(&tasks, "feature");
        assert_eq!(filtered_feature.len(), 1);
        assert_eq!(filtered_feature[0].title, "Task 2");

        let filtered_no_tag = tasks_filter_by_tag(&tasks, "nonexistent");
        assert!(filtered_no_tag.is_empty());
    }

    #[test]
    fn test_tasks_filter_by_property() {
        let tasks = vec![
            Task {
                title: "Task 1".to_string(),
                state: "TODO".to_string(),
                tags: vec![],
                raw: "* Task 1 #TODO @scheduled(2024-01-15)".to_string(),
                body: String::new(),
                id: "test.md:1".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::from([("scheduled".to_string(), "2024-01-15".to_string())]),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Task 2".to_string(),
                state: "TODO".to_string(),
                tags: vec![],
                raw: "* Task 2 #TODO @priority(1)".to_string(),
                body: String::new(),
                id: "test.md:2".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::from([("priority".to_string(), "1".to_string())]),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Task 3 with datetime".to_string(),
                state: "TODO".to_string(),
                tags: vec![],
                raw: "* Task 3 #TODO @scheduled(2026-04-09T14:00)".to_string(),
                body: String::new(),
                id: "test.md:3".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::from([(
                    "scheduled".to_string(),
                    "2026-04-09T14:00".to_string(),
                )]),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Task 4 with date only".to_string(),
                state: "TODO".to_string(),
                tags: vec![],
                raw: "* Task 4 #TODO @scheduled(2026-04-09)".to_string(),
                body: String::new(),
                id: "test.md:4".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::from([("scheduled".to_string(), "2026-04-09".to_string())]),
                uid: None,
                _ancestor: false,
            },
        ];

        let filtered = tasks_filter_by_property(&tasks, "scheduled", None);
        assert_eq!(filtered.len(), 3);
        assert!(filtered.iter().any(|t| t.title == "Task 1"));
        assert!(filtered.iter().any(|t| t.title == "Task 3 with datetime"));
        assert!(filtered.iter().any(|t| t.title == "Task 4 with date only"));

        let filtered_with_value = tasks_filter_by_property(&tasks, "scheduled", Some("2024-01-15"));
        assert_eq!(filtered_with_value.len(), 1);
        assert_eq!(filtered_with_value[0].title, "Task 1");

        let filtered_wrong_value =
            tasks_filter_by_property(&tasks, "scheduled", Some("2025-01-01"));
        assert!(filtered_wrong_value.is_empty());

        let filtered_with_datetime_value =
            tasks_filter_by_property(&tasks, "scheduled", Some("2026-04-09"));
        assert_eq!(filtered_with_datetime_value.len(), 2);
        assert!(
            filtered_with_datetime_value
                .iter()
                .any(|t| t.title == "Task 3 with datetime")
        );
        assert!(
            filtered_with_datetime_value
                .iter()
                .any(|t| t.title == "Task 4 with date only")
        );

        let filtered_priority = tasks_filter_by_property(&tasks, "priority", None);
        assert_eq!(filtered_priority.len(), 1);
        assert_eq!(filtered_priority[0].title, "Task 2");

        let filtered_none = tasks_filter_by_property(&tasks, "nonexistent", None);
        assert!(filtered_none.is_empty());
    }

    #[test]
    fn test_tasks_filter_by_states() {
        let tasks = vec![
            Task {
                title: "Task 1".to_string(),
                state: "TODO".to_string(),
                tags: vec![],
                raw: "* Task 1 #TODO".to_string(),
                body: String::new(),
                id: "test.md:1".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::new(),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Task 2".to_string(),
                state: "DONE".to_string(),
                tags: vec![],
                raw: "* Task 2 #DONE".to_string(),
                body: String::new(),
                id: "test.md:2".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::new(),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Task 3".to_string(),
                state: "IN_PROGRESS".to_string(),
                tags: vec![],
                raw: "* Task 3 #IN_PROGRESS".to_string(),
                body: String::new(),
                id: "test.md:3".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::new(),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Task 4".to_string(),
                state: "CANCELLED".to_string(),
                tags: vec![],
                raw: "* Task 4 #CANCELLED".to_string(),
                body: String::new(),
                id: "test.md:4".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::new(),
                uid: None,
                _ancestor: false,
            },
        ];

        let exclude_done: Vec<String> = vec!["DONE".to_string()];
        let filtered = tasks_filter_by_states(&tasks, &exclude_done);
        assert_eq!(filtered.len(), 3);
        assert!(filtered.iter().all(|t| t.state != "DONE"));

        let exclude_multiple: Vec<String> = vec!["DONE".to_string(), "CANCELLED".to_string()];
        let filtered2 = tasks_filter_by_states(&tasks, &exclude_multiple);
        assert_eq!(filtered2.len(), 2);
        assert!(
            filtered2
                .iter()
                .all(|t| t.state != "DONE" && t.state != "CANCELLED")
        );
    }

    #[test]
    fn test_tasks_filter_combined() {
        let tasks = vec![
            Task {
                title: "Bug task".to_string(),
                state: "TODO".to_string(),
                tags: vec!["bug".to_string()],
                raw: "* Bug task #TODO #bug @priority(1)".to_string(),
                body: String::new(),
                id: "test.md:1".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::from([("priority".to_string(), "1".to_string())]),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Feature task".to_string(),
                state: "DONE".to_string(),
                tags: vec!["feature".to_string()],
                raw: "* Feature task #DONE #feature @priority(2)".to_string(),
                body: String::new(),
                id: "test.md:2".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::from([("priority".to_string(), "2".to_string())]),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Another bug".to_string(),
                state: "TODO".to_string(),
                tags: vec!["bug".to_string()],
                raw: "* Another bug #TODO #bug".to_string(),
                body: String::new(),
                id: "test.md:3".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::new(),
                uid: None,
                _ancestor: false,
            },
        ];

        let exclude_done: Vec<String> = vec!["DONE".to_string()];
        let filtered = tasks_filter_by_states(&tasks, &exclude_done);
        let filtered = tasks_filter_by_tag(&filtered, "bug");

        assert_eq!(filtered.len(), 2);
        assert!(filtered.iter().all(|t| t.tags.contains(&"bug".to_string())));
    }

    /// A task, as little of one as a sort test needs.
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

    /// `tag:<name>` is how "these come first" is said without a second flag.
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

    /// A tag nobody carries separates nothing, so the order arrived in stands.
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

    /// The built-in default, so a vault that says nothing keeps the order it had.
    #[test]
    fn test_the_default_criteria_are_scheduled_then_priority() {
        assert_eq!(test_config().sort, vec!["scheduled", "priority"]);
    }

    /// A bare date is the *end* of its day, so a task with a time that day comes
    /// first rather than being pushed behind "sometime on the 1st".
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
                raw: "* Task A #DONE".to_string(),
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
                raw: "* Task B #TODO".to_string(),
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
                raw: "* Task C #IN_PROGRESS".to_string(),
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
                raw: "* Task A #TODO @priority(2)".to_string(),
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
                raw: "* Task B #TODO @priority(1)".to_string(),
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
                raw: "* Task C #TODO @priority(1)".to_string(),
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
                raw: "* Task A #TODO @scheduled(2024-02-01)".to_string(),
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
                raw: "* Task B #TODO @scheduled(2024-01-15)".to_string(),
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

    #[test]
    fn test_tasks_filter_by_title() {
        let tasks = vec![
            Task {
                title: "Buy groceries".to_string(),
                state: "TODO".to_string(),
                tags: vec!["shopping".to_string()],
                raw: "* Buy groceries #TODO #shopping".to_string(),
                body: String::new(),
                id: "test.md:1".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::new(),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Call mom".to_string(),
                state: "TODO".to_string(),
                tags: vec![],
                raw: "* Call mom #TODO".to_string(),
                body: String::new(),
                id: "test.md:2".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::new(),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Buy milk".to_string(),
                state: "TODO".to_string(),
                tags: vec!["shopping".to_string()],
                raw: "* Buy milk #TODO #shopping".to_string(),
                body: String::new(),
                id: "test.md:3".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::new(),
                uid: None,
                _ancestor: false,
            },
        ];

        let filtered = tasks_filter_by_title(&tasks, "buy");
        assert_eq!(filtered.len(), 2);
        assert!(
            filtered
                .iter()
                .all(|t| t.title.to_lowercase().contains("buy"))
        );

        let filtered_case = tasks_filter_by_title(&tasks, "BUY");
        assert_eq!(filtered_case.len(), 2);

        let filtered_none = tasks_filter_by_title(&tasks, "xyz");
        assert!(filtered_none.is_empty());
    }

    #[test]
    fn test_tasks_filter_multiple_criteria_and_logic() {
        let tasks = vec![
            Task {
                title: "Task with bug and priority".to_string(),
                state: "TODO".to_string(),
                tags: vec!["bug".to_string()],
                raw: "* Task with bug and priority #TODO #bug @priority(high)".to_string(),
                body: String::new(),
                id: "test.md:1".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::from([("priority".to_string(), "high".to_string())]),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Task with bug only".to_string(),
                state: "TODO".to_string(),
                tags: vec!["bug".to_string()],
                raw: "* Task with bug only #TODO #bug".to_string(),
                body: String::new(),
                id: "test.md:2".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::new(),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Task with priority only".to_string(),
                state: "TODO".to_string(),
                tags: vec![],
                raw: "* Task with priority only #TODO @priority(high)".to_string(),
                body: String::new(),
                id: "test.md:3".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::from([("priority".to_string(), "high".to_string())]),
                uid: None,
                _ancestor: false,
            },
            Task {
                title: "Regular task".to_string(),
                state: "TODO".to_string(),
                tags: vec![],
                raw: "* Regular task #TODO".to_string(),
                body: String::new(),
                id: "test.md:4".to_string(),
                parent: None,
                children: vec![],
                properties: IndexMap::new(),
                uid: None,
                _ancestor: false,
            },
        ];

        let filtered_tag = tasks_filter_by_tag(&tasks, "bug");
        assert_eq!(filtered_tag.len(), 2);

        let filtered_prop = tasks_filter_by_property(&tasks, "priority", Some("high"));
        assert_eq!(filtered_prop.len(), 2);

        let filtered_and = tasks_filter_by_tag(&tasks, "bug");
        let filtered_and = tasks_filter_by_property(&filtered_and, "priority", Some("high"));
        assert_eq!(filtered_and.len(), 1);
        assert_eq!(filtered_and[0].title, "Task with bug and priority");
    }

    fn lines_of(text: &str) -> Vec<String> {
        text.split('\n').map(str::to_string).collect()
    }

    #[test]
    fn test_scan_direct_children_steps_over_blank_lines() {
        let lines = lines_of(
            "- #TODO parent\n  - #TODO a\n\n  - #TODO b\n\n\n  - #TODO c\n- #TODO sibling",
        );
        assert_eq!(
            scan_direct_child_lines(&test_config(), &lines, 1),
            vec![1, 3, 6]
        );
    }

    #[test]
    fn test_scan_direct_children_steps_over_a_blank_line_inside_a_child() {
        let lines =
            lines_of("- #TODO parent\n  - #TODO a\n    - #TODO a1\n\n    - #TODO a2\n  - #TODO b");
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
            "- #TODO parent\n  - #TODO a\n    - ```\n\n- #TODO flush left code\n# comment\n      ```\n  - #TODO b\n  ```\n  - #TODO fake\n  ```\n  - #TODO c",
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
            "- #TODO parent\n  ```\n# not a heading\n- #TODO not a task\n  ```\n  - #TODO child",
        );
        assert_eq!(
            compute_parent(&test_config(), "f.md:6", &lines),
            Some("f.md:1".to_string())
        );
    }

    #[test]
    fn test_compute_parent_of_a_line_inside_code_is_none() {
        let lines = lines_of("- #TODO parent\n  ```\n  - #TODO example\n  ```");
        assert_eq!(compute_parent(&test_config(), "f.md:3", &lines), None);
    }

    #[test]
    fn test_body_end_includes_code_whatever_its_indent() {
        let lines =
            lines_of("- #TODO task\n  ```\nflush left\n\n  ```\n  - #TODO child\n- #TODO next");
        assert_eq!(body_end(&lines, 1, 0), 6);
    }

    #[test]
    fn test_parse_task_body_keeps_a_code_block_with_blank_lines() {
        let lines = lines_of(
            "- #TODO task\n  - ```ts\n    const a = 1;\n\n    ```\n  - #TODO child\n- #TODO next",
        );
        assert_eq!(
            parse_task_body("f.md:1", &lines),
            "- ```ts\n  const a = 1;\n\n  ```\n- #TODO child"
        );
    }

    #[test]
    fn test_parse_task_body_dedent_ignores_flush_left_code() {
        let lines =
            lines_of("- #TODO task\n    ```\nflush left\n      deeper\n    ```\n    - #TODO child");
        assert_eq!(
            parse_task_body("f.md:1", &lines),
            "```\nflush left\n  deeper\n```\n- #TODO child"
        );
    }

    #[test]
    fn test_child_indent_skips_bullets_inside_code() {
        let config = test_config();
        let lines = lines_of(
            "- #TODO parent\n    ```\n        - fake bullet\n    ```\n    - #TODO real child",
        );
        assert_eq!(child_indent(&lines, 0, 0, &config), 4);
    }

    #[test]
    fn test_subtask_insert_index_skips_code() {
        let lines = lines_of(
            "- #TODO parent\n  - #TODO child\n    ```\n# comment\n- bullet\n    ```\n- #TODO sibling",
        );
        assert_eq!(subtask_insert_index(&lines, 0, 0), 6);
    }
}
