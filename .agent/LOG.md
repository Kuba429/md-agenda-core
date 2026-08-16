# Log

Durable project memory: decisions, lessons, discoveries, constraints, and wrong assumptions.

## 2026-07-13

### Lesson

- **Any flag whose value is user-written markdown needs `allow_hyphen_values = true`.** Without it clap sees the leading `- ` of a bullet, decides the value is an unknown flag, and exits 2 with an empty stdout — *before* the subcommand runs. The caller gets no JSON at all, so every "the CLI reports errors as JSON on stdout" assumption downstream breaks and the error surfaces as a mystery.
- This is why nvim's outline mode failed "only sometimes": `set --line`/`set --body` worked for a `*`-bulleted task and failed for a `-`-bulleted one. `--title` had it too (a title like `-5 degrees`), and `capture --title` was affected identically.
- Now set on `Set::{line,title,body}`, `Add::title`, `Capture::title`, `Get::title` — joining `Date::expr`, which had it from the start.
- **Deliberately *not* set on the `num_args = 1..` Vec flags** (`--property`, `--tag`): combining `allow_hyphen_values` with a multi-value arg makes clap swallow the *following flags* as values. There is a regression test (`cli_hyphen_values`) pinning both halves — that a `- ` value parses, and that a `--state` after it is still a flag.
- Corollary: these bugs live in the clap *declaration*, so the scenario tests that call `task_set_fields` directly can never catch them. Testing a CLI contract means parsing argv (`Args::parse_from`).

## 2026-07-11

### Decision

- Created the `.agent/` memory vault, mirrored from `web/frontend/.agent/` and curated for a Rust CLI/library.
- Why: preserve lessons, document decisions, and improve shared understanding without heavy documentation. Workflow mechanics (TDD process, commit format, test-vault rules) stay in `AGENTS.md`; this vault is for rationale and discoveries.

### Decision

- Adopted code principles, adapted for Rust from the ones already in effect in `web/frontend`:

#### 1. Readability over cleverness.

- Prefer explicit `match`/`if let` over dense combinator chains when the chain hides control flow (e.g. deeply nested `.and_then()`/`.map()` on `Option`/`Result`).
- Don't reach for `unwrap()`/`expect()` in library code (`grep.rs`, `task.rs`, `query.rs`, `repository.rs`) — these run against user vaults and a panic kills the whole CLI invocation. Propagate `Result` instead; `unwrap()` is only acceptable in `#[cfg(test)]` code and `main.rs`'s top-level error handling.
- Plain `if`/`match` is fine when it makes a decision clearer than a one-liner would.

#### 2. Deep modules.

- Keep the public surface (the functions `web/backend` and `cli.rs` actually call — `tasks_grep*`, `tasks_get`, `task_add`, `task_change_state`, `task_change_property`, `parse_query`/`filter_tasks`) simple and stable.
- Push complexity down into the module: e.g. `query.rs`'s `GrepStrategy` analysis/union/intersection logic is entirely internal — callers just get a regex pattern or a `Vec<Task>` back.
- Don't take this to an extreme — it's a general rule, not a universal solution.

### Lesson

- Use MVP methodology: prefer iterating fast over building perfectly the first time, consistent with the test-first workflow in `AGENTS.md` (write the failing test, then the minimum code to pass it).
- When a step can be legitimately deferred, leave a `// TODO:` comment marking it (see `task.rs:203`, where the indent width is fixed at 2 with a note that it should be config) rather than silently shipping a half-behavior.
- Guardrail: never sacrifice correctness for speed on parsing/mutation logic that touches the user's actual vault files — those are hard to reverse if wrong. Test-vault-only mistakes are cheap; vault-corrupting mistakes are not.

### Lesson

- Separation of concerns is already structurally enforced by the module boundaries: `grep.rs` (search/regex strategy), `query.rs` (filter DSL parsing + `GrepStrategy` planning), `task.rs` (parsing lines into `Task`, mutation, grouping/sorting), `repository.rs` (wires config + grep strategy + task parsing together), `cli.rs` (argument parsing → calls into the above, formats output). Respect this when adding features: a new CLI flag should almost never need new logic in `cli.rs` beyond argument plumbing.
- The `TaskRepository` trait plus `MarkdownTaskRepository` exist so a future non-Markdown-file backend is possible without touching `task`/`query`/`grep`. Don't reach into `MarkdownTaskRepository`-specific internals from outside `repository.rs`.

### Discovery

- **The state list is config, not a constant.** `AgendaConfig` owns `states` (cycle order) and `done_states`; `grep::TASK_STATES` survives only as the default list `new()` seeds from (`config.rs:66`) — 9 states. Never read the state list out of the README; read the config, or ask `agenda-core states`. The README has since caught up (it lists all nine as of 2026-08-15), which is the point: a copy that happens to agree today is still a copy.

## 2026-07-11 (refactor pass)

### Decision

- Deduped the grep layer into one engine (`grep_task_lines`) that takes a `LineCheck` enum instead of six copy-pasted functions.
- Why: the enum passes *intention* (keep all matches / task lines only / tagged task lines) rather than behavior — no callbacks, matching the deep-modules principle. Public `tasks_grep*` signatures stayed stable because they are the contract `web/backend` and `repository.rs` depend on.

### Decision

- All task file access in `task.rs` goes through `TaskFileRef::load` (id → filename + validated line number + file lines) and `TaskFileRef::write`.
- Why: the "split id, join vault dir, read lines, bounds-check" dance was repeated in 8 places with subtle drift — one copy (`task_add`) resolved the path relative to cwd instead of the vault and was silently broken. A single seam makes that class of bug impossible to reintroduce quietly.

