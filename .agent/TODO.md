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

- **Natural-language date resolution** @effort(high) @priority(B)
  - A `date` subcommand (`agenda-core date --expr "next friday"`): pass `2025-09-29` / `2025-09-29T15:49` through unchanged, resolve `today` / `today+3` / `today-7` natively, otherwise shell out to GNU `date -d` (argv, never a shell string). Answer `{ input, date }`, with `date: null` when it does not resolve — a null is a normal answer here, not an error.
  - This is half a feature: the frontend drives it, and the full plan is in `web/frontend/.agent/TODO.md` item 2.

- **Make `tasks_sort`'s default criteria config-driven** @effort(medium) @priority(C)
  - `scheduled`, `priority` are hardcoded in `task.rs`. Blocked on `tasks_sort` not taking a config parameter — the signature ripples into tests and callers.
  - also make it possible to sort by tag - tasks that have the tag come before those that don't

- LATER **Fold `collect_backlinks_using_index` into the `_with_duplicates` variant** @effort(low) @priority(C)
  - Only tests call the non-duplicates one. See the TODO in `backlinks.rs`.

## Done

- **#DONE Unify the three notions of indent width** — new subtasks now infer their indent from the file's own convention: `task::child_indent` copies the parent's existing child-bullet indentation and only falls back to `config.subtask_indent` when the parent has no child to copy (both `task_add` and capture-under-parent use it). Body rendering keeps `tab_width` — a deliberately separate concern (a sibling's step vs. a body's layout), documented on the field. `compute_line_indent`'s tab=2 is left as-is: it is a *measurement* heuristic for comparing existing indentation, not a creation step, and threading config into its ~10 call sites (several without a config in scope) buys nothing here. Tests: `test_child_indent_*`.

- **#DONE States are dynamic and config-driven** — `AgendaConfig` now owns `states` (cycle order) and `done_states`, with `state_next`/`state_prev`/`is_valid_state`/`is_done_state`. The old `TASK_STATES` const survives only as the default list `new()` seeds from; `grep.rs`/`query.rs`/`task.rs` all thread `config.states` instead of the const. New `agenda-core states` command emits `{ states, done }` so clients (nvim hardcodes `M.states`, web hardcodes its own) can read the vocabulary from core instead of duplicating it. Follow-ups: no config *file* loader in core yet, so custom states are set by constructing a different `AgendaConfig` (code) — a loader is a separate task; and `task_change_state` still does not auto-stamp `@doneAt` on entering a done state (clients do it), which `is_done_state` now makes trivial if wanted.

- **#DONE `TaskRepository::save_tasks` was a no-op stub** — removed. Zero callers (whole-vault writes go nowhere); the trait now carries only `load_tasks`. YAGNI over a stub that pretends to persist.

- **#DONE `Fold collect_backlinks_using_index` into `_with_duplicates`** — investigated, deliberately NOT folded. The variants are not equivalent: `extract_blocks_for_source` already returns *every* matching block per source, so `_with_duplicates` (which iterates one source per link occurrence and extends) double-counts when a source links the target more than once. `test_collect_backlinks_index_partial_matches` expects 2 blocks; the dup path would yield 4. Folding is a real semantics decision (which is production correct?), not the low-effort rename the TODO assumed — left in place, and flags a likely over-count in the production dup path worth a separate look.

## Ideas

- _(none)_

## AI Suggestions

- _(none)_


