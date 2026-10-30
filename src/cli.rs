use crate::bullet::{
    ChildPosition, bullet_add, bullet_append_to_file, bullet_by_address, bullet_by_uid, bullet_set,
};
use crate::bullet_search::search_bullets;
use crate::config::AgendaConfig;
use crate::date::resolve_date;
use crate::file_move::{dir_move, file_move};
use crate::files::{
    Swap, content_as_written, content_sha256, file_content_create, file_content_delete,
    file_content_ensure, file_content_get, file_content_put_bytes, file_content_read_bytes,
    file_content_set, file_content_swap, files_list,
};
use crate::index::{IndexRoot, IndexTarget, index_task, index_vault};
use crate::links::{backlinks, bullet_backlinks, file_references, resolve_link, vault_links};
use crate::query::{
    GrepStrategy, QueryContext, analyze_query, filter_tasks_in, parse_query, strategy_regex,
};
use crate::repository::{MarkdownTaskRepository, task_address_by_uid};
use crate::search::search_text;
use crate::source::VaultSource;
use crate::task::task_capture;
use crate::task::task_change_property;
use crate::task::task_change_state;
use crate::task::task_parent_get;
use crate::task::tasks_sort;
use crate::task::{TagChange, task_change_tags};
use crate::task::{
    Task, TaskFields, task_at, task_get_by_id, task_get_direct_children, task_line_set,
    task_set_fields, tasks_attach_ancestors, tasks_resolve_trees,
};
use clap::Parser;
use clap::Subcommand;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "agenda-core")]
pub struct Args {
    #[command(subcommand)]
    pub command: Commands,

    #[arg(short, long)]
    pub vault_dir: Option<String>,

    /// Read the vault's content from here instead of from a directory: a JSON
    /// object of vault-relative path → file content. Read-only: a write command
    /// given `--input` is refused.
    #[arg(long, allow_hyphen_values = true)]
    pub input: Option<String>,

    /// Some files' content handed in over the vault directory, a JSON object of
    /// vault-relative path → content: what a client holds and has not written
    /// yet. Every read sees it in place of the disk's copy.
    #[arg(long, allow_hyphen_values = true)]
    pub overlay: Option<String>,