### Lesson

- `pub const X: Lazy<Regex>` is a trap: `const` means the `Lazy` is *inlined at every use site*, so the regex recompiles on every call — the opposite of what `Lazy` is for. Must be `static`. Fixing this took the test suite from ~25s to ~0.5s.
- What to remember: if a `Lazy`/`LazyLock` is declared `const`, it's a bug, full stop.

### Lesson

- clap's duplicate-short-flag check is a debug-build panic, not a compile error: `add` had `-t` on both `--title` and `--task-id` and the whole subcommand panicked at runtime. Tests never caught it because they call handler functions directly, not the binary.
- What to remember: after touching `Commands`, smoke-test the actual binary (each subcommand once) — unit tests bypass clap entirely.

### Lesson

- The two-phase query design means flag-based filtering only needs a *superset* grep: `TaskFilters::apply` re-checks everything precisely in memory, so `TaskFilters::strategy()` can pick any single narrowing strategy (include-states beats tag beats property beats exclude) without correctness risk. This is what made deleting `load_tasks_with_filter` safe.

## Identity

### Lesson

- **Two writers of an id, and the difference between them is what each is allowed to assume.**
  `index_vault` renumbers from the smallest free id after reading the whole vault, so it may fill
  gaps; `mint_id` hands out **one** id for a task being created and must land above everything,
  because it cannot know what a later pass will do with the gaps it would otherwise sit in. Both
  read every id in the vault first — the sequence cache is a hint a hand-edit can already have
  overtaken, never the authority.
- **"Does this vault use ids?" is answered by the vault, not by a flag.** An empty set of ids is
  what makes `mint_id` answer `None`, so a vault that has never been indexed keeps its notes
  unmarked and one that has gets every new task identified. There is no state to keep in sync and
  nothing to migrate — a vault becomes id-carrying by being indexed once.

## Documentation

### Decision

- **`API.md` here is the one CLI reference; the clients document their own use of it.** Both
  clients used to carry a copy, and all three drifted independently — `--content` after the flag
  became `--title` (which broke nvim's capture outright), `--group` for a year after it was
  removed (nvim was still *sending* it), and a six-state cycle in every copy. A client's `API.md`
  now describes how that client talks to core and links here for the flags.
- **A changelog inside a reference is sediment.** The "Recent Changes" section listed a finished
  refactor, and two of its entries had themselves gone stale (`--include-ancestors` and
  `--parent-of` were called unimplemented years after they worked). What is still true about
  behaviour belongs in the section that documents that behaviour; what changed is in `git log`.
- Same reasoning retired the function-by-function library reference in `README.md`: it named
  fields the struct no longer had and left `&AgendaConfig` off every signature. A table of
  *modules* cannot rot the same way, and `cargo doc` cannot rot at all.

## Rust housekeeping

### Lesson

- **Core is not rustfmt-clean** — ~130 `cargo fmt --check` diffs across files nobody has touched (126 on 2026-08-15), `integration_tests.rs` and `grep.rs` among them. So `cargo fmt` cannot be used to tidy up after a change: it buries a 7-file diff in a 12-file one. Whether core adopts rustfmt wholesale is its own task, and until it is decided, format by hand.
- **`clippy --fix` leaves the bodies of collapsed `if let … && …` blocks over-indented.** Re-indent by hand after a sweep; see above for why `cargo fmt` is not the answer.

### Lesson

- **A refusal is cheaper than a half-supported path.** `--args-stdin` refuses `file-put` outright with a clear message rather than letting its bytes be eaten as arguments — stdin cannot carry both.
- **Options that only make sense together belong in a struct.** `task_set_fields` took seven positional options; `TaskFields<'a>` (with `Default`) replaced them, and the test call sites went from nine positional `None`s to naming the one field they meant. One subtlety worth preserving: `properties` is `Some` exactly when the flag was *given*, not when parsing produced a non-empty map — whether a field was asked for is what decides the `--line` conflict.
- **`filter_map(Result::ok)` over file lines deletes the user's data.** `file_lines_get_result` dropped any line that was not valid UTF-8, and since `TaskFileRef` writes every line back on any mutation, that line was gone from the vault the next time a task in the file changed state. Lines are decoded lossily now: U+FFFD is visible and recoverable, a missing line is neither.
- **A "fold these two functions together" note can be a semantics decision in disguise.** `collect_backlinks_using_index` and its `_with_duplicates` variant are not equivalent — `extract_blocks_for_source` already returns every matching block per source, so the dup path double-counts when a source links the target twice. Left unfolded; the over-count in the production dup path is worth its own look.

## 2026-07-12 — How the backlog is kept

### Decision

- **Every TODO item carries `@effort(low|medium|high)` and `@priority(A|B|C|D)`**, in the app's own property syntax. `low` is under an hour, `medium` a session, `high` spans sessions or crosses the `core`/`web` boundary; `A` is user-facing or blocking, `B` worth doing, `C` hygiene, `D` nice to have. The scales are different in kind on purpose — words for effort, letters for priority — so a line can never be misread as to which is which, and letters sort without a lookup table. `web/frontend/.agent/TODO.md` follows the same convention, and its `LOG.md` carries the reasoning.
- **Done work is deleted from the backlog, not archived in it.** What shipped is in the code and in `git log`; anything worth keeping about *why* becomes a lesson here. A list of finished plans only buries the live items.

### Lesson

- "Pick the easiest task with the greatest impact" cannot be answered unless the two numbers are written down. Without them each session re-argues the ordering and picks whatever is freshest rather than whatever is worth most. The estimates need not be good — they need to be *recorded*, and corrected in place when wrong.
