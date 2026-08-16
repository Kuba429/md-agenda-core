# md-agenda-core CLI

Manage tasks in markdown files. All output is JSON, always on stdout, one object
per invocation.

This is the contract both clients — the web app and the neovim plugin — are
written against. Neither parses markdown itself.

## Global flags

| Flag | Description |
|------|-------------|
| `--vault-dir <PATH>` | The vault to work in. Falls back to the `AGENDA_VAULT_DIR` environment variable. |
| `--input <JSON>` | Read the vault's content from a JSON object of vault-relative path → content, instead of from a directory. **Read-only**: a command that writes is refused, because handed-in content has nowhere to be written back to. Used for a file's previous version, which lives only inside git. |
| `--args-stdin` | Passed **alone**: the whole argument vector is read from stdin as a JSON array instead of from argv. The kernel caps one argument near 128 KB (`MAX_ARG_STRLEN`) and a task body reaches it. `file-put` is refused on this route — its bytes are already on stdin, and stdin cannot carry both. |

```bash
echo '["set","--id","notes.md:1","--body","- const re = /\d+/g;"]' | agenda-core --args-stdin
```

## Task IDs

Format: `<filename>:<line>` (e.g., `agenda.md:5`, `notes.md:10`). This is an
**address**: insert a line above a task and its id changes, so it answers "reach
this task now" and cannot answer "is this the same task as that one".

A task may also carry a durable **identity**, `@id(...)` in its own line, lifted
out of `properties` into the response's `uid` field. `get --uid <id>` resolves
one. Two things write it, and never a read:

- `index` — the pass over the whole vault, which renumbers from the smallest
  free id and reissues duplicates.
- `capture` / `add` — a task created in a vault that **already has ids** is born
  with one, so it can be paired in a diff before the next index pass. A vault
  with no ids in it is left alone: indexing rewrites every file and is a
  deliberate act, so creating a task is not what starts writing identities into
  notes whose owner never asked.

## States

The cycle is config (`AgendaConfig::states`), not a constant — ask
`agenda-core states` rather than copying it. The bundled default is:

TODO → IN_PROGRESS → DONE → NEXT → WAIT → DELEGATED → LATER → CANCELLED →
ARCHIVED → (cycles back)

## `get` — Query tasks

```bash
agenda-core get [FLAGS]
```

| Flag | Description |
|------|-------------|
| `--task-id <ID>` | Get single task by ID (with full child tree and body) |
| `--next-state <STATE>` | Next state in cycle |
| `--previous-state <STATE>` | Previous state in cycle |
| `--uid <UID>` | The task wearing this durable id, wherever it has moved to. Answers `null` when nothing does. |
| `--parent-of <ID>` | Parent task of given ID |
| `--parent <ID>` | Get direct children of a task (returns partial tasks, no grandchildren) |
| `--tag <TAG>` | Filter by tag |
| `--property <KEY[=VALUE]>` | Filter by property (optionally with value) |
| `--title <TEXT>` | Filter by title (case-insensitive substring match) |
| `--state <STATE>...` | Include only these states |
| `--exclude-state <STATE>...` | Exclude these states |
| `--sort <CRITERIA>...` | Sort by criteria (`state`, `scheduled`, `priority`, etc.) |
| `--include-children` | Include all children of matched tasks (full recursive subtree, deduplicated) |
| `--include-ancestors` | Walk each matched task's parent chain to the root and return a tree: ancestors become the root tasks, with the matched tasks nested in their `children` |
| `--include-body` | Populate each task's `body` (otherwise `""` on filtered gets) |
| `--query <QUERY>` | Complex filter expression (see below) |
| `--query-debug <QUERY>` | Debug query: returns AST, strategy, and regex as JSON |

**`--include-body`** — Filtered `get` leaves `body` empty by default (only `--task-id` returns it). This flag parses the indented lines beneath each matched task into its `body`, dedented to the shallowest one.