    /// Runs a write command into the overlay instead of the vault, and answers
    /// the files it changed. Needs `--overlay`, which may be `{}`.
    #[arg(long)]
    pub no_write: bool,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// The tasks a query matches — every task, with no query.
    Get {
        #[arg(long, num_args = 1..)]
        sort: Option<Vec<String>>,
        #[arg(long)]
        include_children: bool,
        #[arg(long)]
        include_ancestors: bool,
        #[arg(long, allow_hyphen_values = true)]
        query: Option<String>,
        #[arg(long)]
        include_body: bool,
    },
    /// One task, by its address or by its durable `@id(...)`.
    Task {
        #[arg(short, long)]
        task_id: Option<String>,
        /// Resolves a task by its durable `@id(...)` rather than by its
        /// `path:line` address, which changes whenever a line moves above it.
        /// The one way to find *the same task* in a vault that has been edited.
        #[arg(long)]
        uid: Option<String>,
    },
    /// The tasks directly under a task, optionally narrowed by a query.
    Children {
        #[arg(short, long)]
        task_id: Option<String>,
        #[arg(long, allow_hyphen_values = true)]
        query: Option<String>,
    },
    /// The task a task sits under.
    Parent {
        #[arg(short, long)]
        task_id: Option<String>,
    },
    /// How a query is read: its syntax tree, the grep strategy and its regex.
    QueryDebug {
        #[arg(long, allow_hyphen_values = true)]
        query: Option<String>,
    },
    Set {
        #[arg(short, long)]
        id: Option<String>,
        /// Names the task by its durable `@id(...)` instead of its address, so a
        /// write reaches the same task after lines above it have moved.
        #[arg(long)]
        uid: Option<String>,
        // allow_hyphen_values: these carry raw markdown written by the user. A
        // task line and most body lines open with the "- " bullet, so without
        // this clap rejects the value as an unknown flag.
        #[arg(short, long, allow_hyphen_values = true)]
        line: Option<String>,
        #[arg(short, long, allow_hyphen_values = true)]
        title: Option<String>,
        #[arg(short, long)]
        state: Option<String>,
        #[arg(long, num_args = 1..)]
        property: Option<Vec<String>>,
        #[arg(long, num_args = 1..)]
        tag: Option<Vec<String>>,
        #[arg(long)]
        remove_tags: bool,
        #[arg(long)]
        remove_properties: bool,
        #[arg(short, long, allow_hyphen_values = true)]
        body: Option<String>,
    },
    Change {
        #[arg(short, long)]
        task_id: Option<String>,
        /// Names the task by its durable `@id(...)` instead of its address, as
        /// `set --uid` does.
        #[arg(long)]
        uid: Option<String>,
        #[arg(short, long)]
        state: Option<String>,
        #[arg(long, num_args = 1..=2)]
        property: Option<Vec<String>>,
        /// Appends ` #TAG` at the end of the line, unless the line carries it.
        /// Repeatable.
        #[arg(long)]
        add_tag: Vec<String>,
        /// Removes every `#TAG` and one space beside it. Repeatable.
        #[arg(long)]
        remove_tag: Vec<String>,
    },
    Capture {
        #[arg(long, allow_hyphen_values = true)]
        title: String,
        #[arg(long)]
        target: Option<String>,
        /// The bullet to capture under, named by its `@id`. An address moves
        /// when a line above it does; an id does not.
        #[arg(long)]
        target_uid: Option<String>,
        #[arg(long)]
        state: Option<String>,
        #[arg(long, num_args = 1..)]
        property: Option<Vec<String>>,
        #[arg(long, num_args = 1..)]
        tag: Option<Vec<String>>,
    },
    /// Lists every markdown file in the vault, as vault-relative paths.
    Files {},
    /// Every note with its tags, and every link from one file to another.
    Links {},
    /// Every bullet in another file that links to this one — or, with `--uid`,
    /// every bullet elsewhere pointing at that bullet — with its ancestors and
    /// its subtree.
    Backlinks {
        #[arg(long, required_unless_present = "uid", conflicts_with = "uid")]
        path: Option<String>,
        #[arg(long)]
        uid: Option<String>,
    },
    /// Where one link, as written in a file, lands.
    ResolveLink {
        /// The file the link is written in.
        #[arg(long)]
        from: String,
        /// The link as written: `[[name]]` or `[label](path)`.
        #[arg(long, allow_hyphen_values = true)]
        link: String,
    },
    /// Reads a whole vault file, verbatim.
    FileGet {
        #[arg(long)]
        path: String,
    },
    /// Ensures a vault file exists (creating it empty when missing) and reads
    /// it — opening a note that should exist to type into without erroring.
    FileEnsure {
        #[arg(long)]
        path: String,
    },
    /// Writes a whole vault file from raw stdin bytes (binary-safe), creating
    /// it when missing — for images and other binaries too large to pass as an
    /// argument.
    FilePut {
        #[arg(long)]
        path: String,
    },
    /// Writes a vault file's raw bytes to stdout (binary-safe), for serving an
    /// image back to a client.
    FileBytes {
        #[arg(long)]
        path: String,
    },
    /// Removes one vault file. A directory or a missing file is refused.
    FileDelete {
        #[arg(long)]
        path: String,
    },
    /// Moves one vault file and rewrites every link that landed on it. A
    /// folder, a missing file and a taken `--to` are refused.
    FileMove {
        #[arg(long)]
        from: String,
        #[arg(long)]
        to: String,
        /// Answer the link edits without writing anything.
        #[arg(long)]
        dry_run: bool,
    },
    /// Moves one vault folder, everything in it, and rewrites every link that
    /// landed on a file in it. A file, a missing folder, a taken `--to` and a
    /// `--to` inside `--from` are refused.
    DirMove {
        #[arg(long)]
        from: String,
        #[arg(long)]
        to: String,
        /// Answer the link edits without writing anything.
        #[arg(long)]
        dry_run: bool,
    },
    /// What deleting a file would break: the files and bullets linking to it,
    /// and the lines elsewhere showing one of its bullets.
    FileReferences {
        #[arg(long)]
        path: String,
    },
    /// Replaces a whole vault file's content (creating it when missing).
    /// `--content` omitted writes an empty file.
    FileSet {
        #[arg(long)]
        path: String,
        // allow_hyphen_values: the content is raw markdown, whose lines open
        // with the "- " bullet.
        #[arg(long, allow_hyphen_values = true)]
        content: Option<String>,
        /// Write only over the content whose `sha256` `file-get` answered; a file
        /// that changed since, or is gone, is left alone and answers 409.
        #[arg(long)]
        expect_sha256: Option<String>,
        /// Write only if there is no file there; one that exists is left alone
        /// and answers 409.
        #[arg(long)]
        expect_absent: bool,
    },
    /// Resolves one bullet — task or not — by its durable id or its address:
    /// where it is, its text, its subtree, and the task on it if it is one.
    ///
    /// A `--uid` nothing wears answers `"bullet": null` with code 200. A portal
    /// whose source is gone is drawn as removed, which is an answer and not an
    /// error; the clients turn every `code >= 400` into an error message.
    Bullet {
        #[arg(long)]
        uid: Option<String>,
        #[arg(long)]
        address: Option<String>,
    },
    /// Rewrites the bullet wearing `--uid`: its text, its subtree, or both.
    /// The write behind a portal. Answers the bullet as `bullet` would, re-read.
    BulletSet {
        #[arg(long)]
        uid: String,
        // allow_hyphen_values: both are user markdown, and a subtree opens with
        // the "- " bullet.
        #[arg(long, allow_hyphen_values = true)]
        text: Option<String>,
        #[arg(long, allow_hyphen_values = true)]
        body: Option<String>,
    },
    /// Puts one bullet line under the bullet wearing `--uid`, as its first or
    /// last child (`last` when not given) — or, with `--file` instead, at the
    /// top level after the file's last line. Answers the new bullet as `bullet`
    /// would, re-read.
    BulletAdd {
        #[arg(long)]
        uid: Option<String>,
        #[arg(long)]
        file: Option<String>,
        // allow_hyphen_values: the text is user markdown.
        #[arg(long, allow_hyphen_values = true)]
        text: String,
        // A plain string, not a clap enum: a value clap refuses exits 2 with
        // empty stdout, and errors here are JSON.
        #[arg(long)]
        position: Option<String>,
    },
    /// Every line containing this exact text, as `{ address, text }`. Lines in
    /// fenced code are skipped. A reverse lookup for a client that has the
    /// literal — what references this bullet — with no meaning attached here.
    Search {
        // allow_hyphen_values: the text is whatever the caller is looking for.
        #[arg(long, allow_hyphen_values = true)]
        text: String,
    },
    /// Every bullet holding every word of `--text` — its line or its continuation,
    /// case-insensitive, letters as written — with its place in the outline: path,
    /// trail and where the words are. Best first, at most `--limit` (50).
    SearchBullets {
        // allow_hyphen_values: the text is whatever the caller is looking for.
        #[arg(long, allow_hyphen_values = true)]
        text: String,
        #[arg(long)]
        limit: Option<usize>,
    },
    /// Reads a written date expression ("next friday", "today+3") as a date.
    /// Touches no vault.
    Date {
        // allow_hyphen_values: an expression may open with one ("-1 day").
        #[arg(long, allow_hyphen_values = true)]
        expr: String,
    },
    /// Emits the whole effective config — the built-in defaults with the vault's
    /// own `.agenda/config.json` applied over them.
    Config {},
    /// Emits the vault's state vocabulary: `{ "states": [...], "done": [...] }`.
    States {},
    /// Gives every task in the vault a durable `@id(...)`, and reissues any id
    /// two tasks share. Running it twice changes nothing.
    ///
    /// With a root (`--task-id`, `--uid`, or `--file`), it gives that one bullet
    /// an id instead, answering `{ "uid": ..., "written": ... }`. `--path a.b`
    /// walks child indexes down from the root.
    Index {
        #[arg(long)]
        task_id: Option<String>,
        #[arg(long)]
        uid: Option<String>,
        #[arg(long)]
        file: Option<String>,
        #[arg(long)]
        path: Option<String>,
    },
}

