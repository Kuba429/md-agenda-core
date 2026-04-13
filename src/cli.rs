use crate::backlinks::run as run_backlinks;
use crate::config::AgendaConfig;
use crate::fs_utils::file_lines_get;
use crate::grep::task_state_next;
use crate::grep::task_state_prev;
use crate::repository::MarkdownTaskRepository;
use crate::task::task_add;
use crate::task::task_capture;
use crate::task::task_change_property;
use crate::task::task_change_state;
use crate::task::task_parent_get;
use crate::task::tasks_filter_by_property;
use crate::task::tasks_filter_by_states;
use crate::task::tasks_filter_by_states_included;
use crate::task::tasks_filter_by_tag;
use crate::task::{
    task_filename_get, task_get_by_id, task_line_get, task_line_set, tasks_get,
    tasks_group_by_property, Task,
};
use crate::task::{tasks_sort, tasks_sort_by};
use clap::Parser;
use clap::Subcommand;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "agenda-core")]
pub struct Args {
    #[command(subcommand)]
    pub command: Commands,

    #[arg(short, long)]
    pub vault_dir: Option<String>,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    Get {
        #[arg(short, long)]
        group: Option<String>,
        #[arg(short, long)]
        task_id: Option<String>,
        #[arg(long)]
        next_state: Option<String>,
        #[arg(long)]
        previous_state: Option<String>,
        #[arg(long)]
        parent_of: Option<String>,
        #[arg(long)]
        tag: Option<String>,
        #[arg(long, num_args = 1..)]
        property: Option<Vec<String>>,
        #[arg(long, num_args = 1..)]
        exclude_state: Option<Vec<String>>,
        #[arg(long, num_args = 1..)]
        state: Option<Vec<String>>,
        #[arg(long, num_args = 1..)]
        sort: Option<Vec<String>>,
        #[arg(long)]
        ancestors: bool,
        #[arg(long)]
        include_children: bool,
    },
    Set {
        #[arg(short, long)]
        id: Option<String>,
        #[arg(short, long)]
        line: Option<String>,
    },
    Add {
        #[arg(short, long)]
        content: String,
        #[arg(short, long)]
        task_id: Option<String>,
    },
    Change {
        #[arg(short, long)]
        task_id: String,
        #[arg(short, long)]
        state: Option<String>,
        #[arg(long, num_args = 1..=2)]
        property: Option<Vec<String>>,
    },
    Backlinks {
        #[arg(index = 1)]
        target: Option<String>,
    },
    Capture {
        #[arg(short, long)]
        content: String,
        #[arg(short, long)]
        target: String,
        #[arg(short, long)]
        state: Option<String>,
        #[arg(long, num_args = 1..)]
        property: Option<Vec<String>>,
        #[arg(long, num_args = 1..)]
        tag: Option<Vec<String>>,
    },
}

fn get_vault_dir(args: &Args) -> PathBuf {
    if let Some(ref dir) = args.vault_dir {
        PathBuf::from(dir)
    } else if let Ok(dir) = std::env::var("AGENDA_VAULT_DIR") {
        PathBuf::from(dir)
    } else {
        PathBuf::from(".")
    }
}