```bash
agenda-core get                                    # all tasks
agenda-core get --tag bug                          # filtered by tag
agenda-core get --property scheduled=2024-01-15    # filtered by property
agenda-core get --title "meeting"                  # filtered by title
agenda-core get --exclude-state DONE               # exclude done tasks
agenda-core get --state TODO --tag urgent          # combine filters
agenda-core get --title "review" --tag urgent      # combine filters
agenda-core get --tag bug --include-children       # bug tasks with full subtrees
agenda-core get --tag bug --include-ancestors      # bug tasks, nested under their parent chain
agenda-core get --tag bug --include-body           # bug tasks with their body text
agenda-core get --query "tag:foo AND property:priority=high"  # complex query
agenda-core get --parent "agenda.md:5"                        # direct children of task
agenda-core get --parent "agenda.md:5" --tag bug             # children with tag bug
```

### `--query` DSL Syntax

The `--query` flag accepts composable filter expressions with `AND`, `OR`, and `NOT` (`-` prefix):

| Expression | Description |
|-----------|-------------|
| `tag:foo` | Has tag "foo" |
| `-tag:foo` | Does NOT have tag "foo" |
| `property:key` | Has property "key" |
| `property:key=val` | Property "key" equals "val" |
| `-property:key=val` | Property "key" does NOT equal "val" |
| `title:"text"` | Title contains "text" (case-insensitive) |
| `title:text` | Title contains "text" |
| `state:TODO` | State is TODO |
| `-state:DONE` | State is NOT DONE |

Use `AND`/`OR` and parentheses `()` for composition:

```bash
agenda-core get --query "tag:foo AND property:priority=high"
agenda-core get --query "tag:foo OR tag:bar"
agenda-core get --query "(tag:foo OR tag:bar) AND -state:DONE"
agenda-core get --query "tag:foo AND property:bar=baz AND -tag:foo_bar"
```

When `--query` is used, tasks are loaded without default state exclusions (DONE/CANCELLED are included). Combine with existing flags for additional AND filtering.

## `add` — Add a task

```bash
agenda-core add --title <TEXT> [--task-id <PARENT_ID>]
```

```bash
agenda-core add --title "Buy groceries"
agenda-core add --title "Buy milk" --task-id "agenda.md:5"  # as subtask
```

## `change` — Modify a task

```bash
agenda-core change --task-id <ID> [--state <STATE>] [--property <KEY> [VALUE]]
```

```bash
agenda-core change --task-id "agenda.md:5" --state "DONE"
agenda-core change --task-id "agenda.md:5" --property "scheduled" "2024-01-15"
agenda-core change --task-id "agenda.md:5" --property "priority"  # removes property
```

## `set` — Modify task line

Two modes: **raw line** (replace entire line) or **field-based** (modify individual fields). They are mutually exclusive.

### Raw line mode

```bash
agenda-core set --id <ID> --line <LINE>
```

```bash
agenda-core set --id "agenda.md:5" --line "- New content #TODO @scheduled(2024-01-15)"
```

### Field-based mode

```bash
agenda-core set --id <ID> [--title <TEXT>] [--state <STATE>] [--property <KEY=VALUE>...] [--tag <TAG>...] [--body <BODY>]
```

| Flag | Description |
|------|-------------|
| `--title <TEXT>` | Replace task title |
| `--state <STATE>` | Replace state tag |
| `--property <KEY=VALUE>` | Add/update property (merge with existing) |
| `--tag <TAG>` | Replace all non-state tags |
| `--body <BODY>` | Replace body content (indented lines below the task) |
| `--remove-tags` | Remove all tags from task |
| `--remove-properties` | Remove all properties from task |


```bash
# change title only
agenda-core set --id "agenda.md:5" --title "Updated text"

# change state only
agenda-core set --id "agenda.md:5" --state "DONE"

# add/update properties
agenda-core set --id "agenda.md:5" --property priority=1 --property scheduled=2024-01-15

# replace all tags
agenda-core set --id "agenda.md:5" --tag urgent --tag release

# remove all tags (keep title, state, properties)
agenda-core set --id "agenda.md:5" --remove-tags

# remove all properties
agenda-core set --id "agenda.md:5" --remove-properties

# replace body content
agenda-core set --id "agenda.md:5" --body "Updated notes"

# multi-line body (use $'...' for newlines in bash)
agenda-core set --id "agenda.md:5" --body $'line one\nline two'

# clear body
agenda-core set --id "agenda.md:5" --body ""

# remove both tags and properties
agenda-core set --id "agenda.md:5" --remove-tags --remove-properties

# combine fields
agenda-core set --id "agenda.md:5" --title "Done!" --state "DONE" --tag win --property "finished(2024-01-15)" --body "Completed with new approach"
```

