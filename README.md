# md-agenda-core

A Rust library for managing task lists in Markdown files. Tasks are defined using hashtags for state (e.g., `#TODO`, `#DONE`) and property annotations (e.g., `@scheduled(2024-01-15)`).

## Features

- **Task State Management**: Track tasks with states like TODO, IN_PROGRESS, DONE, NEXT, WAIT, DELEGATED, LATER, CANCELLED, ARCHIVED
- **Property Annotations**: Add metadata like `@scheduled(date)`, `@priority(1)`
- **Tag Support**: Tag tasks with arbitrary tags
- **Hierarchy Support**: Tasks can have parent-child relationships
- **Backlinks Support**: Automatically excludes tasks in `<!-- BACKLINKS:START -->...<!-- BACKLINKS:END -->` sections

## Installation

Add to your `Cargo.toml`:

```toml
[dependencies]
agenda-core = "0.1.0"
```

## Pointing it at a vault

Every library entry point takes an `&AgendaConfig`, which carries the vault directory — nothing
reads a global. Build one, and pass it:

```rust
use agenda_core::config::AgendaConfig;

let config = AgendaConfig::new("/path/to/your/vault".into());
```

The **CLI** takes the vault as `--vault-dir` (a top-level flag, before the subcommand) and falls
back to the `AGENDA_VAULT_DIR` environment variable when the flag is absent.

## Arguments on stdin

Invoked as `agenda-core --args-stdin` — with that flag and nothing else — the CLI
reads its arguments as a JSON array of strings on stdin instead of from argv:

```bash
echo '["set","--id","notes.md:1","--body","- const re = /\\d+/g;"]' \
  | agenda-core --args-stdin
```

It behaves identically either way; this exists because argv does not stretch. The
kernel caps a single argument at roughly 128 KB (`MAX_ARG_STRLEN`), and a task
body is ordinary user text that can exceed it — passing it as an argument then
fails at the OS boundary with an error no caller can act on. The web backend
switches to this route past 64 KB.

`file-put` is refused on this route: its bytes already come from stdin, and stdin
cannot carry both.

## API Overview

### Task States

The cycle belongs to the **config**, not to a constant: `AgendaConfig::states` holds the order and
`grep::TASK_STATES` is only the default it is seeded from. Ask `agenda-core states` rather than
copying the list.

```rust
use agenda_core::config::AgendaConfig;

let config = AgendaConfig::new(vault_dir);
assert_eq!(config.state_next("TODO"), "IN_PROGRESS");
assert_eq!(config.state_prev("TODO"), "ARCHIVED"); // the cycle wraps
```

### Grep Functions

#### `tasks_grep`

Searches for all tasks with any state tag.

```rust
use agenda_core::grep::tasks_grep;
use std::collections::HashSet;

// Get all tasks except DONE and CANCELLED
let mut exclude = HashSet::new();
exclude.insert("DONE".to_string());
exclude.insert("CANCELLED".to_string());

let result = tasks_grep(&config, Some(&exclude)).unwrap();
println!("{}", result);
// Output: file.md:3:- Task #TODO @scheduled(2024-01-15)
//          file.md:5:- Another task #IN_PROGRESS
```

#### `tasks_grep_property`

Searches for tasks with a specific property.

```rust
use agenda_core::grep::tasks_grep_property;

// Get all tasks with @scheduled property
let result = tasks_grep_property(&config, "scheduled").unwrap();
// Output: file.md:3:- Task #TODO @scheduled(2024-01-15)
```

### Task Management

#### `tasks_get`

Retrieves all tasks as structured `Task` objects.

```rust
use agenda_core::task::tasks_get;

let tasks = tasks_get(&config);
// Returns Vec<Task> with full task data
```

#### `Task` struct

```rust
pub struct Task {
    pub title: String,        // Task text without state/tags/properties
    pub state: String,        // one of the configured states
    pub tags: Vec<String>,    // Custom tags
    pub raw: String,          // the original line, verbatim
    pub body: String,         // the task's body (the lines nested under it)
    pub id: String,           // "filename:line" — an address, not an identity
    pub parent: Option<String>, // Parent task ID
    pub children: Vec<Task>,  // Child tasks
    pub properties: IndexMap<String, String>, // @property(value) pairs
    pub uid: Option<String>,  // durable identity, written by `index`; omitted when absent
}
```

