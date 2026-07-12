# TODO

Every item carries `@effort(low|medium|high)` and `@priority(A|B|C|D)`, in the
app's own property syntax, so that "what next" is decided against something
written down rather than re-argued each session.

- **effort** — `low` under an hour · `medium` a session · `high` spans sessions,
  or crosses the `core`/`web` boundary.
- **priority** — `A` user-facing or blocking · `B` worth doing · `C` hygiene ·
  `D` nice to have.

Pick by the ratio, not by what is freshest. Correct an estimate in place when it
turns out wrong — a wrong one is worse than none.

## In Progress

- _(none)_

## Planned

- **Unify the three notions of indent width** @effort(medium) @priority(B)
  - `compute_line_indent` hardcodes tab = 2 spaces (`task.rs`), while `AgendaConfig` carries both `tab_width` (4, body rendering) and `subtask_indent` (2, new subtasks). See the TODO in `config.rs`.
  - Prefer inferring the width from the file the task lives in and following that file's own convention; fall back to the config only when the file says nothing.

- **Natural-language date resolution** @effort(high) @priority(B)
  - A `date` subcommand (`agenda-core date --expr "next friday"`): pass `2025-09-29` / `2025-09-29T15:49` through unchanged, resolve `today` / `today+3` / `today-7` natively, otherwise shell out to GNU `date -d` (argv, never a shell string). Answer `{ input, date }`, with `date: null` when it does not resolve — a null is a normal answer here, not an error.
  - This is half a feature: the frontend drives it, and the full plan is in `web/frontend/.agent/TODO.md` item 2.

- **Make `tasks_sort`'s default criteria config-driven** @effort(medium) @priority(C)
  - `scheduled`, `priority` are hardcoded in `task.rs`. Blocked on `tasks_sort` not taking a config parameter — the signature ripples into tests and callers.

- **Fold `collect_backlinks_using_index` into the `_with_duplicates` variant** @effort(low) @priority(C)
  - Only tests call the non-duplicates one. See the TODO in `backlinks.rs`.

- **`TaskRepository::save_tasks` is a no-op stub** @effort(low) @priority(C)
  - Implement it, or remove it, once a caller actually needs whole-vault writes.

## Ideas

- _(none)_

## AI Suggestions

- _(none)_

## Done (2026-07-12)

- Removed `src/integration_tests_DEP.rs` (1222 lines) and `test-vault-DEP/` (300K). No `mod` declaration referenced the file, so it never compiled or ran — dead weight superseded by `integration_tests.rs` / `test-vault`, which the user had already confirmed.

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