fn command_writes(command: &Commands) -> bool {
    matches!(
        command,
        Commands::Set { .. }
            | Commands::Change { .. }
            | Commands::Capture { .. }
            | Commands::FileEnsure { .. }
            | Commands::FilePut { .. }
            | Commands::FileSet { .. }
            | Commands::FileDelete { .. }
            | Commands::FileMove { .. }
            | Commands::DirMove { .. }
            | Commands::Index { .. }
            | Commands::BulletSet { .. }
            | Commands::BulletAdd { .. }
    )
}

/// The writes that can run into an overlay: those editing lines of files that
/// exist or are created by the edit. Moving, deleting and whole-file writes are
/// the client's own business, and a whole-vault index is not an edit to show.
fn command_writes_lines(command: &Commands) -> bool {
    match command {
        Commands::Set { .. }
        | Commands::Change { .. }
        | Commands::Capture { .. }
        | Commands::BulletSet { .. }
        | Commands::BulletAdd { .. } => true,
        Commands::Index {
            task_id, uid, file, ..
        } => task_id.is_some() || uid.is_some() || file.is_some(),
        _ => false,
    }
}

fn build_config(args: &Args) -> Result<AgendaConfig, String> {
    if args.overlay.is_some() {
        return build_overlay_config(args);
    }
    if args.no_write {
        return Err("--no-write needs --overlay (it may be {})".to_string());
    }
    let Some(input) = &args.input else {
        return AgendaConfig::load(get_vault_dir(args));
    };

    if args.vault_dir.is_some() {
        return Err("--input and --vault-dir name two different vaults".to_string());
    }
    if command_writes(&args.command) {
        return Err("--input is read-only".to_string());
    }

    let files: BTreeMap<String, String> = serde_json::from_str(input)
        .map_err(|e| format!("--input must be a JSON object of path to content: {}", e))?;

    Ok(AgendaConfig::from_content(files))
}

fn build_overlay_config(args: &Args) -> Result<AgendaConfig, String> {
    let overlay = args.overlay.as_deref().unwrap_or("{}");
    if args.input.is_some() {
        return Err("--input and --overlay name two different vaults".to_string());
    }
    if command_writes(&args.command) {
        if !command_writes_lines(&args.command) {
            return Err("this command cannot run into an overlay; nothing was written".to_string());
        }
        // Without it the write would land the overlay's unwritten content on
        // disk, unchecked against what the disk holds now.
        if !args.no_write {
            return Err("a write command given --overlay needs --no-write".to_string());
        }
    }

    let files: BTreeMap<String, String> = serde_json::from_str(overlay)
        .map_err(|e| format!("--overlay must be a JSON object of path to content: {}", e))?;

    AgendaConfig::load_with_overlay(get_vault_dir(args), files)
}

/// Under `--no-write`, the answer of a write that went through says what it
/// would have written: every file it changed, as it was and as it is now.
fn with_changed_files(config: &AgendaConfig, mut answer: Value) -> Value {
    let VaultSource::Overlay(overlay) = &config.source else {
        return answer;
    };
    let refused = answer["code"].as_u64().is_some_and(|code| code >= 400);
    if refused {
        return answer;
    }
    let files: serde_json::Map<String, Value> = overlay
        .changes()
        .into_iter()
        .map(|change| {
            let before_sha256 = change.before.as_deref().map(content_sha256);
            let file = json!({
                "before": change.before,
                "beforeSha256": before_sha256,
                "after": change.after,
            });
            (change.path, file)
        })
        .collect();
    if let Some(object) = answer.as_object_mut() {
        object.insert("files".to_string(), Value::Object(files));
    }
    answer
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

static PROP_ARG_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(\w+)\(([^)]+)\)").unwrap());

/// An argument in neither `key=value` nor `key(value)` form is skipped silently.
fn parse_property_args(property: &Option<Vec<String>>) -> HashMap<String, String> {
    let Some(props) = property else {
        return HashMap::new();
    };
    props
        .iter()
        .filter_map(|p| {
            if let Some((key, value)) = p.split_once('=') {
                return Some((key.to_string(), value.to_string()));
            }
            PROP_ARG_RE
                .captures(p)
                .map(|caps| (caps[1].to_string(), caps[2].to_string()))
        })
        .collect()
}

fn filter_by_query(
    config: &AgendaConfig,
    tasks: Vec<Task>,
    query: &Option<String>,
) -> Result<Vec<Task>, String> {
    let Some(query) = query else {
        return Ok(tasks);
    };
    let expr = parse_query(query).map_err(|e| e.to_string())?;
    let context = QueryContext::resolve(config, &expr);
    Ok(filter_tasks_in(&expr, &tasks, &context))
}

