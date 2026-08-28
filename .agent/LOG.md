# Log

Durable rules, decisions and traps. **Not a history** — what shipped is in `git log`. `AGENTS.md`
holds the mechanical workflow and outranks this file for that.

## Code principles

- **Readability over cleverness.** Prefer explicit `match`/`if let` over dense combinator chains
  that hide control flow.
- **No `unwrap()`/`expect()` in library code** (`grep.rs`, `task.rs`, `query.rs`, `repository.rs`)
  — these run against user vaults and a panic kills the whole CLI invocation. Propagate `Result`.
  `unwrap()` is fine in `#[cfg(test)]` and `main.rs`'s top-level handling.
- **Deep modules.** Keep the public surface simple and stable — the functions `web/backend` and
  `cli.rs` actually call (`tasks_grep*`, `tasks_get`, `task_add`, `task_change_state`,
  `task_change_property`, `parse_query`/`filter_tasks`). Push complexity down:
  `query.rs`'s `GrepStrategy` analysis is entirely internal.
- **Separation of concerns is already structural** — `grep.rs` (search/regex strategy), `query.rs`
  (DSL parsing + strategy planning), `task.rs` (parsing, mutation, grouping), `repository.rs`
  (wiring), `cli.rs` (argv → calls → output). A new CLI flag should almost never need logic in
  `cli.rs` beyond plumbing. The `TaskRepository` trait exists so a non-Markdown backend is possible
  without touching `task`/`query`/`grep`; don't reach into `MarkdownTaskRepository` from outside
  `repository.rs`.
- **MVP, but never at the cost of correctness on vault-touching parsing/mutation.** Test-vault
  mistakes are cheap; vault-corrupting ones are not. A legitimately deferred step gets a `// TODO`.

## clap and the CLI declaration

- **Any flag whose value is user-written markdown needs `allow_hyphen_values = true`.** Without it
  clap sees the leading `- ` of a bullet, decides the value is an unknown flag, and exits 2 with
  empty stdout — *before* the subcommand runs, so the "errors are JSON on stdout" contract never
  holds. This is why nvim's outline saves failed "only sometimes": `-`-bulleted tasks failed,
  `*`-bulleted ones worked. Set on `Set::{line,title,body}`, `Add::title`, `Capture::title`,
  `Get::title`, `Date::expr`.
- **Deliberately *not* set on the `num_args = 1..` Vec flags** (`--property`, `--tag`): combining it
  with a multi-value arg makes clap swallow the *following flags* as values. `cli_hyphen_values`
  pins both halves.
- **These bugs live in the clap declaration, so scenario tests calling `task_set_fields` directly
  can never catch them.** Testing a CLI contract means parsing argv (`Args::parse_from`).
- **clap's duplicate-short-flag check is a debug-build panic, not a compile error** — `add` had
  `-t` on both `--title` and `--task-id`. After touching `Commands`, smoke-test the actual binary.

## Parsing and files

- **`filter_map(Result::ok)` over file lines deletes the user's data.** `file_lines_get_result`
  dropped any non-UTF-8 line, and since `TaskFileRef` writes every line back on any mutation, that
  line vanished the next time a task in the file changed state. Lines decode lossily now: U+FFFD is
  visible and recoverable, a missing line is neither.
- **All task file access goes through `TaskFileRef::load`/`::write`** (id → filename + validated
  line number + file lines). The "split id, join vault dir, read lines, bounds-check" dance was
  repeated in 8 places with drift — one copy resolved the path relative to cwd and was silently
  broken.
- **`body_end()` in `task.rs` is the single definition of where a body stops**, shared by the
  reader (`parse_task_body`) and the writer (`task_set_fields`). They must agree: when only the
  reader knew about interior blank lines, a `--body` write drained the wrong range and left
  orphaned body lines in the file. A blank line inside a body is content; a blank only ends a body
  if no deeper-indented line follows.
