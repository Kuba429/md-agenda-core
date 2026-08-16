# Glossary

Project-specific terms that may be unclear to newcomers or agents. For task-syntax basics (state/tag/property) see also `AGENTS.md` and `README.md`; this file goes one level deeper into the Rust implementation's own vocabulary.

## Vault

The user's directory of markdown files where tasks live (source of truth). Addressed via the top-level `--vault-dir` flag, which both clients pass, falling back to the `AGENDA_VAULT_DIR` environment variable. Never hardcoded. See `AgendaConfig::vault_dir`.

## AgendaConfig

`config.rs` struct bundling `vault_dir`, `default_file` (`vault_dir/agenda.md`, used when no explicit file is given to `task_add`), and `tab_width` (how far a body is indented under its task line, and what a tab counts as when indentation is measured — fixed at 4 and 2 respectively; see the `// TODO: make tab width configurable` at `task.rs::compute_line_indent`).

## Task

A parsed representation of one bullet line with a state tag (`Task` struct in `task.rs`): `title` (the text with state, tags and properties lifted out), `state`, `tags`, `raw` (the original line verbatim), `body` (the lines nested under it), `id` (`"filename:line"`), `parent`/`children`, `properties` (`IndexMap`, insertion-ordered so property order round-trips), and `uid` (present only once indexed). A bullet with only non-state tags, or a non-bullet line with a state tag, is not a task — see `is_only_meta`/`has_state` in `task.rs`.

**Field names are the contract, and no client typechecks them.** The plugin rendered every task
with an empty title for months because it read `task.content`, a field that had been renamed to
`title`. When touching a field name, read the struct — do not trust existing client code.

## Grep strategy