pub(crate) fn handle_get_by_id(config: &AgendaConfig, id: &str) -> Value {
    json!({ "task": task_at(config, id) })
}

fn handle_states(config: &AgendaConfig) -> Value {
    let done: Vec<&String> = config
        .states
        .iter()
        .filter(|s| config.is_done_state(s))
        .collect();
    json!({ "states": config.states, "done": done })
}

fn handle_config(config: &AgendaConfig) -> Value {
    json!({
        "code": 200,
        "vaultDir": config.vault_dir_string(),
        "states": config.states,
        "doneStates": config.done_states,
        "defaultState": config.default_state,
        "defaultFile": config.default_file_string(),
        "captureFile": config.capture_file,
        "sort": config.sort,
        "tabWidth": config.tab_width,
        "subtaskIndent": config.subtask_indent,
        "search": { "minLength": config.search_min_length },
    })
}

fn handle_index(config: &AgendaConfig) -> Value {
    match index_vault(config) {
        Ok(report) => json!({
            "code": 200,
            "written": report.written,
            "reassigned": report.reassigned,
            "tasks": report.tasks,
            "files": report.files,
        }),
        Err(error) => json!({ "code": 400, "error": error }),
    }
}

fn handle_index_target(config: &AgendaConfig, target: &IndexTarget) -> Value {
    match index_task(config, target) {
        Ok(report) => json!({
            "code": 200,
            "uid": report.uid,
            "written": report.written,
            "address": report.address,
            "text": report.text,
        }),
        Err(error) => json!({ "code": 400, "error": error }),
    }
}

fn index_target(
    task_id: &Option<String>,
    uid: &Option<String>,
    file: &Option<String>,
    path: &Option<String>,
) -> Result<Option<IndexTarget>, String> {
    let roots: Vec<IndexRoot> = [
        task_id.as_ref().map(|a| IndexRoot::Address(a.clone())),
        uid.as_ref().map(|u| IndexRoot::Uid(u.clone())),
        file.as_ref().map(|f| IndexRoot::File(f.clone())),
    ]
    .into_iter()
    .flatten()
    .collect();

    if roots.len() > 1 {
        return Err("--task-id, --uid and --file name three different roots".to_string());
    }
    let Some(root) = roots.into_iter().next() else {
        if path.is_some() {
            return Err("--path needs --task-id, --uid or --file".to_string());
        }
        return Ok(None);
    };

    let path = crate::bullet::parse_path(path.as_deref().unwrap_or(""))?;
    Ok(Some(IndexTarget { root, path }))
}

fn handle_get_by_uid(config: &AgendaConfig, wanted: &str) -> Value {
    let task = task_address_by_uid(config, wanted).map(|address| task_get_by_id(config, &address));
    json!({ "task": task })
}

pub(crate) fn handle_task(
    config: &AgendaConfig,
    task_id: Option<&str>,
    uid: Option<&str>,
) -> Value {
    match (task_id, uid) {
        (Some(address), None) => handle_get_by_id(config, address),
        (None, Some(wanted)) => handle_get_by_uid(config, wanted),
        (Some(_), Some(_)) => {
            json!({"code": 400, "error": "--task-id and --uid name one task two ways; give one"})
        }
        (None, None) => json!({"code": 400, "error": "--task-id or --uid is required"}),
    }
}

/// Refused as JSON, not by clap: clap's refusal is an exit 2 with empty stdout.
fn required<'a>(flag: &str, value: &'a Option<String>) -> Result<&'a str, Value> {
    value
        .as_deref()
        .ok_or_else(|| json!({"code": 400, "error": format!("{} is required", flag)}))
}

fn handle_get_parent(config: &AgendaConfig, child_id: &str) -> Value {
    json!({ "task": task_parent_get(config, child_id) })
}

fn handle_get_parent_children(
    config: &AgendaConfig,
    parent_id: &str,
    query: &Option<String>,
) -> Value {
    let tasks = task_get_direct_children(config, parent_id);
    match filter_by_query(config, tasks, query) {
        Ok(tasks) => json!(tasks),
        Err(e) => json!({"code": 400, "error": e}),
    }
}

fn sort_or_default(config: &AgendaConfig, tasks: &mut [Task], sort: &Option<Vec<String>>) {
    tasks_sort(config, tasks, sort.as_deref().unwrap_or(&[]));
}

fn handle_query_debug(config: &AgendaConfig, query: &str) -> Value {
    match parse_query(query) {
        Ok(expr) => {
            let strategy = analyze_query(&expr);
            let regex = strategy_regex(&strategy, &config.states);
            json!({
                "ast": expr,
                "strategy": strategy,
                "regex": regex,
            })
        }
        Err(e) => json!({"code": 400, "error": e.to_string()}),
    }
}

pub(crate) fn handle_get_filtered_tasks(
    config: &AgendaConfig,
    query: &Option<String>,
    sort: &Option<Vec<String>>,
    include_children: bool,
    include_ancestors: bool,
    include_body: bool,
) -> Value {
    let repo = MarkdownTaskRepository::new(config.clone());

    let query_expr = match query.as_ref().map(|q| parse_query(q)) {
        Some(Ok(expr)) => Some(expr),
        Some(Err(e)) => return json!({"code": 400, "error": e.to_string()}),
        None => None,
    };

    let strategy = match &query_expr {
        Some(expr) => analyze_query(expr),
        None => GrepStrategy::All,
    };

    let mut tasks = repo
        .load_tasks_for_query(&strategy, include_body)
        .or_else(|_| repo.load_all_tasks(include_body))
        .unwrap_or_default();

    sort_or_default(config, &mut tasks, sort);

    if let Some(expr) = &query_expr {
        tasks = filter_tasks_in(expr, &tasks, &QueryContext::resolve(config, expr));
    }

    if include_children {
        tasks = tasks_resolve_trees(config, tasks);
    }

    if include_ancestors {
        tasks = tasks_attach_ancestors(config, tasks);
    }

    json!(tasks)
}

