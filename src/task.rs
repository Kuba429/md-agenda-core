use crate::code_block::code_lines;
use crate::config::AgendaConfig;
use crate::fs_utils::lines_content;
use crate::grep::{TaskAddress, tasks_grep};
use crate::query::GrepStrategy;
use crate::repository::TaskRepository;
use indexmap::IndexMap;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

static TAG_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"#(\w|-)+").unwrap());
pub static HEADING_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(?m)\s*#+\s").unwrap());
pub static IS_ONLY_META_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?m)^\s*((@\w+\(.*\)|#\w+)(\s+|$))+$").unwrap());
pub static PROP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"@(\w+)\(([^)]*)\)").unwrap());
static TAG_NAME_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\w|-)+$").unwrap());
pub static INLINE_CODE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"`[^`]*`").unwrap());

/// The line with its inline code blanked byte for byte: what an annotation is
/// read from, so `` `#x` `` and `` `@k(v)` `` stay text and every range found
/// still indexes the line as written.
fn without_inline_code(line: &str) -> String {
    let mut prose = line.to_string();
    for code in INLINE_CODE_RE.find_iter(line) {
        prose.replace_range(code.range(), &" ".repeat(code.len()));
    }
    prose
}

/// An `@key(value)` written on a line, outside inline code.
struct WrittenProperty<'a> {
    range: std::ops::Range<usize>,
    key: &'a str,
    value: &'a str,
}

/// Every property on a line, in order — never one inside inline code.
fn written_properties(line: &str) -> Vec<WrittenProperty<'_>> {
    let prose = without_inline_code(line);
    PROP_RE
        .captures_iter(&prose)
        .map(|found| {
            let whole = found.get(0).unwrap();
            let key = found.get(1).unwrap();
            let value = found.get(2).unwrap();
            WrittenProperty {
                range: whole.range(),
                key: &line[key.range()],
                value: &line[value.range()],
            }
        })
        .collect()
}

/// Where each `#tag` sits in `text`. A tag starts the line or follows whitespace, and ends
/// the line or meets whitespace or closing punctuation, so `x.org/#a` and `a#b` are text.
pub fn tag_ranges(text: &str) -> Vec<std::ops::Range<usize>> {
    TAG_RE
        .find_iter(text)
        .filter(|found| {
            let opens = text[..found.start()]
                .chars()
                .next_back()
                .is_none_or(char::is_whitespace);
            let closes = text[found.end()..]
                .chars()
                .next()
                .is_none_or(|c| c.is_whitespace() || ".,;:!?)]".contains(c));
            opens && closes
        })
        .map(|found| found.range())
        .collect()
}

/// A `#tag` written on a line: where it sits, and its name without the `#`.
struct WrittenTag<'a> {
    range: std::ops::Range<usize>,
    name: &'a str,
}

/// Every tag on a line, in order — never one inside inline code, where
/// `` `#x` `` is text. The code is blanked byte for byte, so the ranges still
/// index the line as written.
fn written_tags(line: &str) -> Vec<WrittenTag<'_>> {
    let prose = without_inline_code(line);
    tag_ranges(&prose)
        .into_iter()
        .map(|range| WrittenTag {
            name: &line[range.start + 1..range.end],
            range,
        })
        .collect()
}

/// The first tag `config.states` recognises; never "any uppercase tag", which
/// made `#TODOLIST` a state.
pub fn state_tag(config: &AgendaConfig, line: &str) -> Option<String> {
    written_tags(line)
        .into_iter()
        .map(|tag| tag.name.to_string())
        .find(|tag| config.is_valid_state(tag))
}

pub fn is_false(v: &bool) -> bool {
    !v
}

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
    /// Not in `properties`: there every client would draw it as a chip and
    /// `--remove-properties` would wipe it.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub uid: Option<String>,
    #[serde(skip_serializing_if = "is_false", default)]
    pub _ancestor: bool,
}

