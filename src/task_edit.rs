//! The writes to a task line: `set` re-renders it, `change` edits its tokens,
//! `capture` adds one. Each is load, edit, commit on `OutlinedFile`.

use crate::config::AgendaConfig;
use crate::grep::TaskAddress;
use crate::line;
use crate::outlined_file::OutlinedFile;
use crate::repository::load_at;
use crate::task::{Task, has_state, written_state};
use once_cell::sync::Lazy;
use regex::Regex;

static TAG_NAME_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\w|-)+$").unwrap());
static PROPERTY_ARG_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(?:(\w+)=(.*)|(\w+)\(([^)]*)\))$").unwrap());

/// One `--property` argument, `key=value` or `key(value)`: what `set` and
/// `capture` write as `@key(value)`. Anything else is refused, never skipped.
pub(crate) fn parse_property_arg(arg: &str) -> Result<(String, String), String> {
    let found = PROPERTY_ARG_RE
        .captures(arg)
        .ok_or_else(|| format!("--property {} is neither key=value nor key(value)", arg))?;
    let key = found.get(1).or(found.get(3)).unwrap().as_str();
    let value = found.get(2).or(found.get(4)).unwrap().as_str();
    Ok((key.to_string(), value.to_string()))
}

/// Refuses an address that no longer holds a task: a stale address once
/// gave a plain bullet a whole task body as its subtree.
fn load_task_at(
    config: &AgendaConfig,
    task_id: &TaskAddress,
) -> Result<(OutlinedFile, usize), String> {
    let (file, index) = load_at(config, task_id)?;
    if !has_state(config, file.line(index)) {
        return Err(format!(
            "No task at {} any more — the file has changed; nothing was written",
            task_id
        ));
    }
    Ok((file, index))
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

pub fn task_line_set(
    config: &AgendaConfig,
    id: &TaskAddress,
    line: &str,
) -> Result<String, String> {
    let (mut file, index) = load_task_at(config, id)?;
    file.replace_line(index, line.to_string());
    file.commit(&config.source)?;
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
    task_id: &TaskAddress,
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

    let (mut file, index) = load_task_at(config, task_id)?;

    let original_line = file.line(index);

    let (indent, trimmed) = line::split_indent(original_line);
    let bullet = line::bullet_marker(trimmed).unwrap_or("*");

    let mut task = Task::from_string(config, original_line, &task_id.to_string());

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

    file.replace_line(index, new_line.clone());

    if let Some(body_content) = body {
        file.set_body_at_tab_width(index, body_content, config.tab_width as usize);
        task.body = body_content.to_string();
    }

    file.commit(&config.source)?;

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
    task_id: &TaskAddress,
    change: &LineChange,
) -> Result<(), String> {
    change.tags.check(config)?;
    if let Some(state) = change.state.filter(|state| !config.is_valid_state(state)) {
        return Err(format!("Invalid state: {}", state));
    }
    let (mut file, index) = load_task_at(config, task_id)?;
    file.replace_line(index, change.applied_to(config, file.line(index)));
    file.commit(&config.source)
}

pub fn task_capture(
    config: &AgendaConfig,
    task_title: &str,
    target: &str,
    state: Option<&str>,
    properties: &std::collections::HashMap<String, String>,
    tags: &[String],
) -> Result<TaskAddress, String> {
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

    // A target ending in `:<line>` is a bullet's address; otherwise it's a filename,
    // which may hold a `:` of its own (`2026-10-17 10:00.md`).
    let line = target.rsplit_once(':').map(|(_, line)| line);
    if line.is_some_and(|line| !line.is_empty() && line.bytes().all(|b| b.is_ascii_digit())) {
        capture_as_subtask(config, &TaskAddress::parse(target)?, &task_line)
    } else {
        capture_into_file(config, target, task_line)
    }
}

fn capture_as_subtask(
    config: &AgendaConfig,
    parent_id: &TaskAddress,
    task_line: &str,
) -> Result<TaskAddress, String> {
    let (mut file, parent_idx) = load_at(config, parent_id)
        .map_err(|_| format!("Parent bullet not found: {}", parent_id))?;

    // Any bullet, not only a task: a destination is a path of plain bullets.
    if !line::is_bullet(file.line(parent_idx)) {
        return Err(format!("Target is not a bullet: {}", parent_id));
    }

    let subtask_indent = file.child_indent(parent_idx, config.subtask_indent as usize);
    let indented_line = format!("{}{}", " ".repeat(subtask_indent), task_line);
    let insert_idx = file.insert_after_subtree(parent_idx, indented_line);
    file.commit(&config.source)?;

    Ok(TaskAddress {
        file: parent_id.file.clone(),
        line: insert_idx + 1,
    })
}

fn capture_into_file(
    config: &AgendaConfig,
    filename: &str,
    task_line: String,
) -> Result<TaskAddress, String> {
    let mut file = OutlinedFile::load(&config.source, filename);
    let line_idx = file.append_line(task_line);
    file.commit(&config.source)?;

    Ok(TaskAddress {
        file: filename.to_string(),
        line: line_idx + 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn test_config() -> AgendaConfig {
        AgendaConfig::new(PathBuf::from("."))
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
}