fn target_address(
    config: &AgendaConfig,
    id: Option<&str>,
    uid: Option<&str>,
) -> Result<String, Value> {
    match (id, uid) {
        (Some(_), Some(_)) => {
            Err(json!({"code": 400, "error": "An address and --uid both name a task; give one"}))
        }
        (Some(id), None) => Ok(id.to_string()),
        (None, Some(uid)) => match task_address_by_uid(config, uid) {
            Some(address) => Ok(address),
            None => Err(
                json!({"code": 404, "error": format!("No task with id {}; nothing was written", uid)}),
            ),
        },
        (None, None) => Err(
            json!({"code": 400, "error": "Missing required argument: an address (--id, --task-id) or --uid"}),
        ),
    }
}

pub(crate) fn handle_set(
    config: &AgendaConfig,
    id: Option<&str>,
    uid: Option<&str>,
    line: Option<&str>,
    fields: &TaskFields,
) -> Value {
    let has_fields = fields.any_set();

    if line.is_some() && has_fields {
        return json!({"code": 400, "error": "Cannot use --line with field arguments (--title, --state, --property, --tag, --body). They are mutually exclusive."});
    }

    let resolved = match target_address(config, id, uid) {
        Ok(address) => address,
        Err(refusal) => return refusal,
    };
    let id = resolved.as_str();

    if let Some(line) = line {
        return match task_line_set(config, id, line) {
            Ok(res) => json!({"code": 200, "newLine": res}),
            Err(e) => json!({"code": 400, "error": e}),
        };
    }

    if !has_fields {
        return json!({"code": 400, "error": "Either --line or at least one field argument (--title, --state, --property, --tag, --body) is required."});
    }

    // Re-read: `task_set_fields`'s task has no body or children, and a client
    // caching it would think the task has no subtasks.
    match task_set_fields(config, id, fields) {
        Ok(_) => {
            json!({"code": 200, "message": "task updated", "task": task_get_by_id(config, id)})
        }
        Err(e) => json!({"code": 400, "error": e}),
    }
}

pub(crate) fn handle_change(
    config: &AgendaConfig,
    task_id: Option<&str>,
    uid: Option<&str>,
    state: Option<&str>,
    property: Option<&Vec<String>>,
    tags: &TagChange,
) -> Value {
    if let Err(e) = tags.check(config) {
        return json!({"code": 400, "error": e});
    }
    let resolved = match target_address(config, task_id, uid) {
        Ok(address) => address,
        Err(refusal) => return refusal,
    };
    let task_id = resolved.as_str();
    if let Some(s) = state
        && let Err(e) = task_change_state(config, task_id, s)
    {
        return json!({"code": 400, "error": e});
    }
    if let Some(prop) = property {
        let key = &prop[0];
        let value = prop.get(1).map(|s| s.as_str());
        if let Err(e) = task_change_property(config, task_id, key, value) {
            return json!({"code": 400, "error": e});
        }
    }
    if !tags.is_empty()
        && let Err(e) = task_change_tags(config, task_id, tags)
    {
        return json!({"code": 400, "error": e});
    }
    let updated = task_get_by_id(config, task_id);
    json!({"code": 200, "task": updated})
}

fn handle_capture(
    config: &AgendaConfig,
    title: &str,
    target: Option<&str>,
    target_uid: Option<&str>,
    state: Option<&str>,
    property: &Option<Vec<String>>,
    tag: &Option<Vec<String>>,
) -> Value {
    if target.is_some() && target_uid.is_some() {
        return json!({"code": 400, "error": "--target and --target-uid name two different places"});
    }

    // Resolved here rather than inside the capture: what an id names is a bullet's
    // *current* address, and that is the only thing the write below can use.
    let resolved = match target_uid {
        None => None,
        Some(uid) => match crate::bullet::bullet_line_by_uid(config, uid) {
            Some((filename, index)) => Some(format!("{}:{}", filename, index + 1)),
            None => return json!({"code": 400, "error": format!("No bullet wears @id({})", uid)}),
        },
    };

    let target = resolved
        .as_deref()
        .unwrap_or_else(|| target.unwrap_or(&config.capture_file));
    let tags: Vec<String> = tag.as_ref().map(|t| t.to_vec()).unwrap_or_default();
    let properties = parse_property_args(property);

    match task_capture(config, title, target, state, &properties, &tags) {
        Ok(task_id) => json!({
            "code": 200,
            "message": "task captured",
            "taskId": task_id,
            "task": task_get_by_id(config, &task_id),
        }),
        Err(e) => json!({"code": 400, "error": e}),
    }
}

fn handle_bullet(config: &AgendaConfig, uid: Option<&str>, address: Option<&str>) -> Value {
    match (uid, address) {
        (Some(_), Some(_)) => {
            json!({"code": 400, "error": "--uid and --address name two different bullets"})
        }
        (Some(uid), None) => json!({"code": 200, "bullet": bullet_by_uid(config, uid)}),
        (None, Some(address)) => match bullet_by_address(config, address) {
            Ok(bullet) => json!({"code": 200, "bullet": bullet}),
            Err(error) => json!({"code": 400, "error": error}),
        },
        (None, None) => json!({"code": 400, "error": "Either --uid or --address is required"}),
    }
}

fn handle_bullet_set(
    config: &AgendaConfig,
    uid: &str,
    text: Option<&str>,
    body: Option<&str>,
) -> Value {
    if text.is_none() && body.is_none() {
        return json!({"code": 400, "error": "Either --text or --body is required"});
    }
    match bullet_set(config, uid, text, body) {
        Ok(bullet) => json!({"code": 200, "bullet": bullet}),
        Err(error) => json!({"code": 400, "error": error}),
    }
}