impl Task {
    pub fn tags_populate(&mut self, config: &AgendaConfig) {
        let mut state_taken = false;
        for written in written_tags(&self.raw) {
            let tag = written.name.to_string();
            // The first recognised state wins; a second is an ordinary tag.
            if !state_taken && config.is_valid_state(&tag) {
                state_taken = true;
                self.state = tag;
            } else {
                self.tags.push(tag);
            }
        }

        let mut props = IndexMap::new();
        for written in written_properties(&self.raw) {
            props.insert(written.key.to_string(), written.value.to_string());
        }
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

        let mut annotations: Vec<std::ops::Range<usize>> = written_tags(&line)
            .into_iter()
            .map(|tag| tag.range)
            .chain(written_properties(&line).into_iter().map(|prop| prop.range))
            .collect();
        annotations.sort_by_key(|range| range.start);
        let mut cleaned = String::new();
        let mut from = 0;
        for range in annotations {
            cleaned.push_str(&line[from..range.start]);
            from = range.end;
        }
        cleaned.push_str(&line[from..]);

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

pub fn task_at(config: &AgendaConfig, address: &str) -> Option<Task> {
    let file = TaskFileRef::load(config, address).ok()?;
    let line = file.task_line();
    let in_code = code_lines(&file.lines)[file.line_nr - 1];
    if in_code || !is_line_bullet(line) || !has_state(config, line) {
        return None;
    }
    Some(resolve_task_tree(config, address))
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

/// Exclusive end of the body starting at 0-based `body_start`. Trailing blank
/// lines belong to the file; fenced code is the task's whatever its indent.
/// The reader and `task_set_fields` must both use this, or a `--body` write
/// leaves orphaned lines behind.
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

/// Blank lines and flush-left code must not drag the dedent down to zero.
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

/// Copies an existing child's indent; `config.subtask_indent` only when there
/// is none.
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

    file.write(config)?;

    task.raw = new_line;
    Ok(task)
}

pub fn task_add(config: &AgendaConfig, title: &str, parent: Option<&str>) -> Result<(), String> {
    let line_to_insert = match crate::index::mint_id(config) {
        Some(uid) => format!(
            "* #{} {} @{}({})",
            config.default_state, title, ID_PROPERTY, uid
        ),
        None => format!("* #{} {}", config.default_state, title),
    };

    if let Some(parent_id) = parent {
        let mut file = TaskFileRef::load(config, parent_id)
            .map_err(|e| format!("failed to add subtask: {}", e))?;

        let parent_idx = file.line_nr - 1;
        let parent_indent = compute_line_indent(file.task_line());
        let subtask_indent = child_indent(&file.lines, parent_idx, parent_indent, config);

        let indented_line = format!("{}{}", " ".repeat(subtask_indent), line_to_insert);
        let insert_idx = subtask_insert_index(&file.lines, parent_idx, parent_indent);

        file.lines.insert(insert_idx, indented_line);
        file.write(config)
            .map_err(|e| format!("failed to add subtask: {}", e))
    } else {
        let agenda_file = config.default_file_relative();
        let mut lines = config.source.read_lines(&agenda_file).unwrap_or_default();
        lines.push(line_to_insert);
        config
            .source
            .write_file(&agenda_file, &lines_content(&lines))
            .map_err(|e| format!("failed to add task: {}", e))
    }
}

/// Matched as a whole tag: a substring match turns `#TODOLIST` into `#DONELIST`.
fn line_with_state(config: &AgendaConfig, line: &str, new_state: &str) -> String {
    let tags = written_tags(line);
    let existing = tags.iter().find(|tag| config.is_valid_state(tag.name));

    if let Some(found) = existing {
        return format!(
            "{}#{}{}",
            &line[..found.range.start],
            new_state,
            &line[found.range.end..]
        );
    }

    // No state yet: before the first tag, so the state reads first, or at the end.
    match tags.first() {
        Some(first) => {
            let pos = first.range.start;
            format!("{}#{} {}", &line[..pos], new_state, &line[pos..])
        }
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
    file.write(config)
}

/// Tags a `change` adds and removes, each as one token of the line.
#[derive(Debug, Default)]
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

/// A tag edit, not a re-render: an added tag goes at the end of the line, a
/// removed one takes one space beside it, and nothing else on the line moves.
pub fn task_change_tags(
    config: &AgendaConfig,
    task_id: &str,
    tags: &TagChange,
) -> Result<(), String> {
    tags.check(config)?;
    let mut file = TaskFileRef::load_task(config, task_id)?;

    let mut line = file.task_line().clone();
    for tag in tags.remove {
        line = line_without_tag(&line, tag);
    }
    for tag in tags.add {
        line = line_with_tag(&line, tag);
    }
    file.lines[file.line_nr - 1] = line;
    file.write(config)
}

fn carries_tag(line: &str, tag: &str) -> bool {
    written_tags(line).iter().any(|written| written.name == tag)
}

fn line_with_tag(line: &str, tag: &str) -> String {
    if carries_tag(line, tag) {
        return line.to_string();
    }
    if line.ends_with(' ') {
        return format!("{}#{}", line, tag);
    }
    format!("{} #{}", line, tag)
}

/// Every `#tag` written as this tag, whole — `#work` is not in `#work-life` —
/// with one space beside it.
fn line_without_tag(line: &str, tag: &str) -> String {
    let named = written_tags(line)
        .into_iter()
        .filter(|written| written.name == tag)
        .map(|written| written.range);
    line_without_tokens(line, named)
}

/// The line without these tokens, each with one space: the one before it, or
/// the one after it when it opens the line or follows other whitespace. A
/// token glued to a word goes alone, or the word would be glued to what
/// follows. Every other space stays.
fn line_without_tokens(line: &str, tokens: impl Iterator<Item = std::ops::Range<usize>>) -> String {
    let mut kept = String::new();
    let mut from = 0;
    for found in tokens {
        let before = &line[from..found.start];
        let (start, end) = if before.ends_with(' ') {
            (found.start - 1, found.end)
        } else if opens_a_word(&kept, before) && line[found.end..].starts_with(' ') {
            (found.start, found.end + 1)
        } else {
            (found.start, found.end)
        };
        kept.push_str(&line[from..start]);
        from = end;
    }
    kept.push_str(&line[from..]);
    kept
}

/// Whether what is kept so far, followed by `before`, ends where a word may
/// start: nothing yet, or whitespace.
fn opens_a_word(kept: &str, before: &str) -> bool {
    let preceding = if before.is_empty() { kept } else { before };
    preceding.is_empty() || preceding.ends_with(char::is_whitespace)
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

    let carried: Vec<std::ops::Range<usize>> = written_properties(content)
        .into_iter()
        .filter(|written| written.key == key)
        .map(|written| written.range)
        .collect();

    if let Some(val) = value {
        let written = format!("@{}({})", key, val);
        if !carried.is_empty() {
            new_content = String::new();
            let mut from = 0;
            for range in &carried {
                new_content.push_str(&content[from..range.start]);
                new_content.push_str(&written);
                from = range.end;
            }
            new_content.push_str(&content[from..]);
        } else if new_content.ends_with(' ') {
            new_content.push_str(&written);
        } else {
            new_content.push(' ');
            new_content.push_str(&written);
        }
    } else {
        new_content = line_without_tokens(content, carried.into_iter());
    }

    file.lines[file.line_nr - 1] = format!("{}{}", indent, new_content);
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
    if !is_line_bullet(file.task_line()) {
        return Err(format!("Target is not a bullet: {}", parent_id));
    }

    let parent_idx = file.line_nr - 1;
    let parent_indent = compute_line_indent(file.task_line());
    let subtask_indent = child_indent(&file.lines, parent_idx, parent_indent, config);

    let indented_line = format!("{}{}", " ".repeat(subtask_indent), task_line);
    let insert_idx = subtask_insert_index(&file.lines, parent_idx, parent_indent);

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

    #[test]
    fn a_removed_tag_takes_exactly_one_space_wherever_it_sits() {
        assert_eq!(line_without_tag("- a #x b #TODO", "x"), "- a b #TODO");
        assert_eq!(line_without_tag("- a #TODO #x", "x"), "- a #TODO");
        assert_eq!(line_without_tag("#x #x #TODO a", "x"), "#TODO a");
        assert_eq!(line_without_tag("- a #x #x #TODO", "x"), "- a #TODO");
        assert_eq!(line_without_tag("- a#x #TODO", "x"), "- a#x #TODO");
        assert_eq!(line_without_tag("- a #xy #TODO", "x"), "- a #xy #TODO");
    }

    #[test]
    fn an_added_tag_keeps_the_line_as_it_ends() {
        assert_eq!(line_with_tag("- a #TODO", "x"), "- a #TODO #x");
        assert_eq!(line_with_tag("- a #TODO ", "x"), "- a #TODO #x");
        assert_eq!(line_with_tag("- a #TODO #xy", "x"), "- a #TODO #xy #x");
        assert_eq!(line_with_tag("- a #x #TODO", "x"), "- a #x #TODO");
    }

    fn test_config() -> AgendaConfig {
        AgendaConfig::new(PathBuf::from("."))
    }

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

    #[test]
    fn test_a_state_is_a_whole_tag() {
        let config = test_config();

        assert_eq!(state_tag(&config, "- a #TODOLIST"), None);

        let task = Task::from_string(&config, "- a #TODOLIST", "f.md:1");
        assert_eq!(task.state, "");
        assert_eq!(task.tags, vec!["TODOLIST"]);
    }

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
