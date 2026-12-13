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

## The code

The crate's one public module is `cli` (`main.rs` → `cli::get_output`); every other
module is `pub(crate)`, so the compiler reports what nothing calls. Where things live:

| module | what it owns |
|---|---|
| `cli` | argv → one JSON answer; plumbing only. One struct per subcommand: its flags, `run`, and whether it writes (`Command` / `JsonCommand`). |
| `config` | `AgendaConfig` — the vault, its source and `.agenda/config.json`. **Every entry point takes one**; nothing reads a global. |
| `source`, `scan`, `fs_utils`, `files`, `vault_path` | The one loader (`VaultSource`: a directory, handed-in content, or an overlay), the one vault walk, lossy line reading, whole-file commands, the one check of a vault-relative path (`VaultPath`). |
| `line` | What one line says, as text in and text out: indent, marker, inline code, tags, properties, `@id`, links. |
| `code_block`, `outline`, `outlined_file` | Which lines are code; the one outline rule (parent, end, children, path); load → edit → commit of a file. |
| `grep`, `query`, `repository` | The pre-filter, the DSL (`parse_query` → `FilterExpr`, `Query::prepare(..).tasks(..)`), and every read of tasks: `MarkdownTaskRepository`'s `task`, `task_by_uid`, `tree`, `children`, `parent`, `trees`, `with_ancestors`. |
| `task`, `task_edit`, `sort` | A line as a `Task`; the task writes (`task_change`, `task_set_fields`, `task_capture`); the one sort. |
| `bullet`, `bullet_search`, `search` | Any bullet by path or `@id`, and text search. |
| `index` | Durable ids: `index_vault` for the whole vault, `mint_id` for one new task. |
| `links`, `file_move` | Where links land, backlinks, and moving files with their links. |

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