fn handle_bullet_add(
    config: &AgendaConfig,
    uid: Option<&str>,
    file: Option<&str>,
    text: &str,
    position: Option<&str>,
) -> Value {
    let position = match position {
        None | Some("last") => ChildPosition::Last,
        Some("first") => ChildPosition::First,
        Some(other) => {
            let error = format!("--position is first or last, not {}", other);
            return json!({"code": 400, "error": error});
        }
    };
    let added = match (uid, file, position) {
        (Some(uid), None, _) => bullet_add(config, uid, text, position),
        (None, Some(file), ChildPosition::Last) => bullet_append_to_file(config, file, text),
        (None, Some(_), ChildPosition::First) => {
            Err("--file adds at the end; --position first needs --uid".to_string())
        }
        (Some(_), Some(_), _) => Err("--uid and --file name two different places".to_string()),
        (None, None, _) => Err("Either --uid or --file is required".to_string()),
    };
    match added {
        Ok(bullet) => json!({"code": 200, "bullet": bullet}),
        Err(error) => json!({"code": 400, "error": error}),
    }
}

fn handle_search_bullets(config: &AgendaConfig, text: &str, limit: Option<usize>) -> Value {
    match search_bullets(config, text, limit.unwrap_or(50)) {
        Ok(found) => json!({
            "code": 200,
            "query": found.query,
            "tooShort": found.too_short,
            "truncated": found.truncated,
            "matches": found.matches,
        }),
        Err(error) => json!({"code": 500, "error": error}),
    }
}

fn handle_search(config: &AgendaConfig, text: &str) -> Value {
    json!({"code": 200, "matches": search_text(config, text)})
}

fn handle_files(config: &AgendaConfig) -> Value {
    json!({"code": 200, "files": files_list(config)})
}

fn handle_links(config: &AgendaConfig) -> Value {
    let found = vault_links(config);
    json!({"code": 200, "notes": found.notes, "links": found.links})
}

fn handle_file_get(config: &AgendaConfig, path: &str) -> Value {
    match file_content_get(config, path) {
        Ok(content) => file_content_answer(path, content),
        Err(e) => json!({"code": 400, "error": e}),
    }
}

fn file_content_answer(path: &str, content: String) -> Value {
    json!({"code": 200, "path": path, "sha256": content_sha256(&content), "content": content})
}

fn handle_file_ensure(config: &AgendaConfig, path: &str) -> Value {
    match file_content_ensure(config, path) {
        Ok(content) => file_content_answer(path, content),
        Err(e) => json!({"code": 400, "error": e}),
    }
}

/// What a `file-set` may write over.
pub(crate) enum Expect<'a> {
    Anything,
    Sha256(&'a str),
    Absent,
}

/// Answers the `sha256` of what was written — the content as it is on disk —
/// so a client can hold it as its base without reading the file back.
pub(crate) fn handle_file_set(
    config: &AgendaConfig,
    path: &str,
    content: Option<&str>,
    expect: Expect,
) -> Value {
    let content = content.unwrap_or("");
    let outcome = match expect {
        Expect::Anything => file_content_set(config, path, content).map(|()| Swap::Written),
        Expect::Sha256(expected) => file_content_swap(config, path, content, expected),
        Expect::Absent => file_content_create(config, path, content),
    };
    match (outcome, expect) {
        (Ok(Swap::Written), _) => json!({
            "code": 200,
            "message": "file written",
            "path": path,
            "sha256": content_sha256(&content_as_written(content)),
        }),
        (Ok(Swap::MovedOn), Expect::Absent) => {
            json!({"code": 409, "error": format!("{} already exists", path)})
        }
        (Ok(Swap::MovedOn), _) => {
            json!({"code": 409, "error": format!("{} changed since it was read", path)})
        }
        (Err(e), _) => json!({"code": 400, "error": e}),
    }
}

fn handle_file_delete(config: &AgendaConfig, path: &str) -> Value {
    match file_content_delete(config, path) {
        Ok(()) => json!({"code": 200, "message": "file deleted", "path": path}),
        Err(e) => json!({"code": 400, "error": e}),
    }
}

fn handle_file_put(config: &AgendaConfig, path: &str) -> CliOutput {
    use std::io::Read;
    let mut bytes = Vec::new();
    if let Err(e) = std::io::stdin().read_to_end(&mut bytes) {
        return CliOutput::Json(json!({"code": 400, "error": format!("Cannot read stdin: {}", e)}));
    }
    match file_content_put_bytes(config, path, &bytes) {
        Ok(()) => CliOutput::Json(json!({"code": 200, "message": "file written", "path": path})),
        Err(e) => CliOutput::Json(json!({"code": 400, "error": e})),
    }
}

fn handle_file_bytes(config: &AgendaConfig, path: &str) -> CliOutput {
    match file_content_read_bytes(config, path) {
        Ok(bytes) => CliOutput::Bytes(bytes),
        Err(e) => CliOutput::Error(e),
    }
}

/// An unresolved date is `"date": null`, not an error: the caller keeps what
/// the user typed.
fn handle_date(expr: &str) -> Value {
    json!({"code": 200, "input": expr, "date": resolve_date(expr)})
}

/// A binary read failure has no JSON envelope for a client to read, so it must
/// exit nonzero.
pub enum CliOutput {
    Json(Value),
    Bytes(Vec<u8>),
    Error(String),
}

/// Invoked with exactly this and nothing else, the arguments are read from
/// stdin instead of argv.
pub const ARGS_STDIN_FLAG: &str = "--args-stdin";

