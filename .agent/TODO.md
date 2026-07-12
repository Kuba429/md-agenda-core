# TODO

## In Progress

- _(none yet)_

## Planned

- Make `compute_line_indent`'s tab width configurable — it still hardcodes tab = 2 spaces (`task.rs`), and `AgendaConfig` now carries both `tab_width` (4, body rendering) and `subtask_indent` (2, new subtasks). Unify the three; see the TODO in `config.rs`.
    - where possible, infer tab width from the file that the task is in
    - follow tab width used in this file
        - otherwise, fallback to config defined
- Fold `collect_backlinks_using_index` into `collect_backlinks_using_index_with_duplicates` (or drop it) — only tests call the non-duplicates variant; see the TODO in `backlinks.rs`.
- Make `tasks_sort`'s default criteria (`scheduled`, `priority`) config-driven — currently hardcoded in `task.rs`; blocked on `tasks_sort` not taking a config parameter (signature ripples into tests and callers).
- Remove `src/integration_tests_DEP.rs` and `test-vault-DEP/` if they're confirmed superseded by `integration_tests.rs`/`test-vault` (currently unclear whether they're dead weight or a reference kept intentionally — confirm with the user before deleting).
    - user: they are dead weight - remove them 
- `TaskRepository::save_tasks` is a no-op stub — implement or remove once a caller needs whole-vault writes.

## Ideas

- _(none yet)_

## AI Suggestions

- _(none yet)_

## Done (2026-07-11, refactor pass)

- Collapsed the six ~100-line near-identical `tasks_grep*` functions in `grep.rs` into one `grep_task_lines` engine + a `LineCheck` intent enum; public signatures unchanged.
- Routed all task file access in `task.rs` through `TaskFileRef` (load + bounds-check + write); deduped parent search, child scanning (`scan_direct_child_lines`), task-line rendering (`task_line_render`), and subtask insert-position logic.
- Reimplemented `--parent-of` (was neutered at `cli.rs:145`) via `task_parent_get`; added `parent-of-basic` scenario + 3 integration tests.
- Migrated `cli.rs` off deprecated `load_tasks_with_filter` (deleted) onto `GrepStrategy`-based `load_tasks_for_query`; flag filters map to a strategy via `TaskFilters::strategy()`.
- Bundled the six `get` filter flags into `TaskFilters` with one `apply()`; moved `include_children`/`include_ancestors` tree-building out of `cli.rs` into `task.rs` (`tasks_resolve_trees`, `tasks_attach_ancestors`).
- Config-driven: `capture_file`, `default_state`, `subtask_indent` added to `AgendaConfig`.
- Fixed: `task_add` with a parent resolved the file relative to cwd instead of the vault dir.
- Fixed: `add` subcommand panicked — `--title` and `--task-id` both declared short flag `-t`.
- Fixed: regex `Lazy` statics were `pub const`, recompiling every regex on each use; now `static` (test suite 25s → 0.5s).
- Updated `README.md`: states list includes `ARCHIVED`; `task_parent_get` signature.
- Removed dead `utils.rs`.
