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
  - also make it possible to sort by tag - tasks that have the tag come before those that don't

- LATER **Fold `collect_backlinks_using_index` into the `_with_duplicates` variant** @effort(low) @priority(C)
  - Only tests call the non-duplicates one. See the TODO in `backlinks.rs`.

- **`TaskRepository::save_tasks` is a no-op stub** @effort(low) @priority(C)
  - Implement it, or remove it, once a caller actually needs whole-vault writes.
  - decide whether this is a good direction. delete the task if it is not

* States should be dynamic and config driven. Define all states
    * define which states are considered "done" (DONE, ARCHIVED, CANCELED)

## Ideas

- _(none)_

## AI Suggestions

- _(none)_


