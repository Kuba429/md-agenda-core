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

- **#DONE A line that will not decode is no longer dropped** — `file_lines_get_result` ended in `filter_map(Result::ok)`, which silently discards any line that is not valid UTF-8. Since `TaskFileRef` holds every line of a file and writes all of them back on any mutation, a dropped line was a line **deleted from the user's vault** the next time any task in that file changed state — proven by a failing test first (a three-line file read back as two). Now reads bytes and decodes each line lossily: the bad byte becomes U+FFFD, which is visible and recoverable, where a missing line is neither. Splitting is pinned to match `BufRead::lines()` exactly (CRLF, trailing newline, empty file). The wider question this exposes — whether a file should round-trip byte-exactly at all — is C1 under Needs Decision.

- **#DONE Unify the three notions of indent width** — new subtasks now infer their indent from the file's own convention: `task::child_indent` copies the parent's existing child-bullet indentation and only falls back to `config.subtask_indent` when the parent has no child to copy (both `task_add` and capture-under-parent use it). Body rendering keeps `tab_width` — a deliberately separate concern (a sibling's step vs. a body's layout), documented on the field. `compute_line_indent`'s tab=2 is left as-is: it is a *measurement* heuristic for comparing existing indentation, not a creation step, and threading config into its ~10 call sites (several without a config in scope) buys nothing here. Tests: `test_child_indent_*`.

- **#DONE States are dynamic and config-driven** — `AgendaConfig` now owns `states` (cycle order) and `done_states`, with `state_next`/`state_prev`/`is_valid_state`/`is_done_state`. The old `TASK_STATES` const survives only as the default list `new()` seeds from; `grep.rs`/`query.rs`/`task.rs` all thread `config.states` instead of the const. New `agenda-core states` command emits `{ states, done }` so clients (nvim hardcodes `M.states`, web hardcodes its own) can read the vocabulary from core instead of duplicating it. Follow-ups: no config *file* loader in core yet, so custom states are set by constructing a different `AgendaConfig` (code) — a loader is a separate task; and `task_change_state` still does not auto-stamp `@doneAt` on entering a done state (clients do it), which `is_done_state` now makes trivial if wanted.

- **#DONE `TaskRepository::save_tasks` was a no-op stub** — removed. Zero callers (whole-vault writes go nowhere); the trait now carries only `load_tasks`. YAGNI over a stub that pretends to persist.

- **#DONE `Fold collect_backlinks_using_index` into `_with_duplicates`** — investigated, deliberately NOT folded. The variants are not equivalent: `extract_blocks_for_source` already returns *every* matching block per source, so `_with_duplicates` (which iterates one source per link occurrence and extends) double-counts when a source links the target more than once. `test_collect_backlinks_index_partial_matches` expects 2 blocks; the dup path would yield 4. Folding is a real semantics decision (which is production correct?), not the low-effort rename the TODO assumed — left in place, and flags a likely over-count in the production dup path worth a separate look.

## Needs Decision

- **C1 · Should a file round-trip byte-exactly?** @effort(high) @priority(B)
  - A file is read into `Vec<String>` and written back whole by `TaskFileRef`, so the
    representation *is* the format. The undecodable-line bug (fixed 2026-07-25) was one
    consequence; the general one is that anything `Vec<String>` cannot hold is normalised on
    the next write. Today that means: a byte that is not valid UTF-8 becomes U+FFFD, CRLF
    endings become LF, and a file with no trailing newline gains one (`file_lines_write`
    always `writeln!`s).
  - **(a) Accept normalisation, document it.** *Recommended* — it is what the crate already
    does, it keeps `Vec<String>` (which every module is written against), and a markdown vault
    is text. Write the guarantee down so clients can rely on it.
  - (b) Preserve bytes and line endings exactly. Correct for any file, but means carrying the
    original bytes alongside the lines and rewriting only the span that changed — a change to
    the crate's central data structure, and to every caller that indexes `lines`.

## Ideas

- _(none)_

## AI Suggestions

### Pending

- #TODO 33 clippy warnings, 25 of them auto-fixable @effort(low) @priority(C)
  - `cargo clippy --fix --lib -p agenda-core` applies 25 of them mechanically. The bulk is
    `collapsible_if` (10), `or_insert_with` where `or_default` says it (4), `needless_borrow`
    (3), `&Vec` where `&[_]` would do (2), `map_or` simplifications (2).
  - Worth doing in one commit *on its own*, with the full suite either side, so that the diff
    is reviewable as "no behaviour change" — mixing it into a feature commit is what makes a
    mechanical change unreviewable.

- #TODO two functions take 9 and 10 arguments @effort(medium) @priority(C)
  - `cli.rs:396 handle_set` (10) and `task.rs:723 task_set_fields` (9). Both are the same
    shape: a config, an id, and a run of `Option<&str>` fields that must be passed positionally
    — so adding a field means touching every caller, and a call site says nothing about which
    `Option` is which. A `TaskFields` struct with named fields would make both self-describing
    and make the CLI→task hand-off one value instead of eight.

- #TODO `backlinks.rs:158` — `vault_path` is only used to pass itself down @effort(low) @priority(D)
  - `scan_dir_recursive` threads `vault_path` through the recursion and never reads it.
    Either it was meant to be used (a relative-path calculation that got dropped?) or it is
    dead weight on the signature. Read it before deleting — clippy cannot tell which.


