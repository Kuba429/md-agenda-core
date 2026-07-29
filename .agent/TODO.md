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

## Intake — how a request from the user becomes items in this file

The standing procedure is written out once, in `web/frontend/.agent/TODO.md`, and applies
here unchanged: take the user's words as the requirement, ground the item in the code
before filing it, split out anything only they can answer into **Needs Decision** (options
+ a recommendation + `@blocks`), check it against decisions already made, say what it
breaks, route by who is blocked, number stably (`D<n>` decisions), and then do whatever is
unblocked in the same pass. The user should never have to restate this.

## Needs Decision

- _(none)_

## Needs Review

- _(none)_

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

## Ideas

- _(none)_

## AI Suggestions

### Pending

- #TODO two files with the same stem in different directories collide in the backlink index
  @effort(medium) @priority(C)
  - Found while deleting `scan_dir_recursive`'s dead `vault_path`. `scan_vault_files` keys on
    the **basename stem**, and `files_map` is a `HashMap<String, PathBuf>`, so `a/notes.md` and
    `b/notes.md` are one key and the later scan wins — one of them silently has no backlinks.
  - The key is right for the syntax: a `[[link]]` names a file by its stem alone, so an index
    keyed on the vault-relative path could not be looked up from a link. The question is what
    an *ambiguous* link should do — pick the nearest, pick both, or report the collision — and
    that is a syntax decision, not an implementation one. Decide before changing anything.

## Decisions — answered 2026-07-25

- **C1 · Should a file round-trip byte-exactly?** → **No change.** A file normalises on
  write (LF endings, a trailing newline, `U+FFFD` for undecodable bytes) and that is now a
  written guarantee rather than an accident — see the module doc on `fs_utils`. What *is*
  guaranteed is the part that matters: the number of lines and their order never change, so
  a line is never lost. Rebuilding the representation to preserve bytes would mean giving up
  `Vec<String>`, which every module is written against.

## Done

- **#DONE Arguments can arrive on stdin** — `agenda-core --args-stdin` (that flag and nothing else) reads a JSON array of strings from stdin and dispatches it exactly as if it had been argv. Exists because argv does not stretch: `MAX_ARG_STRLEN` caps a single argument near 128 KB, and a task body is ordinary user text that reaches it — proven, not assumed, since the same 390 KB body writes fine over stdin and dies with `argument list too long` over argv. `file-put` is refused on this route with a clear message rather than having its bytes eaten as arguments, because stdin cannot carry both. Decoding is a pure `args_from_json` so the rule is testable without a process (7 cases: quotes/backslashes/newlines survive, an empty argument survives, non-array and non-string bodies are named). This is the core half of the web's D16 — the escaping half needed no core change, since the backend always spawned with a real array and never a shell.

- **#DONE Clippy sweep, 32 warnings down to 5** — `cargo clippy --fix` applied 24 mechanically (`collapsible_if`, `or_insert_with`→`or_default`, `needless_borrow`, `push_str` of a one-char literal, `map_or`→`is_some_and`, a manual `strip_suffix`, an elided lifetime), on its own commit with the 253-test suite green either side. Two things worth knowing for next time: **`clippy --fix` leaves the bodies of collapsed `if let … && …` blocks over-indented**, and they had to be re-indented by hand — because **core is not rustfmt-clean to begin with** (129 `cargo fmt --check` diffs across files nobody touched, including `integration_tests.rs`, `grep.rs`, `main.rs`), so running `cargo fmt` to fix the indentation would have buried a 7-file diff in a 12-file one. Deciding whether core adopts rustfmt wholesale is its own task.

- **#DONE `task_set_fields` takes a named struct** — `TaskFields<'a>` (`title`, `state`, `properties`, `tags`, `clear_tags`, `clear_properties`, `body`, `#[derive(Default, Clone, Copy)]`) replaces the run of seven positional options; `task_set_fields` is 3 arguments and `handle_set` is 4, both clippy-clean. The `has_fields` check moved onto the struct as `TaskFields::any_set()`. One subtlety preserved deliberately: `properties` is `Some` exactly when the `--property` flag was *given*, not when parsing produced a non-empty map — whether a field was asked for is what decides the `--line` conflict, and a `--property` value core could not parse is still an asked-for field. Test call sites went from nine positional `None`s to `&TaskFields { body: Some(…), ..Default::default() }`. Verified live on a scratch vault: title+property+tag, state, and all three 400 paths (line/field conflict, no field, invalid state).

- **#DONE `scan_dir_recursive`'s `vault_path` deleted** — read before deleting, as the note asked: it was threaded through the recursion and never read, and nothing was missing. The keys are basename stems on purpose, because that is what a `[[link]]` names; documented on the function. The same read turned up the stem-collision hazard, now filed above.

- **#DONE A line that will not decode is no longer dropped** — `file_lines_get_result` ended in `filter_map(Result::ok)`, which silently discards any line that is not valid UTF-8. Since `TaskFileRef` holds every line of a file and writes all of them back on any mutation, a dropped line was a line **deleted from the user's vault** the next time any task in that file changed state — proven by a failing test first (a three-line file read back as two). Now reads bytes and decodes each line lossily: the bad byte becomes U+FFFD, which is visible and recoverable, where a missing line is neither. Splitting is pinned to match `BufRead::lines()` exactly (CRLF, trailing newline, empty file). The wider question this exposes — whether a file should round-trip byte-exactly at all — was answered as C1 below: it should not, and the normalisation is now documented on the `fs_utils` module.

- **#DONE Unify the three notions of indent width** — new subtasks now infer their indent from the file's own convention: `task::child_indent` copies the parent's existing child-bullet indentation and only falls back to `config.subtask_indent` when the parent has no child to copy (both `task_add` and capture-under-parent use it). Body rendering keeps `tab_width` — a deliberately separate concern (a sibling's step vs. a body's layout), documented on the field. `compute_line_indent`'s tab=2 is left as-is: it is a *measurement* heuristic for comparing existing indentation, not a creation step, and threading config into its ~10 call sites (several without a config in scope) buys nothing here. Tests: `test_child_indent_*`.

- **#DONE States are dynamic and config-driven** — `AgendaConfig` now owns `states` (cycle order) and `done_states`, with `state_next`/`state_prev`/`is_valid_state`/`is_done_state`. The old `TASK_STATES` const survives only as the default list `new()` seeds from; `grep.rs`/`query.rs`/`task.rs` all thread `config.states` instead of the const. New `agenda-core states` command emits `{ states, done }` so clients (nvim hardcodes `M.states`, web hardcodes its own) can read the vocabulary from core instead of duplicating it. Follow-ups: no config *file* loader in core yet, so custom states are set by constructing a different `AgendaConfig` (code) — a loader is a separate task; and `task_change_state` still does not auto-stamp `@doneAt` on entering a done state (clients do it), which `is_done_state` now makes trivial if wanted.

- **#DONE `TaskRepository::save_tasks` was a no-op stub** — removed. Zero callers (whole-vault writes go nowhere); the trait now carries only `load_tasks`. YAGNI over a stub that pretends to persist.

- **#DONE `Fold collect_backlinks_using_index` into `_with_duplicates`** — investigated, deliberately NOT folded. The variants are not equivalent: `extract_blocks_for_source` already returns *every* matching block per source, so `_with_duplicates` (which iterates one source per link occurrence and extends) double-counts when a source links the target more than once. `test_collect_backlinks_index_partial_matches` expects 2 blocks; the dup path would yield 4. Folding is a real semantics decision (which is production correct?), not the low-effort rename the TODO assumed — left in place, and flags a likely over-count in the production dup path worth a separate look.
