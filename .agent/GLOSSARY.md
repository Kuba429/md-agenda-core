# Glossary

Project-specific terms that may be unclear to newcomers or agents. For task-syntax basics (state/tag/property) see also `AGENTS.md` and `README.md`; this file goes one level deeper into the Rust implementation's own vocabulary.

## Vault

The user's directory of markdown files where tasks live (source of truth). Always addressed via `AGENDA_VAULT_DIR`, never hardcoded. See `AgendaConfig::vault_dir`.

## AgendaConfig

`config.rs` struct bundling `vault_dir`, `default_file` (`vault_dir/agenda.md`, used when no explicit file is given to `task_add`), and `tab_width` (indentation width used to compute `nest_level`, currently fixed at 4 — see the `// TODO: make tab width configurable` in `task.rs`).

## Task

A parsed representation of one bullet line with a state tag (`Task` struct in `task.rs`): `content`, `state`, `nest_level`, `tags`, `body` (raw line), `id` (`"filename:line"`), `parent`/`children`, `properties` (`IndexMap`, insertion-ordered so property order round-trips). A bullet with only non-state tags, or a non-bullet line with a state tag, is not a task — see `is_only_meta`/`has_state` in `task.rs`.

## Grep strategy

The plan `query.rs::analyze_query` derives from a parsed `FilterExpr` to decide *how* to search the vault before any in-memory filtering happens — one of `All`, `Tag`, `MultiTag`, `IncludeState`, `ExcludeState`, `Property`, or `Union` (a set of alternative strategies OR'd together, used when a query mixes filter kinds that no single ripgrep pattern can express — e.g. `tag:foo OR state:TODO`). `repository.rs::load_tasks_for_query` dispatches on the strategy variant to the matching `grep.rs` function. This two-phase design (cheap regex prefilter via `rg`, then precise in-memory `evaluate()` against the parsed `FilterExpr`) is why query correctness bugs tend to hide in the *strategy* layer even when the DSL parsing and the final filter both look right in isolation — always test end-to-end (parse → strategy → grep → filter), not the DSL parser alone.

## FilterExpr

The parsed AST of the query DSL (`query.rs`): `Tag`, `Property(key, Option<value>)`, `Title`, `State`, `And`, `Or`, `Not`. Built by `parse_query`, evaluated per-task by `evaluate()`, and turned into a `GrepStrategy` by `analyze_query()` for the pre-filter pass.

## Query DSL

The filter language accepted by `parse_query` — `tag:`, `property:key` / `property:key=value`, `state:`, `title:"..."`, boolean `AND`/`OR`, and `-` prefix negation, with parens for grouping. Documented for consumers (the frontend) in `API.md`; `query.rs` is the implementation source of truth.

## Backlinks section

Content between `<!-- BACKLINKS:START -->` and `<!-- BACKLINKS:END -->` markers in a file. Auto-excluded from all grep/task results (`backlinks.rs` + the backlink-line filtering in `grep.rs`) so that backlinked references to a task don't get double-counted as tasks themselves.

## TaskRepository

The trait (`repository.rs`) abstracting task storage (`load_tasks`/`save_tasks`). `MarkdownTaskRepository` is the only implementation — it composes `AgendaConfig` + the `grep`/`task` modules. Exists so callers (`cli.rs`) go through one seam rather than calling `grep`/`task` functions directly; also the extension point if a non-Markdown-file backend is ever added.

## State

The completion stage of a task, written as a single ALL-CAPS hashtag. Current full set lives in `grep::TASK_STATES` — check the code, not the README, since it has drifted before (see `LOG.md`, 2026-07-11 discovery entry).

## Tag vs Property

A **tag** (`#tagname`) is a free-form label with no built-in meaning. A **property** (`@key(value)`) is a typed key/value pair — it's what powers sorting, date grouping (`tasks_group_date`), and property-keyed grouping (`tasks_group_by_property`). When adding a new queryable/orderable attribute, it should almost always be a property, not a tag.