If both `--line` and any field args are provided, returns `{"code": 400, "error": "Cannot use --line with field arguments..."}`.

## `capture` — Add task to file or as subtask

`--target` is optional. If not provided, defaults to `capture.md`. Can be a filename (appends to file) or a task ID (adds as subtask).

```bash
agenda-core capture --title <TEXT> [--target <TARGET>] [--state <STATE>] [--property <PROP>...] [--tag <TAG>...]
```

```bash
agenda-core capture --title "New task"                           # to capture.md (default)
agenda-core capture --title "New task" --target "agenda.md"      # append to file
agenda-core capture --title "Bug" --target "agenda.md" --state "TODO" --tag "bug" --property "priority(high)"
agenda-core capture --title "Buy milk" --target "agenda.md:5"    # as subtask of task at line 5
```

## `backlinks` — Generate backlinks

```bash
agenda-core backlinks [TARGET]
```

```bash
agenda-core backlinks              # all files
agenda-core backlinks "target.md"  # specific file
```

## `index` — Give every task a durable id

```bash
agenda-core index      # {"code":200,"written":12,"reassigned":1,"tasks":40,"files":6}
```

Writes an `@id(...)` into every task line that has none, and reissues any id two
tasks share — the normal result of copying a task line. Ids are spelled in a
bijective `1`-`9` `a`-`z` alphabet (no zero, so every number has exactly one
spelling and `z` is followed by `11`), handed out from the smallest free one, so
a gap left by a deleted task is filled.

It **rewrites every file in the vault**, so callers treat it as a deliberate act
and never a side effect of reading. Running it twice changes nothing; `written`
and `reassigned` both zero means there was nothing to record — which is what a
client checks before making a commit out of it.