pub fn args_from_json(raw: &str) -> Result<Vec<String>, String> {
    let parsed: Value = serde_json::from_str(raw)
        .map_err(|e| format!("{ARGS_STDIN_FLAG}: stdin is not valid JSON: {e}"))?;

    let items = parsed
        .as_array()
        .ok_or_else(|| format!("{ARGS_STDIN_FLAG}: expected a JSON array of strings"))?;

    let mut args = Vec::with_capacity(items.len());
    for item in items {
        let text = item.as_str().ok_or_else(|| {
            format!("{ARGS_STDIN_FLAG}: every argument must be a string, got {item}")
        })?;
        args.push(text.to_string());
    }
    Ok(args)
}

/// Stdin exists because the kernel caps one argument at ~128 KB
/// (`MAX_ARG_STRLEN`) and a task body can exceed it. `file-put` is refused:
/// it already reads its bytes from stdin.
fn read_args() -> Result<Args, String> {
    let argv: Vec<String> = std::env::args().collect();

    if argv.len() != 2 || argv[1] != ARGS_STDIN_FLAG {
        return parsed(Args::try_parse());
    }

    let mut raw = String::new();
    std::io::stdin()
        .read_to_string(&mut raw)
        .map_err(|e| format!("{ARGS_STDIN_FLAG}: could not read stdin: {e}"))?;

    let mut full = vec![argv[0].clone()];
    full.extend(args_from_json(&raw)?);

    let args = parsed(Args::try_parse_from(full))?;

    if matches!(args.command, Commands::FilePut { .. }) {
        return Err(format!(
            "{ARGS_STDIN_FLAG} cannot carry `file-put`: its bytes come from stdin too"
        ));
    }

    Ok(args)
}

/// A rejected command line is a 400 like any other refusal; asking for help or the
/// version still prints it, as every CLI does.
fn parsed(result: Result<Args, clap::Error>) -> Result<Args, String> {
    result.map_err(|e| match e.kind() {
        clap::error::ErrorKind::DisplayHelp
        | clap::error::ErrorKind::DisplayVersion
        | clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => e.exit(),
        _ => clap_message(&e.to_string()),
    })
}

fn clap_message(rendered: &str) -> String {
    let first = rendered.lines().next().unwrap_or_default();
    first.strip_prefix("error: ").unwrap_or(first).to_string()
}

pub fn get_output() -> CliOutput {
    match read_args() {
        Ok(args) => output_for(&args),
        Err(message) => CliOutput::Json(json!({"code": 400, "error": message})),
    }
}