#### `tasks_ids_get`

Get just task IDs (filename:line pairs).

```rust
use agenda_core::task::tasks_ids_get;

let ids = tasks_ids_get(&config);
// Returns HashSet<String> like {"file.md:3", "file.md:5"}
```

### Grouping Functions

#### `tasks_group_by_filename`

Group task IDs by their source file.

```rust
use agenda_core::task::{tasks_ids_get, tasks_group_by_filename};

let ids = tasks_ids_get(&config);
let grouped = tasks_group_by_filename(&ids);
// Returns IndexMap<String, Vec<&str>>: {"file.md" -> ["file.md:3", "file.md:5"]}
```

Grouping is **client-side now.** `tasks_group_date`, `tasks_group_tag`,
`tasks_group_by_property` and `tasks_group_by_date_and_tag` were removed along with the CLI's
`--group` flag: every client already had to group its own way, and a second grouping rule in core
could only drift from theirs. `tasks_group_by_filename` survives because `repository.rs` needs it
to read one file once.

### Task Modification

#### `task_add`

Add a new task.

```rust
use agenda_core::task::task_add;

// Add top-level task
task_add(&config, "Buy groceries", None)?;

// Add subtask to parent
task_add(&config, "Buy milk", Some("file.md:3"))?;
```

#### `task_change_state`

Change task state.

```rust
use agenda_core::task::task_change_state;

task_change_state(&config, "file.md:3", "DONE").unwrap();
```

#### `task_change_property`

Set, update, or remove a property.

```rust
use agenda_core::task::task_change_property;

// Set property
task_change_property(&config, "file.md:3", "scheduled", Some("2024-01-15")).unwrap();

// Remove property
task_change_property(&config, "file.md:3", "priority", None).unwrap();
```

### Utility Functions

#### `tasks_sort`

Sort tasks by scheduled date then priority.

```rust
use agenda_core::task::{tasks_get, tasks_sort};

let mut tasks = tasks_get(&config);
tasks_sort(&mut tasks); // scheduled, then priority — `tasks_sort_by` takes its own criteria
```

#### `flatten_and_collect`

Flatten task tree and get all IDs.

```rust
use agenda_core::task::{tasks_get, flatten_and_collect};

let tasks = tasks_get(&config);
let (flat_tasks, child_ids) = flatten_and_collect(&tasks);
```

#### `task_parent_get`

Get parent task of a child task.

```rust
use agenda_core::task::task_parent_get;

let parent = task_parent_get(&config, "file.md:5");
// Returns Option<Task>
```

### File Functions

Whole-file access for clients that edit a vault file directly (`files.rs`).
Paths are vault-relative; absolute paths and `..` are refused.

```rust
use agenda_core::files::{files_list, file_content_get, file_content_set};

let files = files_list(&config);                    // sorted Vec<String> of .md paths
let content = file_content_get(&config, "notes.md")?; // verbatim content
file_content_set(&config, "notes.md", "- line")?;     // whole-file replace, creates missing
```

CLI: `files`, `file-get --path <p>`, `file-set --path <p> [--content <c>]`
(`--content` omitted writes an empty file; a missing trailing newline is added).

## Task Syntax

### States
```
#TODO, #IN_PROGRESS, #DONE, #NEXT, #WAIT, #DELEGATED, #LATER, #CANCELLED, #ARCHIVED
```

### Properties
```
@property(value)
Examples: @scheduled(2024-01-15), @priority(1), @due(2024-02-01)
```

### Tags
```
#tagname
Examples: #bug, #feature, #high-priority
```

### Task Lines
```
- Task text #TODO @scheduled(2024-01-15) #bug
  - Child task #TODO @priority(1)
```

### Backlinks Section
Tasks between `<!-- BACKLINKS:START -->` and `<!-- BACKLINKS:END -->` are automatically excluded from grep results.

## Running Tests

```bash
# Set vault directory and run tests
AGENDA_VAULT_DIR=test-vault cargo test --lib -- --test-threads=1
```