- **The state list is config, not a constant.** `AgendaConfig` owns `states` and `done_states`;
  `grep::TASK_STATES` survives only as the default `new()` seeds from. Never read the state list
  out of a README — read the config, or ask `agenda-core states`. A copy that happens to agree
  today is still a copy.
- **A refusal is cheaper than a half-supported path.** `--args-stdin` refuses `file-put` outright
  rather than letting its bytes be eaten as arguments — stdin cannot carry both.

## Identity

- **Two writers of an id, and the difference is what each may assume.** `index_vault` renumbers
  from the smallest free id after reading the whole vault, so it may fill gaps; `mint_id` hands out
  **one** id for a task being created and must land above everything, because it cannot know what a
  later pass will do with the gaps. Both read every id in the vault first — the sequence cache is a
  hint a hand-edit can already have overtaken, never the authority.
- **"Does this vault use ids?" is answered by the vault, not by a flag.** An empty set of ids makes
  `mint_id` answer `None`, so a never-indexed vault keeps its notes unmarked and an indexed one
  gets every new task identified. Nothing to keep in sync, nothing to migrate.

## Query and grep

- **The two-phase design means flag-based filtering only needs a *superset* grep.**
  `TaskFilters::apply` re-checks everything precisely in memory, so `TaskFilters::strategy()` can
  pick any single narrowing strategy without correctness risk. That is what made deleting
  `load_tasks_with_filter` safe.
- **Deduped the grep layer into one engine** (`grep_task_lines`) taking a `LineCheck` enum rather
  than six copy-pasted functions — the enum passes *intention*, not behaviour. Public
  `tasks_grep*` signatures stayed stable because they are the contract clients depend on.

## Rust housekeeping

- **`pub const X: Lazy<Regex>` is a trap** — `const` inlines the `Lazy` at every use site, so the
  regex recompiles on every call. Must be `static`. Fixing this took the suite from ~25s to ~0.5s.
  If a `Lazy`/`LazyLock` is declared `const`, it's a bug, full stop.
- **Core is not rustfmt-clean** — ~130 `cargo fmt --check` diffs across files nobody has touched.
  `cargo fmt` cannot be used to tidy after a change: it buries a 7-file diff in a 12-file one.
  Format by hand until core decides on rustfmt wholesale.
- **`clippy --fix` leaves the bodies of collapsed `if let … && …` blocks over-indented.** Re-indent
  by hand.
- **Options that only make sense together belong in a struct.** `TaskFields<'a>` (with `Default`)
  replaced seven positional options. One subtlety to preserve: `properties` is `Some` exactly when
  the flag was *given*, not when parsing produced a non-empty map — whether a field was asked for
  is what decides the `--line` conflict.
- **A "fold these two functions together" note can be a semantics decision in disguise.**
  `collect_backlinks_using_index` and its `_with_duplicates` variant are not equivalent —
  `extract_blocks_for_source` already returns every matching block per source, so the dup path
  double-counts when a source links the target twice. Left unfolded.

## Documentation

- **`API.md` here is the one CLI reference; the clients document their own use of it.** Both
  clients carried a copy and all three drifted independently — `--content` became `--title` (which
  broke nvim's capture outright), `--group` was documented for a year after removal (nvim was still
  *sending* it), and every copy had six states of nine.
- **A changelog inside a reference is sediment.** What is still true about behaviour belongs in the
  section documenting that behaviour; what changed is in `git log`. Same reasoning retired the
  function-by-function library reference in `README.md`, which named fields the struct no longer
  had. A table of *modules* cannot rot the same way, and `cargo doc` cannot rot at all.

## The backlog

- **Every TODO item carries `@effort(low|medium|high)` and `@priority(A|B|C|D)`**, in the app's own
  property syntax. The scales differ in kind on purpose — words for effort, letters for priority —
  so a line can never be misread as to which is which. "Pick the easiest task with the greatest
  impact" cannot be answered unless both are written down; the estimates need not be good, they
  need to be *recorded* and corrected in place.
- **Done work is deleted from the backlog, not archived in it.** A list of finished plans buries
  the live items.
