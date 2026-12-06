# Agent Workflow Guidelines

## Agent Memory Vault

Decisions, lessons and current work live in the `.agent/` vault (markdown, human-editable). Read
it before meaningful work; this file is the mechanical workflow, the vault is *why*.

- `.agent/GLOSSARY.md` — the Rust implementation's own vocabulary (grep strategy, `FilterExpr`,
  `OutlinedFile`, `LineCheck`, …)
- `.agent/LOG.md` — durable memory: the code principles, and the traps that cost something to
  rediscover (`const Lazy` recompiles, clap's `allow_hyphen_values`, the two-phase query design)
- `.agent/TODO.md` — live work, with `@effort` / `@priority` on every item
- `.agent/PROCEDURES.md` — named workflows: commits, intake, task sprint, maintenance review

## CLI Usage

* `AGENDA_VAULT_DIR` environment variable must be an absolute path
* Use full path when running CLI commands, e.g. `AGENDA_VAULT_DIR=/full/path cargo run -- ...`

---

## Feature Workflow

When add new feature:

1. Add test in test-vault

   * Make test files for new behavior
   * Put files in different folder levels if needed

2. Add unit/integration tests

   * Unit tests go in a `#[cfg(test)]` module in the file being changed (`grep.rs`, `task.rs`,
     `query.rs`, `index.rs`, …) — beside the code they test, never in some other module
   * A scenario test goes in `src/integration_tests.rs`, one function per `test-vault` case
     (see "Integration tests" below)
   * Tests must check new behavior

3. Start code

   * Run tests first → see fail
   * Write code step by step
   * Stop when tests pass
   * Before commit: `scripts/check.sh` exits 0 (fmt, clippy `-D warnings`, every test). Format with
     `cargo fmt`, which reads the edition from `Cargo.toml`

4. Commit

   * ALWAYS commit after feature or tests
   * Do not ask user
   * Just commit
   * Commit message format: `verb: namespace - short description`
     * Verbs: `added:`, `fixed:`, `removed:`, `changed:`
     * Namespace: symbolic module area like `cli`, `tasks`, `grep`, `index`, `tests`
     * Examples: `changed: tasks - property syntax`, `fixed: grep - case sensitivity bug`, `added: cli - include children flag`

## Important: ALWAYS commit after completing a task

* Never leave uncommitted changes
* Commit after each feature, bug fix, or test addition
* If you forget, the user will remind you (annoyedly)

## Why

* Feature works with real files
* Catch edge cases early
* Tests show how code works
* Easy to undo changes


## Test vault
* use projectRoot/test-vault for testing purposes.
* never run the cli without explicitly providing this vault as AGENDA_VAULT_DIR
* NEVER use user's personal vault for testing - ONLY test-vault
* NEVER read or access files outside test-vault

## Integration tests

Each scenario is a subfolder in test-vault (e.g., `test-vault/basic/`).

Each scenario folder contains `.md` file(s) with a `## Test Case` header describing what to test and expected result.

When user asks to add a test:
1. Read the scenario folder to find the test case description
2. Write a test function in `src/integration_tests.rs` that:
   - Uses `vault_path("scenario-name")` to point to the folder
   - Runs the appropriate function (e.g., `tasks_grep`, `tasks_grep_property`)
   - Asserts the expected result based on the test case description
3. Run the test to verify it passes

Each test case = one test function. Don't add extra tests.

## What is a task

* A task is a bullet line (-, *, +) whose first word, right after the marker's one space, is a state: `* TODO title`
* The state vocabulary is `AgendaConfig::states`, seeded from `grep::TASK_STATES` — ask
  `agenda-core states` rather than copying a list here, which is how the six-state list this
  line used to carry fell three states behind the code
* A bullet opening with any other word is NOT a task, whatever tags it carries (`#TODO` included)
* A heading or a prose line is NOT a task
