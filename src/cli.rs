use crate::bullet::{
    BulletSet, ChildPosition, bullet_add, bullet_append_to_file, bullet_by_address,
    bullet_by_uid_hashed, bullet_set_expecting,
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
use crate::grep::TaskAddress;
use crate::index::task_wearing;
use crate::index::{IndexRoot, IndexTarget, index_task, index_vault};
use crate::links::{backlinks, bullet_backlinks, file_references, resolve_link, vault_links};
use crate::query::{Include, Query};
use crate::repository::MarkdownTaskRepository;
use crate::search::search_text;
use crate::source::VaultSource;
use crate::task_edit::{
    LineChange, TagChange, TaskFields, parse_property_arg, task_capture, task_change,
    task_line_set, task_set_fields,
};
use clap::Parser;
use clap::Subcommand;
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

/// One subcommand: its flags are the struct, and this is everything else about
/// it. A new command is a struct, a variant and an impl of this (or of
/// [`JsonCommand`]) — nothing elsewhere in this file.
pub trait Command {
    /// Whether it writes the vault. The source refuses what it cannot take;
    /// this only decides the flag combination `--overlay` needs (`--no-write`)
    /// and which answers carry `files`.
    fn writes(&self) -> bool;
    /// Whether it reads stdin itself, which `--args-stdin` then cannot carry.
    fn reads_stdin(&self) -> bool {
        false
    }
    fn output(&self, config: &AgendaConfig) -> CliOutput;
}

/// A command whose answer is JSON — every one but `file-bytes`.
pub trait JsonCommand {
    const WRITES: bool = false;
    const READS_STDIN: bool = false;
    fn run(&self, config: &AgendaConfig) -> Answer;
}

impl<T: JsonCommand> Command for T {
    fn writes(&self) -> bool {
        T::WRITES
    }

    fn reads_stdin(&self) -> bool {
        T::READS_STDIN
    }

    fn output(&self, config: &AgendaConfig) -> CliOutput {
        let result = self.run(config);
        let result = match T::WRITES {
            true => with_changed_files(config, result),
            false => result,
        };
        CliOutput::Json(answer(result))
    }
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// The tasks a query matches — every task, with no query.
    Get(GetArgs),
    /// One task, by its address or by its durable `@id(...)`.
    Task(TaskArgs),
    /// The tasks directly under a task, optionally narrowed by a query.
    Children(ChildrenArgs),
    /// The task a task sits under.
    Parent(ParentArgs),
    /// How a query is read: its syntax tree, the grep strategy and its regex.
    QueryDebug(QueryDebugArgs),
    Set(SetArgs),
    Change(ChangeArgs),
    Capture(CaptureArgs),
    /// Lists every markdown file in the vault, as vault-relative paths.
    Files(FilesArgs),
    /// Every note with its tags, and every link from one file to another.
    Links(LinksArgs),
    /// Every bullet in another file that links to this one — or, with `--uid`,
    /// every bullet elsewhere pointing at that bullet — with its ancestors and
    /// its subtree.
    Backlinks(BacklinksArgs),
    /// Where one link, as written in a file, lands.
    ResolveLink(ResolveLinkArgs),
    /// Reads a whole vault file, verbatim.
    FileGet(FileGetArgs),
    /// Ensures a vault file exists (creating it empty when missing) and reads
    /// it — opening a note that should exist to type into without erroring.
    FileEnsure(FileEnsureArgs),
    /// Writes a whole vault file from raw stdin bytes (binary-safe), creating
    /// it when missing — for images and other binaries too large to pass as an
    /// argument.
    FilePut(FilePutArgs),
    /// Writes a vault file's raw bytes to stdout (binary-safe), for serving an
    /// image back to a client.
    FileBytes(FileBytesArgs),
    /// Removes one vault file. A directory or a missing file is refused.
    FileDelete(FileDeleteArgs),
    /// Moves one vault file and rewrites every link that landed on it. A
    /// folder, a missing file and a taken `--to` are refused.
    FileMove(FileMoveArgs),
    /// Moves one vault folder, everything in it, and rewrites every link that
    /// landed on a file in it. A file, a missing folder, a taken `--to` and a
    /// `--to` inside `--from` are refused.
    DirMove(DirMoveArgs),
    /// What deleting a file would break: the files and bullets linking to it,
    /// and the lines elsewhere showing one of its bullets.
    FileReferences(FileReferencesArgs),
    /// Replaces a whole vault file's content (creating it when missing).
    /// `--content` omitted writes an empty file.
    FileSet(FileSetArgs),
    /// Resolves one bullet — task or not — by its durable id or its address:
    /// where it is, its text, its subtree, and the task on it if it is one.
    ///
    /// A `--uid` nothing wears answers `"bullet": null` with code 200. A portal
    /// whose source is gone is drawn as removed, which is an answer and not an
    /// error; the clients turn every `code >= 400` into an error message.
    Bullet(BulletArgs),
    /// Rewrites the bullet wearing `--uid`: its text, its subtree, or both.
    /// The write behind a portal. Answers the bullet as `bullet` would, re-read.
    BulletSet(BulletSetArgs),
    /// Puts one bullet line under the bullet wearing `--uid`, as its first or
    /// last child (`last` when not given) — or, with `--file` instead, at the
    /// top level after the file's last line. Answers the new bullet as `bullet`
    /// would, re-read.
    BulletAdd(BulletAddArgs),
    /// Every line containing this exact text, as `{ address, text }`. Lines in
    /// fenced code are skipped. A reverse lookup for a client that has the
    /// literal — what references this bullet — with no meaning attached here.
    Search(SearchArgs),
    /// Every bullet holding every word of `--text` — its line or its continuation,
    /// case-insensitive, letters as written — with its place in the outline: path,
    /// trail and where the words are. Best first, at most `--limit` (50).
    SearchBullets(SearchBulletsArgs),
    /// Reads a written date expression ("next friday", "today+3") as a date.
    /// Touches no vault.
    Date(DateArgs),
    /// Emits the whole effective config — the built-in defaults with the vault's
    /// own `.agenda/config.json` applied over them.
    Config(ConfigArgs),
    /// Emits the vault's state vocabulary: `{ "states": [...], "done": [...] }`.
    States(StatesArgs),
    /// Gives every task in the vault a durable `@id(...)`, and reissues any id
    /// two tasks share. Running it twice changes nothing.
    ///
    /// With a root (`--task-id`, `--uid`, or `--file`), it gives that one bullet
    /// an id instead, answering `{ "uid": ..., "written": ... }`. `--path a.b`
    /// walks child indexes down from the root.
    Index(IndexArgs),
}

impl Commands {
    pub fn command(&self) -> &dyn Command {
        match self {
            Commands::Get(command) => command,
            Commands::Task(command) => command,
            Commands::Children(command) => command,
            Commands::Parent(command) => command,
            Commands::QueryDebug(command) => command,
            Commands::Set(command) => command,
            Commands::Change(command) => command,
            Commands::Capture(command) => command,
            Commands::Files(command) => command,
            Commands::Links(command) => command,
            Commands::Backlinks(command) => command,
            Commands::ResolveLink(command) => command,
            Commands::FileGet(command) => command,
            Commands::FileEnsure(command) => command,
            Commands::FilePut(command) => command,
            Commands::FileBytes(command) => command,
            Commands::FileDelete(command) => command,
            Commands::FileMove(command) => command,
            Commands::DirMove(command) => command,
            Commands::FileReferences(command) => command,
            Commands::FileSet(command) => command,
            Commands::Bullet(command) => command,
            Commands::BulletSet(command) => command,
            Commands::BulletAdd(command) => command,
            Commands::Search(command) => command,
            Commands::SearchBullets(command) => command,
            Commands::Date(command) => command,
            Commands::Config(command) => command,
            Commands::States(command) => command,
            Commands::Index(command) => command,
        }
    }
}

#[derive(clap::Args, Debug)]
pub struct GetArgs {
    #[arg(long, num_args = 1..)]
    pub sort: Option<Vec<String>>,
    #[arg(long)]
    pub include_children: bool,
    #[arg(long)]
    pub include_ancestors: bool,
    #[arg(long, allow_hyphen_values = true)]
    pub query: Option<String>,
    #[arg(long)]
    pub include_body: bool,
}

impl JsonCommand for GetArgs {
    fn run(&self, config: &AgendaConfig) -> Answer {
        handle_get_filtered_tasks(
            config,
            &self.query,
            &self.sort,
            self.include_children,
            self.include_ancestors,
            self.include_body,
        )
    }
}

pub(crate) fn handle_get_filtered_tasks(
    config: &AgendaConfig,
    query: &Option<String>,
    sort: &Option<Vec<String>>,
    include_children: bool,
    include_ancestors: bool,
    include_body: bool,
) -> Answer {
    let query = match query {
        Some(text) => Query::prepare(config, text).map_err(|e| e.to_string())?,
        None => Query::everything(config),
    };
    let include = Include {
        children: include_children,
        ancestors: include_ancestors,
        body: include_body,
        sort: sort.clone().unwrap_or_default(),
    };
    let tasks = query
        .tasks(&include)
        .map_err(|error| Refusal::new(500, error))?;
    Ok(json!(tasks))
}

#[derive(clap::Args, Debug)]
pub struct TaskArgs {
    #[arg(short, long)]
    pub task_id: Option<String>,
    /// Resolves a task by its durable `@id(...)` rather than by its
    /// `path:line` address, which changes whenever a line moves above it.
    /// The one way to find *the same task* in a vault that has been edited.
    #[arg(long)]
    pub uid: Option<String>,
}

impl JsonCommand for TaskArgs {
    fn run(&self, config: &AgendaConfig) -> Answer {
        handle_task(config, self.task_id.as_deref(), self.uid.as_deref())
    }
}

pub(crate) fn handle_task(
    config: &AgendaConfig,
    task_id: Option<&str>,
    uid: Option<&str>,
) -> Answer {
    match (task_id, uid) {
        (Some(address), None) => handle_get_by_id(config, address),
        (None, Some(wanted)) => {
            let task = MarkdownTaskRepository::new(config).task_by_uid(wanted);
            Ok(json!({ "task": task }))
        }
        (Some(_), Some(_)) => Err("--task-id and --uid name one task two ways; give one".into()),
        (None, None) => Err("--task-id or --uid is required".into()),
    }
}

pub(crate) fn handle_get_by_id(config: &AgendaConfig, id: &str) -> Answer {
    // The one place a `path:line` the caller wrote is read; everything below
    // takes the `TaskAddress`.
    let id = TaskAddress::parse(id)?;
    Ok(json!({ "task": MarkdownTaskRepository::new(config).task(&id) }))
}

#[derive(clap::Args, Debug)]
pub struct ChildrenArgs {
    #[arg(short, long)]
    pub task_id: Option<String>,
    #[arg(long, allow_hyphen_values = true)]
    pub query: Option<String>,
}

impl JsonCommand for ChildrenArgs {
    fn run(&self, config: &AgendaConfig) -> Answer {
        let parent = TaskAddress::parse(required("--task-id", &self.task_id)?)?;
        let tasks = MarkdownTaskRepository::new(config).children(&parent);
        let Some(query) = &self.query else {
            return Ok(json!(tasks));
        };
        let query = Query::prepare(config, query).map_err(|e| e.to_string())?;
        Ok(json!(query.filter(tasks)))
    }
}

#[derive(clap::Args, Debug)]
pub struct ParentArgs {
    #[arg(short, long)]
    pub task_id: Option<String>,
}

impl JsonCommand for ParentArgs {
    fn run(&self, config: &AgendaConfig) -> Answer {
        let child = TaskAddress::parse(required("--task-id", &self.task_id)?)?;
        Ok(json!({ "task": MarkdownTaskRepository::new(config).parent(&child) }))
    }
}

#[derive(clap::Args, Debug)]
pub struct QueryDebugArgs {
    #[arg(long, allow_hyphen_values = true)]
    pub query: Option<String>,
}

impl JsonCommand for QueryDebugArgs {
    fn run(&self, config: &AgendaConfig) -> Answer {
        let query = required("--query", &self.query)?;
        let query = Query::prepare(config, query).map_err(|e| e.to_string())?;
        Ok(query.explain())
    }
}

#[derive(clap::Args, Debug)]
pub struct SetArgs {
    #[arg(short, long)]
    pub id: Option<String>,
    /// Names the task by its durable `@id(...)` instead of its address, so a
    /// write reaches the same task after lines above it have moved.
    #[arg(long)]
    pub uid: Option<String>,
    // allow_hyphen_values: these carry raw markdown written by the user. A
    // task line and most body lines open with the "- " bullet, so without
    // this clap rejects the value as an unknown flag.
    #[arg(short, long, allow_hyphen_values = true)]
    pub line: Option<String>,
    #[arg(short, long, allow_hyphen_values = true)]
    pub title: Option<String>,
    #[arg(short, long)]
    pub state: Option<String>,
    #[arg(long, num_args = 1..)]
    pub property: Option<Vec<String>>,
    #[arg(long, num_args = 1..)]
    pub tag: Option<Vec<String>>,
    #[arg(long)]
    pub remove_tags: bool,
    #[arg(long)]
    pub remove_properties: bool,
    #[arg(short, long, allow_hyphen_values = true)]
    pub body: Option<String>,
}

impl JsonCommand for SetArgs {
    const WRITES: bool = true;

    fn run(&self, config: &AgendaConfig) -> Answer {
        let properties = parse_property_args(&self.property)?;
        // `Some` exactly when the flag was given, empty map or not: whether a
        // field was *asked for* is what decides the `--line` conflict.
        let fields = TaskFields {
            title: self.title.as_deref(),
            state: self.state.as_deref(),
            properties: self.property.as_ref().map(|_| &properties),
            tags: self.tag.as_deref(),
            clear_tags: self.remove_tags,
            clear_properties: self.remove_properties,
            body: self.body.as_deref(),
        };
        handle_set(
            config,
            self.id.as_deref(),
            self.uid.as_deref(),
            self.line.as_deref(),
            &fields,
        )
    }
}

pub(crate) fn handle_set(
    config: &AgendaConfig,
    id: Option<&str>,
    uid: Option<&str>,
    line: Option<&str>,
    fields: &TaskFields,
) -> Answer {
    let has_fields = fields.any_set();

    if line.is_some() && has_fields {
        return Err("Cannot use --line with field arguments (--title, --state, --property, --tag, --body). They are mutually exclusive.".into());
    }

    let id = &target_address(config, id, uid)?;

    if let Some(line) = line {
        let written = task_line_set(config, id, line)?;
        return Ok(json!({"code": 200, "newLine": written}));
    }

    if !has_fields {
        return Err("Either --line or at least one field argument (--title, --state, --property, --tag, --body) is required.".into());
    }

    // Re-read: `task_set_fields`'s task has no body or children, and a client
    // caching it would think the task has no subtasks.
    task_set_fields(config, id, fields)?;
    let task = MarkdownTaskRepository::new(config).tree(id);
    Ok(json!({"code": 200, "message": "task updated", "task": task}))
}

#[derive(clap::Args, Debug)]
pub struct ChangeArgs {
    #[arg(short, long)]
    pub task_id: Option<String>,
    /// Names the task by its durable `@id(...)` instead of its address, as
    /// `set --uid` does.
    #[arg(long)]
    pub uid: Option<String>,
    #[arg(short, long)]
    pub state: Option<String>,
    #[arg(long, num_args = 1..=2)]
    pub property: Option<Vec<String>>,
    /// Appends ` #TAG` at the end of the line, unless the line carries it.
    /// Repeatable.
    #[arg(long)]
    pub add_tag: Vec<String>,
    /// Removes every `#TAG` and one space beside it. Repeatable.
    #[arg(long)]
    pub remove_tag: Vec<String>,
}

impl JsonCommand for ChangeArgs {
    const WRITES: bool = true;

    fn run(&self, config: &AgendaConfig) -> Answer {
        handle_change(
            config,
            self.task_id.as_deref(),
            self.uid.as_deref(),
            self.state.as_deref(),
            self.property.as_ref(),
            &TagChange {
                add: &self.add_tag,
                remove: &self.remove_tag,
            },
        )
    }
}

pub(crate) fn handle_change(
    config: &AgendaConfig,
    task_id: Option<&str>,
    uid: Option<&str>,
    state: Option<&str>,
    property: Option<&Vec<String>>,
    tags: &TagChange,
) -> Answer {
    tags.check(config)?;
    let resolved = target_address(config, task_id, uid)?;
    let change = LineChange {
        state,
        property: property.map(|prop| (prop[0].as_str(), prop.get(1).map(String::as_str))),
        tags: *tags,
    };
    task_change(config, &resolved, &change)?;
    Ok(json!({"code": 200, "task": MarkdownTaskRepository::new(config).tree(&resolved)}))
}

#[derive(clap::Args, Debug)]
pub struct CaptureArgs {
    #[arg(long, allow_hyphen_values = true)]
    pub title: String,
    #[arg(long)]
    pub target: Option<String>,
    /// The bullet to capture under, named by its `@id`. An address moves
    /// when a line above it does; an id does not.
    #[arg(long)]
    pub target_uid: Option<String>,
    #[arg(long)]
    pub state: Option<String>,
    #[arg(long, num_args = 1..)]
    pub property: Option<Vec<String>>,
    #[arg(long, num_args = 1..)]
    pub tag: Option<Vec<String>>,
}

impl JsonCommand for CaptureArgs {
    const WRITES: bool = true;

    fn run(&self, config: &AgendaConfig) -> Answer {
        if self.target.is_some() && self.target_uid.is_some() {
            return Err("--target and --target-uid name two different places".into());
        }

        // Resolved here rather than inside the capture: what an id names is a bullet's
        // *current* address, and that is the only thing the write below can use.
        let resolved = match &self.target_uid {
            None => None,
            Some(uid) => match crate::index::bullet_wearing(config, uid) {
                Some((filename, index)) => Some(format!("{}:{}", filename, index + 1)),
                None => return Err(format!("No bullet wears @id({})", uid).into()),
            },
        };

        let target = resolved
            .as_deref()
            .unwrap_or_else(|| self.target.as_deref().unwrap_or(&config.capture_file));
        let tags: Vec<String> = self.tag.as_ref().map(|t| t.to_vec()).unwrap_or_default();
        let properties = parse_property_args(&self.property)?;

        let task_id = task_capture(
            config,
            &self.title,
            target,
            self.state.as_deref(),
            &properties,
            &tags,
        )?;
        Ok(json!({
            "code": 200,
            "message": "task captured",
            "taskId": task_id.to_string(),
            "task": MarkdownTaskRepository::new(config).tree(&task_id),
        }))
    }
}

#[derive(clap::Args, Debug)]
pub struct FilesArgs {}

impl JsonCommand for FilesArgs {
    fn run(&self, config: &AgendaConfig) -> Answer {
        Ok(json!({"code": 200, "files": files_list(config)}))
    }
}

#[derive(clap::Args, Debug)]
pub struct LinksArgs {}

impl JsonCommand for LinksArgs {
    fn run(&self, config: &AgendaConfig) -> Answer {
        let found = vault_links(config);
        Ok(json!({"code": 200, "notes": found.notes, "links": found.links}))
    }
}

#[derive(clap::Args, Debug)]
pub struct BacklinksArgs {
    #[arg(long, required_unless_present = "uid", conflicts_with = "uid")]
    pub path: Option<String>,
    #[arg(long)]
    pub uid: Option<String>,
}

impl JsonCommand for BacklinksArgs {
    fn run(&self, config: &AgendaConfig) -> Answer {
        match (&self.path, &self.uid) {
            (Some(path), _) => {
                Ok(json!({"code": 200, "path": path, "backlinks": backlinks(config, path)}))
            }
            (None, Some(uid)) => {
                Ok(json!({"code": 200, "uid": uid, "backlinks": bullet_backlinks(config, uid)}))
            }
            (None, None) => Err("backlinks needs --path or --uid".into()),
        }
    }
}

#[derive(clap::Args, Debug)]
pub struct ResolveLinkArgs {
    /// The file the link is written in.
    #[arg(long)]
    pub from: String,
    /// The link as written: `[[name]]` or `[label](path)`.
    #[arg(long, allow_hyphen_values = true)]
    pub link: String,
}

impl JsonCommand for ResolveLinkArgs {
    fn run(&self, config: &AgendaConfig) -> Answer {
        let found = resolve_link(config, &self.from, &self.link)
            .ok_or_else(|| Refusal::from(format!("Not a link to a file: {}", self.link)))?;
        Ok(json!({"code": 200, "to": found.to, "resolved": found.resolved}))
    }
}

#[derive(clap::Args, Debug)]
pub struct FileGetArgs {
    #[arg(long)]
    pub path: String,
}

impl JsonCommand for FileGetArgs {
    fn run(&self, config: &AgendaConfig) -> Answer {
        let content = file_content_get(config, &self.path)?;
        Ok(file_content_answer(&self.path, content))
    }
}

fn file_content_answer(path: &str, content: String) -> Value {
    json!({"code": 200, "path": path, "sha256": content_sha256(&content), "content": content})
}

#[derive(clap::Args, Debug)]
pub struct FileEnsureArgs {
    #[arg(long)]
    pub path: String,
}

impl JsonCommand for FileEnsureArgs {
    const WRITES: bool = true;

    fn run(&self, config: &AgendaConfig) -> Answer {
        let content = file_content_ensure(config, &self.path)?;
        Ok(file_content_answer(&self.path, content))
    }
}

#[derive(clap::Args, Debug)]
pub struct FilePutArgs {
    #[arg(long)]
    pub path: String,
}

impl JsonCommand for FilePutArgs {
    const WRITES: bool = true;
    const READS_STDIN: bool = true;

    fn run(&self, config: &AgendaConfig) -> Answer {
        let path = &self.path;
        config.source.accepts_whole_file(path)?;
        let mut bytes = Vec::new();
        std::io::stdin()
            .read_to_end(&mut bytes)
            .map_err(|e| format!("Cannot read stdin: {}", e))?;
        file_content_put_bytes(config, path, &bytes)?;
        Ok(json!({"code": 200, "message": "file written", "path": path}))
    }
}

#[derive(clap::Args, Debug)]
pub struct FileBytesArgs {
    #[arg(long)]
    pub path: String,
}

/// Its answer is the bytes, not a `Value`.
impl Command for FileBytesArgs {
    fn writes(&self) -> bool {
        false
    }

    fn output(&self, config: &AgendaConfig) -> CliOutput {
        match file_content_read_bytes(config, &self.path) {
            Ok(bytes) => CliOutput::Bytes(bytes),
            Err(e) => CliOutput::Error(e),
        }
    }
}

#[derive(clap::Args, Debug)]
pub struct FileDeleteArgs {
    #[arg(long)]
    pub path: String,
}

impl JsonCommand for FileDeleteArgs {
    const WRITES: bool = true;

    fn run(&self, config: &AgendaConfig) -> Answer {
        file_content_delete(config, &self.path)?;
        Ok(json!({"code": 200, "message": "file deleted", "path": self.path}))
    }
}

#[derive(clap::Args, Debug)]
pub struct FileMoveArgs {
    #[arg(long)]
    pub from: String,
    #[arg(long)]
    pub to: String,
    /// Answer the link edits without writing anything.
    #[arg(long)]
    pub dry_run: bool,
}

impl JsonCommand for FileMoveArgs {
    const WRITES: bool = true;

    fn run(&self, config: &AgendaConfig) -> Answer {
        let edits = file_move(config, &self.from, &self.to, self.dry_run)?;
        Ok(moved(&self.from, &self.to, self.dry_run, edits))
    }
}

#[derive(clap::Args, Debug)]
pub struct DirMoveArgs {
    #[arg(long)]
    pub from: String,
    #[arg(long)]
    pub to: String,
    /// Answer the link edits without writing anything.
    #[arg(long)]
    pub dry_run: bool,
}

impl JsonCommand for DirMoveArgs {
    const WRITES: bool = true;

    fn run(&self, config: &AgendaConfig) -> Answer {
        let edits = dir_move(config, &self.from, &self.to, self.dry_run)?;
        Ok(moved(&self.from, &self.to, self.dry_run, edits))
    }
}

fn moved(from: &str, to: &str, dry_run: bool, edits: Vec<impl serde::Serialize>) -> Value {
    json!({"code": 200, "from": from, "to": to, "dryRun": dry_run, "edits": edits})
}

#[derive(clap::Args, Debug)]
pub struct FileReferencesArgs {
    #[arg(long)]
    pub path: String,
}

impl JsonCommand for FileReferencesArgs {
    fn run(&self, config: &AgendaConfig) -> Answer {
        let found = file_references(config, &self.path);
        Ok(json!({"code": 200, "path": found.path, "files": found.files, "portals": found.portals}))
    }
}

#[derive(clap::Args, Debug)]
pub struct FileSetArgs {
    #[arg(long)]
    pub path: String,
    // allow_hyphen_values: the content is raw markdown, whose lines open
    // with the "- " bullet.
    #[arg(long, allow_hyphen_values = true)]
    pub content: Option<String>,
    /// Write only over the content whose `sha256` `file-get` answered; a file
    /// that changed since, or is gone, is left alone and answers 409.
    #[arg(long)]
    pub expect_sha256: Option<String>,
    /// Write only if there is no file there; one that exists is left alone
    /// and answers 409.
    #[arg(long)]
    pub expect_absent: bool,
}

impl JsonCommand for FileSetArgs {
    const WRITES: bool = true;

    fn run(&self, config: &AgendaConfig) -> Answer {
        let expect = match (self.expect_sha256.as_deref(), self.expect_absent) {
            (Some(_), true) => {
                return Err(
                    "--expect-sha256 and --expect-absent expect two different files; give one"
                        .into(),
                );
            }
            (Some(expected), false) => Expect::Sha256(expected),
            (None, true) => Expect::Absent,
            (None, false) => Expect::Anything,
        };
        handle_file_set(config, &self.path, self.content.as_deref(), expect)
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
) -> Answer {
    let content = content.unwrap_or("");
    let outcome = match expect {
        Expect::Anything => file_content_set(config, path, content).map(|()| Swap::Written),
        Expect::Sha256(expected) => file_content_swap(config, path, content, expected),
        Expect::Absent => file_content_create(config, path, content),
    }?;
    match (outcome, expect) {
        (Swap::Written, _) => Ok(json!({
            "code": 200,
            "message": "file written",
            "path": path,
            "sha256": content_sha256(&content_as_written(content)),
        })),
        (Swap::MovedOn, Expect::Absent) => {
            Err(Refusal::new(409, format!("{} already exists", path)))
        }
        (Swap::MovedOn, _) => Err(Refusal::new(
            409,
            format!("{} changed since it was read", path),
        )),
    }
}

#[derive(clap::Args, Debug)]
pub struct BulletArgs {
    #[arg(long)]
    pub uid: Option<String>,
    #[arg(long)]
    pub address: Option<String>,
}

impl JsonCommand for BulletArgs {
    fn run(&self, config: &AgendaConfig) -> Answer {
        match (self.uid.as_deref(), self.address.as_deref()) {
            (Some(_), Some(_)) => Err("--uid and --address name two different bullets".into()),
            (Some(uid), None) => Ok(match bullet_by_uid_hashed(config, uid) {
                Some((bullet, sha256)) => json!({"code": 200, "bullet": bullet, "sha256": sha256}),
                None => json!({"code": 200, "bullet": null}),
            }),
            (None, Some(address)) => {
                let bullet = bullet_by_address(config, address)?;
                Ok(json!({"code": 200, "bullet": bullet}))
            }
            (None, None) => Err("Either --uid or --address is required".into()),
        }
    }
}

#[derive(clap::Args, Debug)]
pub struct BulletSetArgs {
    #[arg(long)]
    pub uid: String,
    // allow_hyphen_values: both are user markdown, and a subtree opens with
    // the "- " bullet.
    #[arg(long, allow_hyphen_values = true)]
    pub text: Option<String>,
    #[arg(long, allow_hyphen_values = true)]
    pub body: Option<String>,
    /// Write only while the bullet's file is the content whose `sha256`
    /// `bullet --uid` or `file-get` answered; a file that changed since, or a
    /// bullet that is gone, is left alone and answers 409.
    #[arg(long)]
    pub expect_sha256: Option<String>,
}

impl JsonCommand for BulletSetArgs {
    const WRITES: bool = true;

    fn run(&self, config: &AgendaConfig) -> Answer {
        let (text, body) = (self.text.as_deref(), self.body.as_deref());
        if text.is_none() && body.is_none() {
            return Err("Either --text or --body is required".into());
        }
        let expect = self.expect_sha256.as_deref();
        match bullet_set_expecting(config, &self.uid, text, body, expect)? {
            BulletSet::Written(bullet) => Ok(json!({"code": 200, "bullet": bullet})),
            BulletSet::MovedOn(why) => Err(Refusal::new(409, why)),
        }
    }
}

#[derive(clap::Args, Debug)]
pub struct BulletAddArgs {
    #[arg(long)]
    pub uid: Option<String>,
    #[arg(long)]
    pub file: Option<String>,
    // allow_hyphen_values: the text is user markdown.
    #[arg(long, allow_hyphen_values = true)]
    pub text: String,
    // A plain string, not a clap enum: a value clap refuses exits 2 with
    // empty stdout, and errors here are JSON.
    #[arg(long)]
    pub position: Option<String>,
}

impl JsonCommand for BulletAddArgs {
    const WRITES: bool = true;

    fn run(&self, config: &AgendaConfig) -> Answer {
        let position = match self.position.as_deref() {
            None | Some("last") => ChildPosition::Last,
            Some("first") => ChildPosition::First,
            Some(other) => {
                return Err(format!("--position is first or last, not {}", other).into());
            }
        };
        let text = &self.text;
        let bullet = match (self.uid.as_deref(), self.file.as_deref(), position) {
            (Some(uid), None, _) => bullet_add(config, uid, text, position),
            (None, Some(file), ChildPosition::Last) => bullet_append_to_file(config, file, text),
            (None, Some(_), ChildPosition::First) => {
                Err("--file adds at the end; --position first needs --uid".to_string())
            }
            (Some(_), Some(_), _) => Err("--uid and --file name two different places".to_string()),
            (None, None, _) => Err("Either --uid or --file is required".to_string()),
        }?;
        Ok(json!({"code": 200, "bullet": bullet}))
    }
}

#[derive(clap::Args, Debug)]
pub struct SearchArgs {
    // allow_hyphen_values: the text is whatever the caller is looking for.
    #[arg(long, allow_hyphen_values = true)]
    pub text: String,
}

impl JsonCommand for SearchArgs {
    fn run(&self, config: &AgendaConfig) -> Answer {
        Ok(json!({"code": 200, "matches": search_text(config, &self.text)}))
    }
}

#[derive(clap::Args, Debug)]
pub struct SearchBulletsArgs {
    // allow_hyphen_values: the text is whatever the caller is looking for.
    #[arg(long, allow_hyphen_values = true)]
    pub text: String,
    #[arg(long)]
    pub limit: Option<usize>,
}

/// The one failure is a word too long to build a search from: the input's.
impl JsonCommand for SearchBulletsArgs {
    fn run(&self, config: &AgendaConfig) -> Answer {
        let found = search_bullets(config, &self.text, self.limit.unwrap_or(50))?;
        Ok(json!({
            "code": 200,
            "query": found.query,
            "tooShort": found.too_short,
            "truncated": found.truncated,
            "matches": found.matches,
        }))
    }
}

#[derive(clap::Args, Debug)]
pub struct DateArgs {
    // allow_hyphen_values: an expression may open with one ("-1 day").
    #[arg(long, allow_hyphen_values = true)]
    pub expr: String,
}

/// An unresolved date is `"date": null`, not an error: the caller keeps what
/// the user typed.
impl JsonCommand for DateArgs {
    fn run(&self, _config: &AgendaConfig) -> Answer {
        Ok(json!({"code": 200, "input": self.expr, "date": resolve_date(&self.expr)}))
    }
}

#[derive(clap::Args, Debug)]
pub struct ConfigArgs {}

impl JsonCommand for ConfigArgs {
    fn run(&self, config: &AgendaConfig) -> Answer {
        Ok(json!({
            "code": 200,
            "vaultDir": config.vault_dir_string(),
            "states": config.states,
            "doneStates": config.done_states,
            "defaultState": config.default_state,
            "captureFile": config.capture_file,
            "sort": config.sort,
            "tabWidth": config.tab_width,
            "subtaskIndent": config.subtask_indent,
            "search": { "minLength": config.search_min_length },
        }))
    }
}

#[derive(clap::Args, Debug)]
pub struct StatesArgs {}

impl JsonCommand for StatesArgs {
    fn run(&self, config: &AgendaConfig) -> Answer {
        let done: Vec<&String> = config
            .states
            .iter()
            .filter(|s| config.is_done_state(s))
            .collect();
        Ok(json!({ "states": config.states, "done": done }))
    }
}

#[derive(clap::Args, Debug)]
pub struct IndexArgs {
    #[arg(long)]
    pub task_id: Option<String>,
    #[arg(long)]
    pub uid: Option<String>,
    #[arg(long)]
    pub file: Option<String>,
    #[arg(long)]
    pub path: Option<String>,
}

impl JsonCommand for IndexArgs {
    const WRITES: bool = true;

    fn run(&self, config: &AgendaConfig) -> Answer {
        let Some(target) = self.target()? else {
            let report = index_vault(config)?;
            return Ok(json!({
                "code": 200,
                "written": report.written,
                "reassigned": report.reassigned,
                "tasks": report.tasks,
                "files": report.files,
            }));
        };
        let report = index_task(config, &target)?;
        Ok(json!({
            "code": 200,
            "uid": report.uid,
            "written": report.written,
            "address": report.address,
            "text": report.text,
        }))
    }
}

impl IndexArgs {
    fn target(&self) -> Result<Option<IndexTarget>, String> {
        let roots: Vec<IndexRoot> = [
            self.task_id.as_ref().map(|a| IndexRoot::Address(a.clone())),
            self.uid.as_ref().map(|u| IndexRoot::Uid(u.clone())),
            self.file.as_ref().map(|f| IndexRoot::File(f.clone())),
        ]
        .into_iter()
        .flatten()
        .collect();

        if roots.len() > 1 {
            return Err("--task-id, --uid and --file name three different roots".to_string());
        }
        let Some(root) = roots.into_iter().next() else {
            if self.path.is_some() {
                return Err("--path needs --task-id, --uid or --file".to_string());
            }
            return Ok(None);
        };

        let path = crate::bullet::parse_path(self.path.as_deref().unwrap_or(""))?;
        Ok(Some(IndexTarget { root, path }))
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
    let files: BTreeMap<String, String> = serde_json::from_str(input)
        .map_err(|e| format!("--input must be a JSON object of path to content: {}", e))?;

    Ok(AgendaConfig::from_content(files))
}

fn build_overlay_config(args: &Args) -> Result<AgendaConfig, String> {
    let overlay = args.overlay.as_deref().unwrap_or("{}");
    if args.input.is_some() {
        return Err("--input and --overlay name two different vaults".to_string());
    }
    // Without it the write would land the overlay's unwritten content on
    // disk, unchecked against what the disk holds now.
    if args.command.command().writes() && !args.no_write {
        return Err("a write command given --overlay needs --no-write".to_string());
    }

    let files: BTreeMap<String, String> = serde_json::from_str(overlay)
        .map_err(|e| format!("--overlay must be a JSON object of path to content: {}", e))?;

    AgendaConfig::load_with_overlay(get_vault_dir(args), files)
}

/// Under `--no-write`, the answer of a write that went through says what it
/// would have written: every file it changed, as it was and as it is now. A
/// refusal wrote nothing and says so. Without an overlay there is nothing to
/// say, and a write is only ever given one with `--no-write`.
fn with_changed_files(config: &AgendaConfig, answer: Answer) -> Answer {
    let mut answer = answer?;
    let VaultSource::Overlay(overlay) = &config.source else {
        return Ok(answer);
    };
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
    Ok(answer)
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

/// A command that did not do what it was asked: the `code` (400, or 404/409/500
/// where `API.md` names one) and why. Every handler answers `Result<Value, Refusal>`,
/// and `answer` is the one place a refusal becomes `{"code":…,"error":…}`.
#[derive(Debug)]
pub struct Refusal {
    code: u16,
    error: String,
}

impl Refusal {
    fn new(code: u16, error: impl Into<String>) -> Self {
        Refusal {
            code,
            error: error.into(),
        }
    }
}

/// A `String` error from below is a 400: the request was refused.
impl From<String> for Refusal {
    fn from(error: String) -> Self {
        Refusal::new(400, error)
    }
}

impl From<&str> for Refusal {
    fn from(error: &str) -> Self {
        Refusal::new(400, error)
    }
}

pub type Answer = Result<Value, Refusal>;

pub(crate) fn answer(result: Answer) -> Value {
    result.unwrap_or_else(|refusal| json!({"code": refusal.code, "error": refusal.error}))
}

fn parse_property_args(property: &Option<Vec<String>>) -> Result<HashMap<String, String>, String> {
    property
        .iter()
        .flatten()
        .map(|arg| parse_property_arg(arg))
        .collect()
}

/// Refused as JSON, not by clap: clap's refusal is an exit 2 with empty stdout.
fn required<'a>(flag: &str, value: &'a Option<String>) -> Result<&'a str, Refusal> {
    value
        .as_deref()
        .ok_or_else(|| Refusal::from(format!("{} is required", flag)))
}

fn target_address(
    config: &AgendaConfig,
    id: Option<&str>,
    uid: Option<&str>,
) -> Result<TaskAddress, Refusal> {
    match (id, uid) {
        (Some(_), Some(_)) => Err("An address and --uid both name a task; give one".into()),
        (Some(id), None) => Ok(TaskAddress::parse(id)?),
        (None, Some(uid)) => task_wearing(config, uid).ok_or_else(|| {
            Refusal::new(404, format!("No task with id {}; nothing was written", uid))
        }),
        (None, None) => {
            Err("Missing required argument: an address (--id, --task-id) or --uid".into())
        }
    }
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
/// (`MAX_ARG_STRLEN`) and a task body can exceed it. A command reading its own
/// stdin (`file-put`) is refused: its bytes come from there too.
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

    if args.command.command().reads_stdin() {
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
    match build_config(args) {
        Ok(config) => args.command.command().output(&config),
        Err(message) => CliOutput::Json(json!({"code": 400, "error": message})),
    }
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
mod config_answer_tests {
    use super::{ConfigArgs, JsonCommand};
    use crate::config::AgendaConfig;

    #[test]
    fn the_config_answer_names_no_default_file() {
        let answer = crate::cli::answer(
            ConfigArgs {}.run(&AgendaConfig::new(std::path::PathBuf::from("test-vault"))),
        );

        assert_eq!(answer["code"], 200);
        assert!(answer.get("defaultFile").is_none(), "{answer}");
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