The plan `query.rs::analyze_query` derives from a parsed `FilterExpr` to decide *how* to search the vault before any in-memory filtering happens — one of `All`, `Tag`, `MultiTag`, `IncludeState`, `ExcludeState`, `Property`, or `Union` (a set of alternative strategies OR'd together, used when a query mixes filter kinds that no single ripgrep pattern can express — e.g. `tag:foo OR state:TODO`). `repository.rs::load_tasks_for_query` dispatches on the strategy variant to the matching `grep.rs` function. This two-phase design (cheap regex prefilter via `rg`, then precise in-memory `evaluate()` against the parsed `FilterExpr`) is why query correctness bugs tend to hide in the *strategy* layer even when the DSL parsing and the final filter both look right in isolation — always test end-to-end (parse → strategy → grep → filter), not the DSL parser alone.

## FilterExpr

The parsed AST of the query DSL (`query.rs`): `Tag`, `Property(key, Option<value>)`, `Title`, `State`, `And`, `Or`, `Not`. Built by `parse_query`, evaluated per-task by `evaluate()`, and turned into a `GrepStrategy` by `analyze_query()` for the pre-filter pass.

## Query DSL

The filter language accepted by `parse_query` — `tag:`, `property:key` / `property:key=value`, `state:`, `title:"..."`, boolean `AND`/`OR`, and `-` prefix negation, with parens for grouping. Documented for consumers (the frontend) in `API.md`; `query.rs` is the implementation source of truth.

## Backlinks section

Content between `<!-- BACKLINKS:START -->` and `<!-- BACKLINKS:END -->` markers in a file. Auto-excluded from all grep/task results (`backlinks.rs` + the backlink-line filtering in `grep.rs`) so that backlinked references to a task don't get double-counted as tasks themselves.

## TaskRepository

The trait (`repository.rs`) abstracting task storage — one method, `load_tasks`. `MarkdownTaskRepository` is the only implementation, and carries the richer reads (`load_all_tasks`, `load_tasks_for_query`) as inherent methods — it composes `AgendaConfig` + the `grep`/`task` modules. Exists so callers (`cli.rs`) go through one seam rather than calling `grep`/`task` functions directly; also the extension point if a non-Markdown-file backend is ever added.

## State

The completion stage of a task, written as a single ALL-CAPS hashtag. The live set is `AgendaConfig::states` (with `done_states` beside it); `grep::TASK_STATES` is only the 9-state default `AgendaConfig::new` seeds from. Ask `agenda-core states` rather than reading either the constant or the README (see `LOG.md`, 2026-07-11 discovery entry).

## Tag vs Property

A **tag** (`#tagname`) is a free-form label with no built-in meaning. A **property** (`@key(value)`) is a typed key/value pair — which is what makes sorting, comparison and date arithmetic possible at all. When adding a new queryable or orderable attribute, it should almost always be a property, not a tag. (*Grouping* by one is the client's job: core sorts, and has no `--group`.)

## TaskFileRef

`task.rs`-internal struct: a task id resolved to its file — filename, full path, validated 1-based line number, and the file's lines — plus a `write()` back. The single seam every read/mutate function uses to touch a task's file.

## LineCheck

`grep.rs`-internal enum describing what a grepped line must satisfy beyond the rg pattern (`PatternOnly` / `TaskLine` / `TaggedTaskLine`). The intent parameter of the single `grep_task_lines` engine behind all public `tasks_grep*` functions.

## VaultSource

`source.rs` — the one loader every read goes through, and the reason `--vault-dir` and `--input`
cannot answer differently about the same text. A `Directory` source reads the user's vault; an
`Input` source is a JSON map of path to content handed in on the command line, used by clients
that have the text but do not want it on disk. **Parsing never writes**, which is why `--input`
exists at all: copying a vault to a temp directory per read would be both a write and a race, with
many readers running at once for unrelated reasons. `is_writable()` is what refuses a mutation
against an `Input` source. An anti-divergence test reads every scenario both ways and diffs the JSON.

## uid vs id

A task's `id` is `"filename:line"` — an **address**, which changes the moment a line is inserted
above it. Its `uid` is its **identity**: an `@id(...)` in the line itself, hoisted out of
`properties` into `Task.uid` so it renders as nothing in any client and no client has to hide it.
`get --uid` resolves one back to a task. Written by `index` for the whole vault and by `mint_id`
for one task being created — but only in a vault that already has ids, so a vault that has never
been indexed has none. Every id in the API is still the address.

## Index

`index.rs` — `index_vault` walks every file and writes an `@id(...)` into every task line that has
none, answering an `IndexReport`. Ids are spelled in a bijective `1`-`9` `a`-`z` alphabet (no zero,
so every number has exactly one spelling and `z` is followed by `11`), handed out from the smallest
free number so gaps left by deleted tasks are refilled. The whole vault is read before the first id
is allocated, because a candidate must be checked against ids further down the vault too. It
rewrites every file, so callers treat it as a deliberate act, never a side effect of reading.

## TaskFields

`task.rs` — the options `task_set_fields` writes, bundled in one struct with `Default` instead of
seven positional `Option`s. A field is `Some` exactly when the **flag was given**, not when parsing
produced something non-empty: whether the caller asked for a field is what decides the `--line`
conflict.

## body_end

`task.rs` — the single definition of where a task's body stops, shared by the reader
(`parse_task_body`) and the writer (`task_set_fields`). A blank line *inside* a body is content;
a blank line ends the body only when no deeper-indented line follows. Reader and writer must agree
or a `--body` write drains the wrong range and orphans lines in the file.

## `--args-stdin`

`cli.rs` — argv caps near 128 KB (`MAX_ARG_STRLEN`) and a task body reaches it, so the whole
argument vector can arrive as a JSON array on stdin instead. `file-put` is **refused** outright
under it rather than half-supported: stdin cannot carry both the arguments and the bytes.

## TaskFilters

`cli.rs` struct bundling the `get` command's filter flags (state, exclude-state, tag, property, title, query). `apply()` runs them all in-memory; `strategy()` picks the grep pre-filter. Handlers take one of these instead of six loose parameters.