`capture` and `add` also write an id, but only in a vault that already has some:
see [Task IDs](#task-ids).

## `date` — Resolve a written date

```bash
agenda-core date --expr "next friday"   # {"code":200,"input":"next friday","date":"2026-08-21"}
agenda-core date --expr "today+3"       # {"code":200,"input":"today+3","date":"2026-08-19"}
agenda-core date --expr "not a date"    # {"code":200,"input":"not a date","date":null}
```

Touches no vault. A date already in the app's format passes through unchanged;
`today` / `today±N` resolve natively; anything else is handed to GNU `date -d`
(as argv, never a shell string). **`date: null` is a normal answer**, not an
error — the expression simply did not resolve.

Core carries no clock dependency, which is why even the offsets go out to `date`.

## `states` — The state vocabulary

```bash
agenda-core states
# {"done":["DONE","CANCELLED","ARCHIVED"],
#  "states":["TODO","IN_PROGRESS","DONE","NEXT","WAIT","DELEGATED","LATER","CANCELLED","ARCHIVED"]}
```

`states` is the cycle, in order; `done` is which of them are terminal. Ask this
rather than hardcoding a copy — the list has drifted from every copy of it that
has ever been written down.

## Whole files

Paths are vault-relative (`sub/notes.md`); absolute paths and `..` are refused.

```bash
agenda-core files                                     # {"code":200,"files":["a.md","sub/b.md"]} — sorted, .md only
agenda-core file-get --path notes.md                  # {"code":200,"path":"notes.md","content":"..."} — verbatim
agenda-core file-ensure --path notes.md               # same, but creates it empty when missing
agenda-core file-set --path notes.md --content "- x"  # replaces the whole file, creating it and its parents
agenda-core file-set --path notes.md                  # no --content: an empty file
```

Two more are **binary-safe**, for content that cannot travel as an argument:
`file-put --path <p>` writes the raw bytes on stdin, and `file-bytes --path <p>`
writes a file's raw bytes to stdout. Both are how an image reaches and leaves a
vault; every other command answers JSON.

A file **normalises on write**: LF endings, a trailing newline, and `U+FFFD` for
bytes that are not valid UTF-8. What is guaranteed is what matters — the number
of lines and their order never change, so a line is never lost.

## Error handling

All errors are returned as JSON to stdout — nothing is written to stderr and the process never exits with a non-zero code or panic.

Error response format:

```json
{"code": 400, "error": "description of what went wrong"}
```

Every command returns exactly one JSON object (success or error). Clients should check the `code` field:
- `200` — success (additional fields vary by command)
- `400` — error (the `error` field describes the problem)

This applies to every command. The two binary ones are the exception that proves it: `file-put` answers JSON, and `file-bytes` writes the file's bytes and nothing else.

## Output format

Task object (in list/filtered output — no children, no body):

```json
{
  "id": "agenda.md:5",
  "title": "Buy groceries",
  "raw": "- Buy groceries #TODO @scheduled(2024-01-15) #bug",
  "state": "TODO",
  "tags": ["bug"],
  "properties": {"scheduled": "2024-01-15"},
  "body": "",
  "parent": null,
  "children": []
}
```

Task object (via `--task-id` — with full child tree and body):

```json
{
  "id": "agenda.md:5",
  "title": "Buy groceries",
  "raw": "- Buy groceries #TODO @scheduled(2024-01-15) #bug",
  "state": "TODO",
  "tags": ["bug"],
  "properties": {"scheduled": "2024-01-15"},
  "body": "- Subtask #DONE\nSome note text",
  "parent": null,
  "children": [
    {
      "id": "agenda.md:6",
      "title": "Subtask",
      "raw": "  - Subtask #DONE",
      "state": "DONE",
      "tags": [],
      "properties": {},
      "body": "",
      "parent": "agenda.md:5",
      "children": []
    }
  ]
}
```

Mutations return a `code` field:

- `200` on success, with command-specific fields (e.g., `"message"`, `"task"`, `"taskId"`, `"newLine"`)
- `400` on failure, e.g.: `{"code": 400, "error": "Invalid state: XYZ"}`

All errors — including backlink generation failures and I/O errors — use this JSON format. No panics, no stderr-only messages, no non-zero exit codes.

## Recent Changes

### Parsing refactor

- **`content` field renamed to `title`**: The `content` field has been renamed to `title` in both the Task JSON output and CLI flags (`--content` → `--title`). The query DSL also changed: `content:` → `title:`.
- **`--title` filter replaces `--content`**: The `--content` CLI flag is now `--title`.
- **`body` field change**: `body` now contains the multiline text below the task line (only populated in `--task-id` output). Indentation is relative to the task (minimum body indent is stripped so direct children have 0 indent). In list output, `body` is an empty string.
- **New `raw` field**: Contains the original task line verbatim (e.g., `- Buy groceries #TODO @scheduled(2024-01-15) #bug`).
- **`nest_level` removed**: This dead field has been removed entirely.
- **`--group` removed**: Grouping is no longer server-side. Clients handle grouping themselves.
- **`--include-children` reimplemented**: Uses new body-based parser (`resolve_task_tree`). Full recursive subtree, deduplicated (child tasks removed from root level). Children not affected by filters (all children included regardless of state/tags).
- **`--include-ancestors` reimplemented**: `tasks_attach_ancestors` walks each match's parent chain, deduplicates by id, nests matches under their parent and returns only the roots. The web client's report views rely on it.
- **`--parent-of` reimplemented**: answers `{ "task": … }` with the parent resolved through `task_parent_get`, or `null` when the task is top-level.
- **`--task-id` resolves full recursive subtree**: Using `--task-id` now returns the complete child tree via the new body-based parser.
- **New `--parent <ID>` flag**: Returns direct children of a task (partial parse, no grandchildren). Supports further filtering via `--tag`, `--state`, `--property`, `--title`, and `--query`.
- **`parent` field populated in lists**: Bulk list output now sets `parent` by scanning backward for less-indented task bullets.
- **Tab handling**: Tabs are treated as 2 spaces for indentation (configurable in the future).
- **`--body` in `set`**: The `set` command now supports `--body` to replace the indented content below a task line. Body lines are indented by `task_indent + tab_width` (default 4). Empty `--body ""` clears body content.
