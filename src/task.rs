use crate::config::AgendaConfig;
use crate::fs_utils::lines_content;
use crate::grep::{TaskAddress, tasks_grep};
use crate::line;
use crate::outline::Outline;
use crate::query::GrepStrategy;
use crate::repository::TaskRepository;
use indexmap::{IndexMap, IndexSet};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

static TAG_NAME_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\w|-)+$").unwrap());

/// The word right after the bullet marker, when `config.states` knows it: `* TODO title`.
/// Only a bullet carries one; a `#TODO` anywhere on the line is an ordinary tag.
fn written_state<'a>(config: &AgendaConfig, line: &'a str) -> Option<line::LeadWord<'a>> {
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

pub fn task_get_by_id(config: &AgendaConfig, task_id: &str) -> Task {
    resolve_task_tree(config, task_id)
}

pub fn task_at(config: &AgendaConfig, address: &str) -> Option<Task> {
    let file = TaskFileRef::load(config, address).ok()?;
    let line = file.task_line();
    let is_bullet = Outline::of(&file.lines).is_bullet(file.line_nr - 1);
    if !is_bullet || !has_state(config, line) {
        return None;
    }
    Some(resolve_task_tree(config, address))
}

/// One file's lines with its outline, read once and asked many times — what
/// resolving trees reads instead of a file per node.
struct OutlinedFile {
    filename: String,
    lines: Vec<String>,
    outline: Outline,
}

impl OutlinedFile {
    fn read(config: &AgendaConfig, filename: &str) -> Option<OutlinedFile> {
        let lines = config.source.read_lines(filename)?;
        Some(OutlinedFile {
            filename: filename.to_string(),
            outline: Outline::of(&lines),
            lines,
        })
    }

    /// The 0-based line a `path:line` address names, when the file has it.
    fn index_of(&self, task_id: &str) -> Option<usize> {
        task_line_get(task_id)
            .checked_sub(1)
            .filter(|&index| index < self.lines.len())
    }

    fn address(&self, index: usize) -> String {
        format!("{}:{}", self.filename, index + 1)
    }

    /// The task on line `index` with its body and parent, no children.
    fn task(&self, config: &AgendaConfig, index: usize) -> Task {
        let mut task = Task::from_string(config, &self.lines[index], &self.address(index));
        task.body = body_in(&self.outline, &self.lines, index);
        task.parent = parent_task_line(config, &self.outline, &self.lines, index)
            .map(|parent| self.address(parent));
        task
    }

    /// The task on line `index` with its whole subtree.
    fn tree(&self, config: &AgendaConfig, index: usize) -> Task {
        let mut task = self.task(config, index);
        task.children = child_task_lines(config, &self.outline, &self.lines, index)
            .into_iter()
            .map(|child| self.tree(config, child))
            .collect();
        task
    }

