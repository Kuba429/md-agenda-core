# md-agenda-core

The parser, query engine and CLI behind [md-agenda](https://github.com/Kuba429/md-agenda-core).
A task is a bullet line in an ordinary markdown file:

```markdown
- TODO Buy groceries @scheduled(2026-08-16) @priority(A) #errand
  - the corner shop closes at 6      <- the body: notes and subtasks
```

- **State** — the first word after the bullet marker and its one space, written
  exactly as the vocabulary has it (`* TODO title`). The vocabulary is config, not
  a constant: ask `agenda-core states` rather than copying a list. A bullet whose
  first word is anything else is not a task (`* \TODO list` is how one opens with a
  state word and stays prose), and neither is a heading, a prose line, or anything
  inside a fenced code block. A `#TODO` hashtag is an ordinary tag.
- **Properties** — `@key(value)`. Typed pairs, which is what makes sorting, date
  grouping and comparison possible. A new queryable attribute should almost
  always be a property rather than a tag.
- **Tags** — `#tag`. Free labels with no built-in meaning. A tag starts the line or follows whitespace, and ends the line or meets whitespace or `.,;:!?)]`, so `x.org/#a` and `a#b` are text.
- **Body** — the lines indented beneath, which may themselves be tasks. A blank
  line inside a body is content; the body ends where the indentation does.
- **Identity** — `@id(...)`, written by `agenda-core index` and lifted out of the
  properties into its own field, so no client has to hide it. Distinct from a
  task's *address* (`file.md:5`), which changes when a line is inserted above it.

Everything is driven by a vault directory (`--vault-dir`, or `AGENDA_VAULT_DIR`)
and answered as JSON.

## The CLI

**[`API.md`](API.md) is the reference** — every subcommand, its flags, the query
DSL and the exact JSON. It is the contract the web client and the neovim plugin
are both written against.

```bash
cargo build
cargo run -- --vault-dir /abs/path/to/vault get --query "tag:bug AND -state:DONE"
cargo install --path .        # puts `agenda-core` on PATH, which is what the clients run
```

## The library

The crate is not published; it is used by its own CLI (`main.rs` → `cli.rs`) and
by the tests. If you are calling it directly, these are the entry points that are
meant to be stable — everything else is internal and moves:

| module | what it owns |
|---|---|
| `config` | `AgendaConfig` — the vault dir, the state vocabulary, the default files. **Every entry point takes one**; nothing reads a global. |
| `grep` | Searching the vault (`tasks_grep*`), and the regex strategy behind it. |
| `query` | The filter DSL: `parse_query` → `FilterExpr` → `evaluate`, plus `analyze_query` for the pre-filter plan. |
| `line` | What one bullet line says, as plain text with no config and no I/O: indent, bullet marker, inline code, tags, properties, `@id`, links, and the edits that put a token on or take it off. |
| `task` | Parsing a line into a `Task`, and every mutation of one (`task_add`, `task_capture`, `task_change_state`, `task_change_property`, `task_set_fields`). |
| `repository` | `TaskRepository` / `MarkdownTaskRepository` — the seam a caller goes through instead of composing the three above by hand. |
| `index` | Durable ids: `index_vault` for the whole vault, `mint_id` for one new task. |
| `files`, `source`, `fs_utils` | Whole-file access, and the one loader (`VaultSource`) that answers for both a directory and handed-in content. |

```rust
use agenda_core::config::AgendaConfig;
use agenda_core::repository::MarkdownTaskRepository;

let config = AgendaConfig::new("/abs/path/to/vault".into());
let tasks = MarkdownTaskRepository::new(config).load_all_tasks(false)?;
```

A function-by-function reference used to live here and drifted from the code —
it documented fields the struct no longer had and left the `&AgendaConfig` off
every signature. `cargo doc --open` cannot go stale; this table cannot either,
because it names modules rather than signatures.

## Two design rules worth knowing before changing anything

- **A parser must not write.** Reads run concurrently and for unrelated reasons,
  so `--input` hands content in as JSON rather than having a caller write a
  temporary vault (and `--overlay` hands in unwritten edits over the directory).
  There is one loader, so the sources cannot answer
  differently about the same text.
- **Filtering is two-phase.** A cheap regex pre-filter (`GrepStrategy`) narrows
  which files are read; correctness lives in the in-memory pass that follows. A
  pre-filter that returns too much is slow, one that returns too little is wrong
  — which is why query bugs hide in the strategy layer even when the DSL parser
  and the final filter both look right alone.

## Tests

```bash
AGENDA_VAULT_DIR=test-vault cargo test --lib -- --test-threads=1
```

The single thread is not optional: the scenarios share a vault. Each scenario is
a subfolder of `test-vault/` holding markdown with a `## Test Case` header that
says what it is for, and one test function in `src/integration_tests.rs`; write
tests use a `tempfile` vault instead, so they cannot disturb the scenarios.

`AGENTS.md` has the workflow rules, and `.agent/` is the memory vault — the
decisions, the traps and the live backlog. Read it before making changes.
