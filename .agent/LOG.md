# Log

Durable project memory: decisions, lessons, discoveries, constraints, and wrong assumptions.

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
- When a step can be legitimately deferred, leave a `// TODO:` comment marking it (see `cli.rs:145`, left mid-refactor with a note on what still needs reimplementing) rather than silently shipping a half-behavior.
- Guardrail: never sacrifice correctness for speed on parsing/mutation logic that touches the user's actual vault files — those are hard to reverse if wrong. Test-vault-only mistakes are cheap; vault-corrupting mistakes are not.

### Lesson

- Separation of concerns is already structurally enforced by the module boundaries: `grep.rs` (search/regex strategy), `query.rs` (filter DSL parsing + `GrepStrategy` planning), `task.rs` (parsing lines into `Task`, mutation, grouping/sorting), `repository.rs` (wires config + grep strategy + task parsing together), `cli.rs` (argument parsing → calls into the above, formats output). Respect this when adding features: a new CLI flag should almost never need new logic in `cli.rs` beyond argument plumbing.
- The `TaskRepository` trait plus `MarkdownTaskRepository` exist so a future non-Markdown-file backend is possible without touching `task`/`query`/`grep`. Don't reach into `MarkdownTaskRepository`-specific internals from outside `repository.rs`.

### Discovery

- `README.md`'s "Task State Management" section lists 6 states (`TODO, IN_PROGRESS, DONE, NEXT, WAIT, LATER`), but `grep::TASK_STATES` (`src/grep.rs`) actually has 7 — `ARCHIVED` was added later and `task_state_next`/`task_state_prev` cycle through it. The README is stale on this point; don't trust it as the source of truth for the state list, check `TASK_STATES` in code instead.

### Lesson

- `MarkdownTaskRepository::load_tasks_with_filter` is `#[deprecated(note = "use load_all_tasks() and apply filters explicitly instead")]` but still has one caller in `cli.rs` under `#[allow(deprecated)]`. When touching CLI filtering code, prefer migrating that remaining call to `load_tasks_for_query` (which drives off `GrepStrategy`/`analyze_query`) over adding new logic on top of the deprecated path.