    fn has_matched_ancestor(&self, index: usize, matched: &HashSet<&str>) -> bool {
        self.outline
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

    fn of(&mut self, task_id: &str) -> Option<&OutlinedFile> {
        let filename = task_filename_get(task_id);
        let config = self.config;
        self.read
            .entry(filename)
            .or_insert_with_key(|filename| OutlinedFile::read(config, filename))
            .as_ref()
    }
}

pub fn compute_parent(
    config: &AgendaConfig,
    task_id: &str,
    file_lines: &[String],
) -> Option<String> {
    let line_nr = task_line_get(task_id);
    if line_nr == 0 || line_nr > file_lines.len() {
        return None;
    }
    let parent = parent_task_line(config, &Outline::of(file_lines), file_lines, line_nr - 1)?;
    Some(format!("{}:{}", task_filename_get(task_id), parent + 1))
}

/// The nearest task above the bullet at `index` — the bullets between are
/// plain ones a task may sit under.
pub(crate) fn parent_task_line(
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

pub fn task_parent_get(config: &AgendaConfig, child_id: &str) -> Option<Task> {
    let file = TaskFileRef::load(config, child_id).ok()?;
    let parent_id = compute_parent(config, child_id, &file.lines)?;
    Some(task_get_by_id(config, &parent_id))
}

pub fn parse_task_body(task_id: &str, file_lines: &[String]) -> String {
    let line_nr = task_line_get(task_id);
    if line_nr == 0 || line_nr > file_lines.len() {
        return String::new();
    }
    body_in(&Outline::of(file_lines), file_lines, line_nr - 1)
}

/// The subtree under line `index`, dedented: `Outline::end` is the one
/// definition of where it stops, read by this and by the `--body` write alike.
pub(crate) fn body_in(outline: &Outline, lines: &[String], index: usize) -> String {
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
            .filter(|(line, is_code)| !(only_prose && **is_code) && !line.trim().is_empty())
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

pub fn resolve_task_tree(config: &AgendaConfig, task_id: &str) -> Task {
    let file = OutlinedFile::read(config, &task_filename_get(task_id));
    match file
        .as_ref()
        .and_then(|file| Some((file, file.index_of(task_id)?)))
    {
        Some((file, index)) => file.tree(config, index),
        None => Task::from_string(config, "", task_id),
    }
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

/// Expands each task into its full subtree, leaving a forest of unique roots: a
/// task under another matched task is in that one's subtree already, so it is
/// skipped before any tree is built. Each file is read once.
pub fn tasks_resolve_trees(config: &AgendaConfig, tasks: Vec<Task>) -> Vec<Task> {
    let matched: HashSet<&str> = tasks.iter().map(|task| task.id.as_str()).collect();
    let mut files = OutlinedFiles::new(config);
    let mut roots = Vec::new();
    for task in &tasks {
        let found = files
            .of(&task.id)
            .and_then(|file| Some((file, file.index_of(&task.id)?)));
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
pub fn tasks_attach_ancestors(config: &AgendaConfig, tasks: Vec<Task>) -> Vec<Task> {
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
                let loaded = files.of(&parent_id).and_then(|file| {
                    let index = file.index_of(&parent_id)?;
                    Some(file.task(config, index))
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

struct TaskFileRef {
    filename: String,
    /// 1-based line number of the task line inside `lines`.
    line_nr: usize,
    lines: Vec<String>,
}

impl TaskFileRef {
    fn load(config: &AgendaConfig, task_id: &str) -> Result<TaskFileRef, String> {
        let filename = task_filename_get(task_id);
        let line_nr = task_line_get(task_id);
        let lines = config.source.read_lines(&filename).unwrap_or_default();
        if line_nr == 0 || line_nr > lines.len() {
            return Err(format!("Invalid task ID: {}", task_id));
        }
        Ok(TaskFileRef {
            filename,
            line_nr,
            lines,
        })
    }

    /// Refuses an address that no longer holds a task: a stale address once
    /// gave a plain bullet a whole task body as its subtree.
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

    fn write(&self, config: &AgendaConfig) -> Result<(), String> {
        config
            .source
            .write_file(&self.filename, &lines_content(&self.lines))
    }
}

/// `uid` is not in `properties`; a rewrite that forgot it would strip the
/// task's identity.
fn task_line_render<'a>(
    bullet: &str,
    state: &str,
    title: &str,
    uid: Option<&str>,
    properties: impl Iterator<Item = (&'a String, &'a String)>,
    tags: &[String],
) -> String {
    let mut line = format!("{} {} {}", bullet, state, title);

    if let Some(uid) = uid {
        line.push_str(&format!(" @{}({})", line::ID_PROPERTY, uid));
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

/// The 0-based lines of the tasks whose nearest task above is the one at
/// `parent_line_nr` (1-based) — under plain bullets in between, too.
fn scan_direct_child_lines(
    config: &AgendaConfig,
    lines: &[String],
    parent_line_nr: usize,
) -> Vec<usize> {
    child_task_lines(config, &Outline::of(lines), lines, parent_line_nr - 1)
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

/// Where a new subtask of the bullet at `parent_idx` goes: right after the
/// last line of its subtree.
fn subtask_insert_index(lines: &[String], parent_idx: usize) -> usize {
    Outline::of(lines).end(parent_idx)
}

/// Copies an existing child's indent; `config.subtask_indent` only when there
/// is none.
pub(crate) fn child_indent(
    lines: &[String],
    parent_idx: usize,
    parent_indent: usize,
    config: &AgendaConfig,
) -> usize {
    match Outline::of(lines).children(Some(parent_idx)).first() {
        Some(&child) => line::indent(&lines[child]),
        None => parent_indent + config.subtask_indent as usize,
    }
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
fn sortable_value(value: &str) -> String {
    if value.contains('-') && !value.contains('T') {
        return format!("{}TZZ:ZZ", value);
    }
    value.to_string()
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
    file.write(config)?;
    Ok(line.to_string())
}

/// `None` leaves a field alone; a `clear_*` flag empties it.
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
    let task_indent = line::indent(original_line);

    let (indent, trimmed) = line::split_indent(original_line);
    let bullet = line::bullet_marker(trimmed).unwrap_or("*");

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
        let body_end = Outline::of(&file.lines).end(file.line_nr - 1);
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

    file.write(config)?;

    task.raw = new_line;
    Ok(task)
}

/// The state word swapped where it stands, or written just past the marker when the
/// bullet has none. Nothing else on the line moves.
fn line_with_state(config: &AgendaConfig, line: &str, new_state: &str) -> String {
    if let Some(found) = written_state(config, line) {
        return format!(
            "{}{}{}",
            &line[..found.range.start],
            new_state,
            &line[found.range.end..]
        );
    }
    match line::state_slot(line) {
        Some(at) => format!("{}{} {}", &line[..at], new_state, &line[at..]),
        None => line.to_string(),
    }
}

/// Tags a `change` adds and removes, each as one token of the line.
#[derive(Debug, Default, Clone, Copy)]
pub struct TagChange<'a> {
    pub add: &'a [String],
    pub remove: &'a [String],
}

impl TagChange<'_> {
    pub fn is_empty(&self) -> bool {
        self.add.is_empty() && self.remove.is_empty()
    }

    /// Refused before anything is written: a state is not a tag (`--state`
    /// sets it), and a name `#` would not read back as itself is not one.
    pub fn check(&self, config: &AgendaConfig) -> Result<(), String> {
        for name in self.add.iter().chain(self.remove) {
            if !TAG_NAME_RE.is_match(name) {
                return Err(format!("{} is not a tag name", name));
            }
            if config.is_valid_state(name) {
                return Err(format!("{} is a state, not a tag; use --state", name));
            }
        }
        if let Some(both) = self.add.iter().find(|name| self.remove.contains(name)) {
            return Err(format!("--add-tag and --remove-tag both name {}", both));
        }
        Ok(())
    }
}

/// What one `change` edits on a task line. Every edit is a token edit, not a
/// re-render: an added tag goes at the end, a removed token takes one space
/// beside it, and nothing else on the line moves.
#[derive(Debug, Default)]
pub struct LineChange<'a> {
    pub state: Option<&'a str>,
    /// A key and its new value; `None` removes the property.
    pub property: Option<(&'a str, Option<&'a str>)>,
    pub tags: TagChange<'a>,
}

impl LineChange<'_> {
    fn applied_to(&self, config: &AgendaConfig, line: &str) -> String {
        let mut line = line.to_string();
        if let Some(state) = self.state {
            line = line_with_state(config, &line, state);
        }
        if let Some((key, value)) = self.property {
            line = match value {
                Some(value) => line::with_property(&line, key, value),
                None => line::without_property(&line, key),
            };
        }
        for tag in self.tags.remove {
            line = line::without_tag(&line, tag);
        }
        for tag in self.tags.add {
            line = line::with_tag(&line, tag);
        }
        line
    }
}

/// Every edit a `change` asks for, checked first, made on one load and written
/// once — a refusal leaves the file as it was, never half-changed.
pub fn task_change(
    config: &AgendaConfig,
    task_id: &str,
    change: &LineChange,
) -> Result<(), String> {
    change.tags.check(config)?;
    let mut file = TaskFileRef::load_task(config, task_id)?;
    file.lines[file.line_nr - 1] = change.applied_to(config, file.task_line());
    file.write(config)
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

    // Any bullet, not only a task: a destination is a path of plain bullets.
    if !line::is_bullet(file.task_line()) {
        return Err(format!("Target is not a bullet: {}", parent_id));
    }

    let parent_idx = file.line_nr - 1;
    let parent_indent = line::indent(file.task_line());
    let subtask_indent = child_indent(&file.lines, parent_idx, parent_indent, config);

    let indented_line = format!("{}{}", " ".repeat(subtask_indent), task_line);
    let insert_idx = subtask_insert_index(&file.lines, parent_idx);

    file.lines.insert(insert_idx, indented_line);
    file.write(config)?;

    Ok(format!("{}:{}", file.filename, insert_idx + 1))
}

fn capture_into_file(
    config: &AgendaConfig,
    filename: &str,
    task_line: String,
) -> Result<String, String> {
    let mut lines = config.source.read_lines(filename).unwrap_or_default();
    lines.push(task_line);

    config.source.write_file(filename, &lines_content(&lines))?;

    Ok(format!("{}:{}", filename, lines.len()))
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
    fn test_a_state_is_set_where_it_stands_or_after_the_marker() {
        let config = test_config();

        assert_eq!(
            line_with_state(&config, "  * TODO a #x", "DONE"),
            "  * DONE a #x"
        );
        assert_eq!(line_with_state(&config, "- a #x", "NEXT"), "- NEXT a #x");
        assert_eq!(
            line_with_state(&config, "- TODOLIST", "NEXT"),
            "- NEXT TODOLIST"
        );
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
    fn test_subtask_insert_index_counts_a_tab_as_indent() {
        let lines: Vec<String> = ["- p", "\t- a", "\t- b", "- q"]
            .iter()
            .map(|l| l.to_string())
            .collect();
        assert_eq!(subtask_insert_index(&lines, 0), 3);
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
    fn test_child_indent_matches_existing_child() {
        let config = AgendaConfig::new(PathBuf::from("."));
        // Parent already indents its child by 3; a new subtask copies that,
        // not the 2-space config fallback.
        let lines = vec![
            "* TODO parent".to_string(),
            "   * TODO existing child".to_string(),
        ];
        assert_eq!(child_indent(&lines, 0, 0, &config), 3);
    }

    #[test]
    fn test_child_indent_falls_back_to_config() {
        let config = AgendaConfig::new(PathBuf::from("."));
        // No child bullet to copy — a body line and a sibling are ignored — so
        // the fallback subtask_indent (2) applies.
        let lines = vec![
            "* TODO parent".to_string(),
            "    body prose, not a bullet".to_string(),
            "* TODO sibling".to_string(),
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
            "  * TODO parent".to_string(),
            "    * TODO child".to_string(),
            "      * TODO grandchild".to_string(),
        ];
        assert_eq!(child_indent(&lines, 0, 2, &config), 4);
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
            compute_parent(&test_config(), "f.md:6", &lines),
            Some("f.md:1".to_string())
        );
    }

    #[test]
    fn test_compute_parent_of_a_line_inside_code_is_none() {
        let lines = lines_of("- TODO parent\n  ```\n  - TODO example\n  ```");
        assert_eq!(compute_parent(&test_config(), "f.md:3", &lines), None);
    }

    #[test]
    fn test_body_end_includes_code_whatever_its_indent() {
        let lines =
            lines_of("- TODO task\n  ```\nflush left\n\n  ```\n  - TODO child\n- TODO next");
        assert_eq!(Outline::of(&lines).end(0), 6);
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
    fn test_child_indent_skips_bullets_inside_code() {
        let config = test_config();
        let lines = lines_of(
            "- TODO parent\n    ```\n        - fake bullet\n    ```\n    - TODO real child",
        );
        assert_eq!(child_indent(&lines, 0, 0, &config), 4);
    }

    #[test]
    fn test_subtask_insert_index_skips_code() {
        let lines = lines_of(
            "- TODO parent\n  - TODO child\n    ```\n# comment\n- bullet\n    ```\n- TODO sibling",
        );
        assert_eq!(subtask_insert_index(&lines, 0), 6);
    }
}