pub fn get_output() -> Value {
    let args = Args::parse();
    let config = AgendaConfig::new(get_vault_dir(&args));

    match &args.command {
        Commands::Get {
            group,
            task_id,
            next_state,
            previous_state,
            parent_of,
            tag,
            property,
            exclude_state,
            state,
            sort,
            ancestors,
            include_children,
        } => {
            fn get_task_ancestors(config: &AgendaConfig, task_id: &str) -> Vec<Task> {
                let mut ancestors: Vec<Task> = vec![];
                let mut current_id = task_id.to_string();
                let mut visited = std::collections::HashSet::new();

                loop {
                    if visited.contains(&current_id) {
                        break;
                    }
                    visited.insert(current_id.clone());

                    let task = task_get_by_id(&config, &current_id);
                    ancestors.insert(0, task.clone());

                    let filename = task_filename_get(&current_id);
                    let line_nr = task_line_get(&current_id);
                    let lines = file_lines_get(&filename);
                    let current_indent = if line_nr > 0 && line_nr <= lines.len() {
                        lines[line_nr - 1].chars().take_while(|c| *c == ' ').count()
                    } else {
                        0
                    };

                    if current_indent == 0 {
                        break;
                    }

                    let mut found_parent = false;
                    for i in (0..(line_nr - 1)).rev() {
                        let line = &lines[i];
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        if trimmed.starts_with('#') {
                            break;
                        }
                        let indent = line.chars().take_while(|c| *c == ' ').count();
                        if indent < current_indent {
                            let parent_task_id = format!("{}:{}", filename, i + 1);
                            let lt = line.trim_start();
                            if lt.starts_with("- ") || lt.starts_with("* ") || lt.starts_with("+ ")
                            {
                                current_id = parent_task_id;
                                found_parent = true;
                                break;
                            }
                        }
                    }

                    if !found_parent {
                        break;
                    }
                }

                ancestors
            }

            fn get_task_children(config: &AgendaConfig, task_id: &str) -> Vec<Task> {
                use crate::task::Task;

                let filename = task_filename_get(task_id);
                let full_path = config.vault_dir.join(&filename);
                let line_nr = task_line_get(task_id);
                let lines = file_lines_get(full_path.to_string_lossy().as_ref());

                if line_nr == 0 || line_nr > lines.len() {
                    return vec![];
                }

                let current_line = &lines[line_nr - 1];
                let current_indent = current_line.chars().take_while(|c| *c == ' ').count();

                let mut children = vec![];
                let mut i = line_nr;

                while i < lines.len() {
                    let next_line = &lines[i];
                    let trimmed = next_line.trim();

                    if trimmed.starts_with('#') {
                        break;
                    }

                    if !trimmed.starts_with("- ")
                        && !trimmed.starts_with("* ")
                        && !trimmed.starts_with("+ ")
                    {
                        i += 1;
                        continue;
                    }

                    let next_indent = next_line.chars().take_while(|c| *c == ' ').count();
                    if next_indent <= current_indent {
                        break;
                    }

                    if !trimmed.contains("#TODO")
                        && !trimmed.contains("#IN_PROGRESS")
                        && !trimmed.contains("#DONE")
                        && !trimmed.contains("#NEXT")
                        && !trimmed.contains("#WAIT")
                        && !trimmed.contains("#LATER")
                    {
                        i += 1;
                        continue;
                    }

                    let child_id = format!("{}:{}", filename, i + 1);
                    let child = Task::from_string(next_line, &child_id);
                    let grandchildren = get_task_children(config, &child_id);
                    children.push(Task {
                        children: grandchildren,
                        ..child
                    });

                    i += 1;
                }

                children
            }

            if *ancestors && task_id.is_none() {
                let repo = MarkdownTaskRepository::new(config.clone());
                let include_states: Option<HashSet<String>> =
                    state.as_ref().map(|s| s.iter().cloned().collect());
                let exclude_states: Option<HashSet<String>> =
                    exclude_state.as_ref().map(|s| s.iter().cloned().collect());
                let filter_tag = tag.as_deref();
                let filter_property = property.as_ref().map(|prop| {
                    let parts: Vec<&str> = prop.iter().map(|s| s.as_str()).collect();
                    let full = parts.first().map(|s| *s).unwrap();
                    let kv: Vec<&str> = full.splitn(2, '=').collect();
                    let key = kv[0];
                    let value = if kv.len() > 1 { Some(kv[1]) } else { None };
                    (key, value)
                });

                let tasks = repo
                    .load_tasks_with_filter(
                        include_states.as_ref(),
                        exclude_states.as_ref(),
                        filter_tag,
                        filter_property,
                    )
                    .unwrap_or_default();

                let tasks_with_root: Vec<Task> = tasks
                    .iter()
                    .map(|t| {
                        let chain = get_task_ancestors(&config, &t.id);
                        chain.into_iter().next().unwrap_or(t.clone())
                    })
                    .collect();

                json!({ "tasks": tasks_with_root })
            } else if let Some(id) = task_id {
                if *ancestors {
                    let mut ancestors: Vec<Task> = vec![];
                    let mut current_id = id.to_string();
                    let mut visited = std::collections::HashSet::new();

                    loop {
                        if visited.contains(&current_id) {
                            break;
                        }
                        visited.insert(current_id.clone());

                        let task = task_get_by_id(&config, &current_id);
                        ancestors.insert(0, task.clone());

                        let filename = task_filename_get(&current_id);
                        let line_nr = task_line_get(&current_id);
                        let lines = file_lines_get(&filename);
                        let current_indent = if line_nr > 0 && line_nr <= lines.len() {
                            lines[line_nr - 1].chars().take_while(|c| *c == ' ').count()
                        } else {
                            0
                        };

                        if current_indent == 0 {
                            break;
                        }

                        let mut found_parent = false;
                        for i in (0..(line_nr - 1)).rev() {
                            let line = &lines[i];
                            let trimmed = line.trim();
                            if trimmed.is_empty() {
                                continue;
                            }
                            if trimmed.starts_with('#') {
                                break;
                            }
                            let indent = line.chars().take_while(|c| *c == ' ').count();
                            if indent < current_indent {
                                let parent_task_id = format!("{}:{}", filename, i + 1);
                                let lt = line.trim_start();
                                if lt.starts_with("- ")
                                    || lt.starts_with("* ")
                                    || lt.starts_with("+ ")
                                {
                                    current_id = parent_task_id;
                                    found_parent = true;
                                    break;
                                }
                            }
                        }

                        if !found_parent {
                            break;
                        }
                    }

                    json!({ "task": ancestors.into_iter().next().unwrap_or_else(|| task_get_by_id(&config, id)) })
                } else {
                    json!({ "task": task_get_by_id(&config, id) })
                }
            } else if let Some(group) = group {
                let mut tasks = tasks_get(&config);
                if let Some(sort_criteria) = sort {
                    tasks_sort_by(&mut tasks, sort_criteria);
                } else {
                    tasks_sort(&mut tasks);
                }
                match group.as_str() {
                    "date" => json!(tasks_group_by_property(&tasks, "scheduled")),
                    "tag" => json!(tasks_group_by_property(&tasks, "tag")),
                    _ => json!(tasks_group_by_property(&tasks, &group)),
                }
            } else if let Some(next_state) = next_state {
                serde_json::Value::String(task_state_next(next_state))
            } else if let Some(previous_state) = previous_state {
                serde_json::Value::String(task_state_prev(previous_state))
            } else if let Some(child_id) = parent_of {
                json!({ "task": task_parent_get(&config, child_id.to_string()) })
            } else {
                let repo = MarkdownTaskRepository::new(config.clone());

                let include_states: Option<HashSet<String>> = state
                    .as_ref()
                    .map(|states| states.iter().cloned().collect());

                let exclude_states: Option<HashSet<String>> = exclude_state
                    .as_ref()
                    .map(|states| states.iter().cloned().collect());

                let filter_tag = tag.as_deref();
                let filter_property = property.as_ref().map(|prop| {
                    let parts: Vec<&str> = prop.iter().map(|s| s.as_str()).collect();
                    let full = parts.first().map(|s| *s).unwrap();
                    let kv: Vec<&str> = full.splitn(2, '=').collect();
                    let key = kv[0];
                    let value = if kv.len() > 1 { Some(kv[1]) } else { None };
                    (key, value)
                });

                let tasks = repo
                    .load_tasks_with_filter(
                        include_states.as_ref(),
                        exclude_states.as_ref(),
                        filter_tag,
                        filter_property,
                    )
                    .unwrap_or_default();

                let mut tasks = tasks;
                if let Some(sort_criteria) = sort {
                    tasks_sort_by(&mut tasks, sort_criteria);
                } else {
                    tasks_sort(&mut tasks);
                }

                if filter_tag.is_none() && filter_property.is_none() {
                    if let Some(states) = exclude_state {
                        tasks = tasks_filter_by_states(&tasks, &states);
                    }
                    if let Some(states) = state {
                        tasks = tasks_filter_by_states_included(&tasks, &states);
                    }
                    if let Some(tag) = tag {
                        tasks = tasks_filter_by_tag(&tasks, &tag);
                    }
                    if let Some(prop) = property {
                        let prop_parts: Vec<&str> = prop.iter().map(|s| s.as_str()).collect();
                        let key = prop_parts.first().map(|s| *s);
                        let value = if prop_parts.len() > 1 {
                            Some(prop_parts[1])
                        } else {
                            None
                        };
                        tasks = tasks_filter_by_property(&tasks, key.unwrap(), value);
                    }
                }

                if *include_children {
                    let mut tasks_with_children: Vec<Task> = vec![];

                    for mut task in tasks {
                        task.children = vec![];
                        let children = get_task_children(&config, &task.id);
                        task.children = children;
                        tasks_with_children.push(task);
                    }

                    fn collect_all_child_ids(task: &Task) -> std::collections::HashSet<String> {
                        let mut ids = std::collections::HashSet::new();
                        for child in &task.children {
                            ids.insert(child.id.clone());
                            let child_ids = collect_all_child_ids(child);
                            ids.extend(child_ids);
                        }
                        ids
                    }

                    let mut non_roots: std::collections::HashSet<String> =
                        std::collections::HashSet::new();
                    for task in &tasks_with_children {
                        let child_ids = collect_all_child_ids(task);
                        non_roots.extend(child_ids);
                    }

                    let final_tasks: Vec<Task> = tasks_with_children
                        .into_iter()
                        .filter(|t| !non_roots.contains(&t.id))
                        .collect();

                    json!(final_tasks)
                } else {
                    json!(tasks)
                }
            }
        }
        Commands::Set { id, line } => {
            let res = task_line_set(
                id.as_ref().unwrap().to_string(),
                line.as_ref().unwrap().to_string(),
            );
            json!({"code":200, "newLine": res})
        }
        Commands::Add { content, task_id } => {
            task_add(&config, content, task_id.as_deref());
            json!({"code":200, "message":"task added"})
        }
        Commands::Change {
            task_id,
            state,
            property,
        } => {
            if let Some(state) = state {
                let _ = task_change_state(task_id, state);
            }
            if let Some(prop) = property {
                let key = &prop[0];
                let value = if prop.len() > 1 { Some(&prop[1]) } else { None };
                let _ = task_change_property(task_id, key, value.cloned().as_deref());
            }

            json!({"code":200, "message":"task changed"})
        }
        Commands::Backlinks { target } => {
            run_backlinks(&config, target.as_deref());
            json!({"code":200, "message":"backlinks generated"})
        }
        Commands::Capture {
            content,
            target,
            state,
            property,
            tag,
        } => {
            let tags: Vec<String> = tag.as_ref().map(|t| t.to_vec()).unwrap_or_default();
            let properties: std::collections::HashMap<String, String> = property
                .as_ref()
                .map(|props| {
                    props
                        .iter()
                        .filter_map(|p| {
                            if p.contains('=') {
                                let kv: Vec<&str> = p.splitn(2, '=').collect();
                                if kv.len() == 2 {
                                    return Some((kv[0].to_string(), kv[1].to_string()));
                                }
                            } else if p.contains('(') && p.contains(')') {
                                let re = regex::Regex::new(r"(\w+)\(([^)]+)\)").unwrap();
                                if let Some(caps) = re.captures(p) {
                                    return Some((caps[1].to_string(), caps[2].to_string()));
                                }
                            }
                            None
                        })
                        .collect()
                })
                .unwrap_or_default();

            match task_capture(
                &config,
                &content,
                &target,
                state.as_deref(),
                &properties,
                &tags,
            ) {
                Ok(task_id) => json!({"code":200, "message":"task captured", "taskId": task_id}),
                Err(e) => json!({"code":400, "error": e}),
            }
        }
    }
}
