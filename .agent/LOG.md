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
  `cli.rs` actually call (`tasks_grep`, `tasks_get`, `task_add`, `task_change_state`,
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
- **Every scan that reads structure from indentation must step over blank lines and code.**
  `scan_direct_child_lines` stopped at the first blank line (indent 0), so a code block with a
  blank line inside ended its task's subtree and every subtask below it vanished — while
  `body_end` already knew better. Code lines also carry the snippet's indent, not the outline's,
  and their text can look like a heading (`# comment`) or a task. `code_block::code_lines` is the
  one definition of which lines are code; grep, index, parent, children, body, insert index and
  child indent all read it. An unclosed fence is not a fence, so a stray one never hides tasks.
- **The state list is config, not a constant.** `AgendaConfig` owns `states` and `done_states`;
  `grep::TASK_STATES` survives only as the default `new()` seeds from. Never read the state list
  out of a README — read the config, or ask `agenda-core states`. A copy that happens to agree
  today is still a copy.
- **A refusal is cheaper than a half-supported path.** `--args-stdin` refuses `file-put` outright
  rather than letting its bytes be eaten as arguments — stdin cannot carry both.
- **One loader, and now nothing dodges it.** `backlinks` was the last reader that walked the vault
  itself, with a second set of rules; removing the feature removed the exception, and
  `source.rs`'s "there is one loader, not two" is simply true.
- **`files` lists `.md` and that is the boundary, not a gap** (the user, 2026-09-22). Core parses
  and operates on bullets and tasks; **file management is not core's responsibility and is not
  common across the clients** — a terminal has a file manager, the neovim client has one, and the
  browser is the one client with none, which is why the web client is growing its own. So a request
  for "list every file, images and videos too" is answered *there*, by a backend route walking the
  vault, exactly as git is (web's D23). The tempting answer is a two-line `--all` flag here, and it
  is refused on purpose. What core keeps is the byte-level plumbing both clients already use —
  `file-get`, `file-ensure`, `file-set`, `file-put`, `file-bytes` — which is a vault's read and
  write, with no listing, no walking and no notion of a folder, a tree or a file kind.

## Identity

- **Two writers of an id, and the difference is what each may assume.** `index_vault` renumbers
  from the smallest free id after reading the whole vault, so it may fill gaps; `mint_id` hands out
  **one** id for a task being created and must land above everything, because it cannot know what a
  later pass will do with the gaps. Both read every id in the vault first — the sequence cache is a
  hint a hand-edit can already have overtaken, never the authority.
- **"Does this vault use ids?" is answered by the vault, not by a flag.** An empty set of ids makes
  `mint_id` answer `None`, so a never-indexed vault keeps its notes unmarked and an indexed one
  gets every new task identified. Nothing to keep in sync, nothing to migrate.
- **Any bullet may carry an id; the pass mints fresh ones for tasks only** (2026-09-16). A plain
  bullet is a portal's source, so `taken_ids`, `index_task` and the duplicate half of
  `index_vault` read every bullet line — an id the pass did not count is one it hands out twice.
  But "index" does not mean "stamp every note": a prose bullet gets an id when somebody asks for
  *that* bullet (`index --task-id` / `--uid` / `--file`, with `--path`).
- **`bullet --uid` answers `null` for an id nothing wears, with code 200.** A removed source is
  something a client *draws*; every client turns `code >= 400` into an error toast. Same shape as
  `date: null`.
- **A path is how a client names a bullet it cannot address.** The outline editor's document has
  no blank lines and its own indent width, so a `path:line` computed from it is a guess. The walk
  in `bullet.rs` mirrors `markdown.ts::parseMarkdownIntoTree` (bullet lines outside fences,
  parent = nearest earlier bullet with smaller indent) and the answer carries the line's `text` so
  the caller verifies before trusting the id. Where they can still disagree: tabs (`compute_line_indent`
  counts one as two, the web counts one as one character) and odd indents (the web floors to
  levels of two).

## Query and grep

- **The two-phase design means flag-based filtering only needs a *superset* grep.**
  `TaskFilters::apply` re-checks everything precisely in memory, so `TaskFilters::strategy()` can
  pick any single narrowing strategy without correctness risk. That is what made deleting
  `load_tasks_with_filter` safe.
- **The grep layer is one engine** (`grep_task_lines`) behind one entry point
  (`tasks_grep(config, &strategy)`), taking a `LineCheck` that the strategy derives — the enum
  passes *intention*, not behaviour.

## The state vocabulary

- **`config.states` decides what a state is, and nothing else does.** There were four answers:
  `is_state_tag` (every letter uppercase), `HAS_STATE_RE` (`#[A-Z]`), and two `contains("#" + state)`
  substring checks. Only the last two consulted the config, and `Task::from_string` took no config
  at all, so it could not have honoured a custom vocabulary if one had existed. Two bugs came
  straight out of that: `#TODOLIST` parsed as a *state*, and on `- thing #TODO #URGENT` the **last**
  uppercase tag won, so the task was `URGENT` with the `TODO` lost from its tags too.
- **The first recognised state on a line is the line's state; a second is an ordinary tag.** A line
  cannot be in two states, and letting the last one win is what hid the bug above.
- **A state is a whole tag, never a substring.** `task_change_state` replaced the text `#TODO`,
  which rewrote a `#TODOLIST` tag as `#DONELIST` — a silent edit to the user's own words. The swap
  goes through `TAG_RE` now (`line_with_state`).
- **The cost of the fix was the signature, not the logic**: `Task::from_string`, `has_state`,
  `compute_parent`, `scan_direct_child_lines`, `task_get_from_lines` and `is_task_line` all take
  `&AgendaConfig` now. That is the price of the vocabulary being config, and it is the reason it
  had drifted.

## The vault's own config

- **`.agenda/config.json`, every key optional** (2026-09-13). Before it, `AgendaConfig` was built
  twice in `cli.rs` and both times with the defaults — so `states`, `capture_file`, `tab_width` and
  the rest were constants wearing a struct, and every "it is config" claim in this repo and in
  `CLAUDE.md` was aspirational. `agenda-core states` could only ever answer the bundled nine, which
  is why both clients kept copies of it.
- **A config that cannot be read is an error, not a silent fallback.** An unknown key is refused
  *and the real ones are named*; a `doneStates` or `defaultState` that is not in `states` is refused
  because it could never be reached; a path leaving the vault is refused, by the same rule
  `files.rs` applies. A config quietly doing nothing is indistinguishable from one that is working,
  which is the whole failure a config file exists to avoid.
- **Naming `states` and not `doneStates` drops the built-in done states the new vocabulary does not
  contain.** A vault of `OPEN`/`DOING`/`SHIPPED` must not be left holding `DONE`, `CANCELLED` and
  `ARCHIVED` as terminal states that no task can reach.
- **`--input` reads no config file.** Handed-in content has no directory behind it, so the defaults
  are the whole answer — `vault_dir` is `.` there and reading `./.agenda/config.json` would be
  someone else's config.
- **`agenda-core config` answers what a run is actually using.** The one question a config file that
  appears to do nothing raises, and it should not need a debugger.

## Sorting

- **One function, and the vault's `sort` is the default.** `tasks_sort_by` and `tasks_sort` were
  the same sort with and without criteria, and the no-criteria one had `scheduled`/`priority`
  hardcoded. Now `tasks_sort(config, tasks, criteria)` — empty criteria means the vault's.
- **`tag:<name>` sorts the carriers first.** How "these come first" is said without inventing a
  second flag, and the reason `compare_by` is a named function rather than a closure in the middle
  of the comparator.
- **A bare date is the *end* of its day** (`sortable_value` appends `TZZ:ZZ`), so a task at 09:00
  comes before one scheduled for "sometime that day" rather than after it. A task without the
  property at all sorts last.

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
- **One grep entry point, and it answers with addresses.** `GrepStrategy` now supplies both halves
  of a grep — its pattern (`strategy_regex`) and what a match must still satisfy (`line_check_for`)
  — so `tasks_grep(config, &strategy)` is the whole public surface and `repository.rs`'s forty-line
  match onto six `tasks_grep_*` wrappers is gone. The enum had **two** pattern builders before, and
  drift between them cannot fail loudly: a candidate set that is too small hides tasks.
- **The grep answers `Vec<TaskAddress>`, not `"file:line:content"` text.** The old string was
  flattened from a structured map and split apart again by its only caller — a round trip through a
  format nothing outside the process ever saw, and one a path containing a `:` cannot survive.
- **A prefilter is allowed to over-return, and must never under-return.** `tasks_grep` with a
  `Tag` strategy hands back tasks in every state, including ones a `-state:DONE` clause will drop:
  `evaluate` re-checks precisely, and a grep narrowing on its own guess is how a matching task goes
  missing. The `excluded` argument the tag greps used to take was never passed by anything but a
  test, and it was that guess.
- **A "fold these two functions together" note can be a semantics decision in disguise.** Two
  backlink collectors looked like duplicates and were not: one double-counted a source that linked
  the target twice. Both are gone with the feature, but the lesson stands — read what the
  difference *does* before deleting one of them.

## What has been measured

- **`mint_id` reading the whole vault on every capture is not a problem.** It was filed as a
  suspected hot path (D2 names the cost). Measured on a vault of 200 files and 5,000 indexed tasks:
  `capture` 19 ms, against 66 ms for a plain `get --state TODO` and 2 ms for `states`. Creating a
  task is a third of the cost of listing them. **Do not optimise this without a new measurement** —
  a cache here would buy a few milliseconds and cost the guarantee that a hand-typed id is seen.

## Two edits, on purpose

- **`change` edits the line in place; `set` re-renders it.** `change` leaves the rest of the line
  byte for byte as the author wrote it; `set` sorts properties by key, writes `@id` first and moves
  tags to the end. So `set --property a=1` reformats a line and `change --property a 1` does not.
  **Kept deliberately** (2026-09-13) and written into `API.md`: `change` for a surgical edit to a
  line a person wrote, `set` when the line is being rewritten anyway. `index` stamps `@id` as a text
  edit for the same reason — a pass over the vault must not become a reformat of the user's notes.

## The grammar the clients share

- **Filter → query is written down in `API.md` and pinned on both sides.** Both clients build the
  same DSL string from the same filter, and they had already drifted. The tables are
  `web/frontend/cypress/component/FilterQuery.spec.ts` and `nvim/tests/filter_query.lua`, and
  writing them found a real bug: the plugin emitted `property:=high` for a property with an empty
  key, which core reads as a query for a property with no name. **Two implementations of one
  grammar are allowed here only because a change to one that the other does not follow now fails a
  suite.**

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