/// What one invocation answers, once its arguments are parsed.
pub fn output_for(args: &Args) -> CliOutput {
    let config = match build_config(args) {
        Ok(config) => config,
        Err(message) => return CliOutput::Json(json!({"code": 400, "error": message})),
    };

    // Binary I/O is handled apart from the JSON dispatch below: its output is
    // not a `Value`, and its input (for `FilePut`) is stdin, not an argument.
    match &args.command {
        Commands::FilePut { path } => return handle_file_put(&config, path),
        Commands::FileBytes { path } => return handle_file_bytes(&config, path),
        _ => {}
    }

    let value = match &args.command {
        Commands::Get {
            sort,
            include_children,
            include_ancestors,
            query,
            include_body,
        } => handle_get_filtered_tasks(
            &config,
            query,
            sort,
            *include_children,
            *include_ancestors,
            *include_body,
        ),
        Commands::Task { task_id, uid } => handle_task(&config, task_id.as_deref(), uid.as_deref()),
        Commands::Children { task_id, query } => match required("--task-id", task_id) {
            Ok(parent_id) => handle_get_parent_children(&config, parent_id, query),
            Err(refusal) => refusal,
        },
        Commands::Parent { task_id } => match required("--task-id", task_id) {
            Ok(child_id) => handle_get_parent(&config, child_id),
            Err(refusal) => refusal,
        },
        Commands::QueryDebug { query } => match required("--query", query) {
            Ok(query) => handle_query_debug(&config, query),
            Err(refusal) => refusal,
        },
        Commands::Set {
            id,
            uid,
            line,
            title,
            state,
            property,
            tag,
            remove_tags,
            remove_properties,
            body,
        } => {
            let properties = parse_property_args(property);
            // `Some` exactly when the flag was given, empty map or not: whether a
            // field was *asked for* is what decides the `--line` conflict, and a
            // `--property` clap could not parse is still an asked-for field.
            let fields = TaskFields {
                title: title.as_deref(),
                state: state.as_deref(),
                properties: property.as_ref().map(|_| &properties),
                tags: tag.as_deref(),
                clear_tags: *remove_tags,
                clear_properties: *remove_properties,
                body: body.as_deref(),
            };
            handle_set(
                &config,
                id.as_deref(),
                uid.as_deref(),
                line.as_deref(),
                &fields,
            )
        }
        Commands::Change {
            task_id,
            uid,
            state,
            property,
            add_tag,
            remove_tag,
        } => handle_change(
            &config,
            task_id.as_deref(),
            uid.as_deref(),
            state.as_deref(),
            property.as_ref(),
            &TagChange {
                add: add_tag,
                remove: remove_tag,
            },
        ),
        Commands::Capture {
            title,
            target,
            target_uid,
            state,
            property,
            tag,
        } => handle_capture(
            &config,
            title,
            target.as_deref(),
            target_uid.as_deref(),
            state.as_deref(),
            property,
            tag,
        ),
        Commands::Bullet { uid, address } => {
            handle_bullet(&config, uid.as_deref(), address.as_deref())
        }
        Commands::BulletSet { uid, text, body } => {
            handle_bullet_set(&config, uid, text.as_deref(), body.as_deref())
        }
        Commands::BulletAdd {
            uid,
            file,
            text,
            position,
        } => handle_bullet_add(
            &config,
            uid.as_deref(),
            file.as_deref(),
            text,
            position.as_deref(),
        ),
        Commands::Search { text } => handle_search(&config, text),
        Commands::SearchBullets { text, limit } => handle_search_bullets(&config, text, *limit),
        Commands::Files {} => handle_files(&config),
        Commands::Links {} => handle_links(&config),
        Commands::Backlinks {
            path: Some(path), ..
        } => {
            json!({"code": 200, "path": path, "backlinks": backlinks(&config, path)})
        }
        Commands::Backlinks { uid: Some(uid), .. } => {
            json!({"code": 200, "uid": uid, "backlinks": bullet_backlinks(&config, uid)})
        }
        Commands::Backlinks { .. } => {
            json!({"code": 400, "error": "backlinks needs --path or --uid"})
        }
        Commands::ResolveLink { from, link } => match resolve_link(&config, from, link) {
            Some(found) => json!({"code": 200, "to": found.to, "resolved": found.resolved}),
            None => json!({"code": 400, "error": format!("Not a link to a file: {}", link)}),
        },
        Commands::FileGet { path } => handle_file_get(&config, path),
        Commands::FileEnsure { path } => handle_file_ensure(&config, path),
        Commands::FileSet {
            path,
            content,
            expect_sha256,
            expect_absent,
        } => match (expect_sha256.as_deref(), *expect_absent) {
            (Some(_), true) => json!({
                "code": 400,
                "error": "--expect-sha256 and --expect-absent expect two different files; give one",
            }),
            (Some(expected), false) => {
                handle_file_set(&config, path, content.as_deref(), Expect::Sha256(expected))
            }
            (None, true) => handle_file_set(&config, path, content.as_deref(), Expect::Absent),
            (None, false) => handle_file_set(&config, path, content.as_deref(), Expect::Anything),
        },
        Commands::FileDelete { path } => handle_file_delete(&config, path),
        Commands::FileMove { from, to, dry_run } => match file_move(&config, from, to, *dry_run) {
            Ok(edits) => {
                json!({"code": 200, "from": from, "to": to, "dryRun": dry_run, "edits": edits})
            }
            Err(e) => json!({"code": 400, "error": e}),
        },
        Commands::DirMove { from, to, dry_run } => match dir_move(&config, from, to, *dry_run) {
            Ok(edits) => {
                json!({"code": 200, "from": from, "to": to, "dryRun": dry_run, "edits": edits})
            }
            Err(e) => json!({"code": 400, "error": e}),
        },
        Commands::FileReferences { path } => {
            let found = file_references(&config, path);
            json!({"code": 200, "path": found.path, "files": found.files, "portals": found.portals})
        }
        // Handled above, before this JSON dispatch, because their output is not
        // a `Value`.
        Commands::FilePut { .. } | Commands::FileBytes { .. } => unreachable!(),
        Commands::Date { expr } => handle_date(expr),
        Commands::States {} => handle_states(&config),
        Commands::Config {} => handle_config(&config),
        Commands::Index {
            task_id,
            uid,
            file,
            path,
        } => match index_target(task_id, uid, file, path) {
            Ok(Some(target)) => handle_index_target(&config, &target),
            Ok(None) => handle_index(&config),
            Err(error) => json!({ "code": 400, "error": error }),
        },
    };

    if args.no_write && command_writes(&args.command) {
        return CliOutput::Json(with_changed_files(&config, value));
    }
    CliOutput::Json(value)
}

#[cfg(test)]
mod args_stdin_tests {
    use super::args_from_json;

    #[test]
    fn test_args_from_json_reads_an_array_of_strings() {
        let args = args_from_json(r#"["set","--id","a.md:1","--body","- hi"]"#).unwrap();
        assert_eq!(args, vec!["set", "--id", "a.md:1", "--body", "- hi"]);
    }

    #[test]
    fn test_args_from_json_keeps_quotes_backslashes_and_newlines() {
        let args =
            args_from_json(r#"["set","--body","- const re = /\\d+/g;\n- say(\"hi\")"]"#).unwrap();
        assert_eq!(args[2], "- const re = /\\d+/g;\n- say(\"hi\")");
    }

    #[test]
    fn test_args_from_json_accepts_an_empty_argument() {
        // An empty string is a real argument — the old string protocol dropped it.
        let args = args_from_json(r#"["file-set","--path","a.md","--content",""]"#).unwrap();
        assert_eq!(args.len(), 5);
        assert_eq!(args[4], "");
    }

    #[test]
    fn test_args_from_json_accepts_an_empty_array() {
        assert_eq!(args_from_json("[]").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn test_args_from_json_rejects_a_non_array() {
        let err = args_from_json(r#"{"args":["get"]}"#).unwrap_err();
        assert!(err.contains("expected a JSON array"), "{}", err);
    }

    #[test]
    fn test_args_from_json_rejects_a_non_string_argument() {
        let err = args_from_json(r#"["get","--sort",3]"#).unwrap_err();
        assert!(err.contains("must be a string"), "{}", err);
    }

    #[test]
    fn test_args_from_json_rejects_malformed_json() {
        let err = args_from_json("[\"get\"").unwrap_err();
        assert!(err.contains("not valid JSON"), "{}", err);
    }
}

#[cfg(test)]
mod rejected_args_tests {
    use super::{Args, parsed};
    use clap::Parser;

    #[test]
    fn a_mistyped_flag_is_a_message_not_an_exit() {
        let rejected = parsed(Args::try_parse_from(["agenda-core", "get", "--bogus"]));
        assert_eq!(rejected.unwrap_err(), "unexpected argument '--bogus' found");
    }
}
