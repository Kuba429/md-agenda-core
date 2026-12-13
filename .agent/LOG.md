# Log

Durable rules, decisions and traps. **Not a history** — what shipped is in `git log`. `AGENTS.md`
holds the mechanical workflow and outranks this file for that.

## Code principles

- **Readability over cleverness.** Explicit `match`/`if let` over combinator chains that hide
  control flow.
- **No `unwrap()`/`expect()` in library code** (`grep.rs`, `task.rs`, `task_edit.rs`, `query.rs`, `repository.rs`)
  — a panic kills the whole CLI invocation. Propagate `Result`. Fine in `#[cfg(test)]` and
  `main.rs`.
- **Deep modules.** The crate's only public module is `cli` (`lib.rs`; every other module is
  `pub(crate)`, 2026-12-13), so the compiler reports dead code: a helper only tests call is
  `#[cfg(test)]`, one nothing calls is deleted. `TaskRepository` exists so a non-Markdown backend
  is possible (`#[allow(dead_code)]` for that reason) — never reach into `MarkdownTaskRepository`
  from outside `repository.rs`.
- **An address is parsed once, at the CLI edge** (`TaskAddress::parse`, 2026-12-13): split on
  the **last** `:`, the line a number from 1, anything else a 400. Below `cli.rs` everything takes
  `&TaskAddress`; splitting on the first `:` made a file named `2026-10-17 10:00.md` answer `[]`
  and `null`. Ids core hands out stay `String` in `Task.id`/`parent`; `TaskAddress::file_of` reads
  one back without allocating. A capture `--target` is an address only when it ends `:<digits>`.
- **A handler answers `Result<Value, Refusal>`** (2026-12-13); `?` on a `String` error is a 400,
  `Refusal::new(code, …)` names 404/409/500, and `cli::answer` is the one place a refusal becomes
  JSON. `with_changed_files` takes the `Result`, so a refusal can never carry `files`.
- **A new CLI flag should need nothing in `cli.rs` but plumbing.** `grep.rs` search, `query.rs`
  DSL + strategy, `line.rs` what one line says, `task.rs` parse, `task_edit.rs` mutate, `sort.rs` order, `repository.rs` every read, `cli.rs` argv → output.
- **MVP, but never at the cost of correctness in vault-touching parsing or mutation.** Test-vault
  mistakes are cheap; vault-corrupting ones are not.

## clap and the CLI declaration

- **Any flag whose value is user-written markdown needs `allow_hyphen_values = true`.** Without it
  clap reads the leading `- ` of a bullet as an unknown flag and exits 2 with empty stdout,
  *before* the subcommand runs — so the "errors are JSON on stdout" contract never holds. This is
  why nvim's outline saves failed only for `-`-bulleted tasks. Set on every such flag in
  `cli.rs` (`set`, `capture`, `bullet-set`, `file-set`, `search`, `date`, …) — grep it there.
- **Deliberately *not* set on the `num_args = 1..` Vec flags** (`--property`, `--tag`): together
  they make clap swallow the *following flags* as values. `cli_hyphen_values` pins both halves.
- **A flag with a closed set of values is a `String` checked in the handler, not a clap
  `ValueEnum`** (`bullet-add --position`). clap refuses a value it does not know the same way it
  refuses a hyphen: exit 2, empty stdout, before the subcommand runs.
- **A scenario's `## Test Case` goes above its tasks when a body matters.** Under C10 every
  non-bullet line after the last bullet — the heading, the prose — is that bullet's body, so a
  Test Case written below the tasks turns up in `body` (and moves the dedent to 0).
- **These bugs live in the declaration, so a scenario test calling `task_set_fields` cannot catch
  them.** Testing a CLI contract means parsing argv (`Args::parse_from`).
- **clap's duplicate-short-flag check is a debug-build panic, not a compile error.** After touching
  `Commands`, smoke-test the binary (`<subcommand> --help` on the debug build, each one).
- **A subcommand is one struct and one impl** (2026-12-13). Its flags, its handler and whether it
  writes were in four places — `dispatch`'s destructuring, `command_writes`, the `--args-stdin`
  `file-put` check, `file-bytes`' early return — so a new writer forgotten in `command_writes`
  would have answered without `files`. Now `Commands::X(XArgs)` with `impl JsonCommand for XArgs`
  (`const WRITES`, `const READS_STDIN`, `run`), and `Commands::command()` is the one match. The
  clap attributes moved verbatim; a variant's doc comment is still its `--help` text.

## Parsing and files

- **`filter_map(Result::ok)` over file lines deletes the user's data.** A dropped non-UTF-8 line
  vanished from the file the next time a task in it changed state, because `OutlinedFile` writes
  every line back. Lines decode lossily: U+FFFD is visible and recoverable, a missing line is not.
- **Every mutation is load, verbs, commit on `OutlinedFile`** (`outlined_file.rs`; 2026-12). The
  "split id, join vault dir, read lines, bounds-check" dance was in 8 places with drift, and
  bullet.rs and index.rs rebuilt the outline by hand. The one `commit` is the only caller of
  `write_file`; a new writer is a new verb with a pure test on `from_lines`, not a splice in
  its own function. Body indent stays two verbs (`set_body_at_tab_width`,
  `set_body_like_children`) until the indent question is answered.
- **A byte-order mark is the file's, not its first line's** (2026-12-12). With it in `lines[0]`
  the first bullet was no bullet (U+FEFF is not whitespace), so `bullet --uid` answered null and a
  portal to it drew "removed". `split_lines_lossy` leaves it out for every reader;
  `OutlinedFile::read` remembers it and `commit` writes it back, so a write keeps it.
  `read_string` (`file-get`, the hashes) still answers the bytes with it.
  **Every whole-file writer must put it back**: index minting (`write_whole`) once dropped it
  when it added an `@id` (60dcb05c); a new one needs the same test.
- **`Outline::end` is the single definition of where a body stops**, shared by reader and writer.
  When only the reader knew about interior blank lines, a `--body` write drained the wrong range
  and orphaned lines. A blank line inside a body is content; a blank ends a body only if no
  deeper-indented line follows.
- **One outline rule, one module** (C9, 2026-10-30, `outline.rs`). Where a subtree ends was
  decided four ways: `compute_parent` stepped over prose and `## B` and stopped only at `# `;
  `scan_direct_child_lines`/`body_end` stopped at any line at the parent's indent but not at an
  indented heading; `subtask_insert_index` stopped at any line starting `#`, so a body line
  `  #later` made `capture` insert mid-body; the bullet tree ignored prose and headings; and
  `search-bullets` cut a bullet's text at a blank line that `bullet` read through. Now one pass
  with an open-lines stack answers parent, end, children, path and text end, and every reader
  asks it. **C10 (2026-11-22) replaced C9's closing rule:** only a bullet closes (what is open at
  its indent or deeper); prose, a heading or a fence at any indent is the nearest open bullet's
  text, so `line::is_heading` went. A file with such a line at column 0 is an invalid outline to
  the clients (D122), read this way all the same. Probing it, 44 test files kept their notes at
  column 0 *after* the bullets, now the last bullet's text; the five whose tests noticed moved
  their notes above the first bullet or gained a last task to hold them. **A new reader
  of structure asks `Outline`; it never walks indentation itself.** A subtask is inserted at
  `end`, so it lands before the blank lines that follow a subtree, not after them.
- **Every scan reading structure from indentation must step over blank lines and code.**
  `scan_direct_child_lines` stopped at the first blank line, so a code block containing one ended
  its task's subtree and every subtask below vanished. Code lines carry the snippet's indent and
  can look like a heading or a task. `code_block::code_lines` is the one definition of which lines
  are code — grep, index, parent, children, body, insert index and child indent all read it. An
  unclosed fence is not a fence.
- **A line is read and edited in `line.rs`, and nowhere else** (2026-10-29). Inline-code blanking,
  indent, bullet marker, tags, properties, `@id` and links each had two to four copies, and the
  copies disagreed: the `@id` reader kept the last match outside code while the writer replaced
  the first inside it, so `index` rewrote the user's code span and never settled; `set` and
  `add` lost a tab indent; a body of tabs was dedented by bytes. A rule about a line goes there,
  as text in and text out (no config, no vault), and a reader and its writer are written
  together. `Task::from_string` is one consumer. What stays out on purpose: fences
  (`code_block.rs`, a rule over many lines), state (`AgendaConfig` owns the vocabulary, so
  `state_of` stays in `task.rs` and `line_with_state` in `task_edit.rs`), and resolving a link against the vault
  (`links.rs`). A tab counts two columns when measured and `tab_width` (four) when a body is
  written; they are different things on purpose, and the web's `lineIndent`/`stripIndent`
  count and cut the same two. A link inside inline code is text too: `resolve-link` answers
  nothing for `` `[[a]]` ``, and of several links it answers the first by position.
- **A `#tag` inside inline code is text** (R21, 2026-10-12). `line::tags` is the one
  reader of a line's tags — state, tags, title, `change`'s tag edits — and blanks code spans
  first. A tag edit that emptied `` `#x` `` and a query counting it both broke "a menu act
  changes only the token it names". A removed token takes one space beside it
  (`line::without_tokens`), never every double space on the line.
- **The state list is config, not a constant.** `AgendaConfig` owns `states` and `done_states`;
  `grep::TASK_STATES` survives only as `new()`'s seed. Never read the state list out of a README —
  read the config, or ask `agenda-core states`.
- **One door for writes, as for reads** (`VaultSource::write_file`). Every write of a file's
  text — `OutlinedFile::commit`, capture, bullet-set/-add, index, file-set — goes through it, and it
  is where containment is checked: `capture --target ../x.md` used to be joined to the vault
  unchecked. `file-move`, `file-delete` and `file-put` still write directly; all three are
  refused under `--no-write`.
- **A client's unwritten text is an overlay, and `--no-write` writes into it** (2026-10-09, for
  the web client's in-memory repository). The client holds
  edits it has not synced; queries must see them and a mutation must start from them. One
  mechanism serves both: reads take overlaid files from the request; under `--no-write` a write
  lands in the overlay — so a later read in the same command sees it (**the sink feeds the
  source**) — and the answer lists `files` with `before`/`after`. The overlay is shared behind an
  `Arc` so a cloned config writes into the same overlay; a clone that wrote into its own copy
  would lose the write.
- **Every walker of the vault reads through `scan.rs`** (2026-12-06), which asks `source.list_files()` and
  reads each file once, overlay and `Memory` included — so a new reader needs no overlay case of its
  own. The file set is `list_files`' (`.md`, no dotfiles, a symlinked folder once; `.gitignore` is not
  honoured). Benchmark, 3,000 files / 15k tasks, release, best of 5, ms, before (`rg`) then after:
  get 179/146, get tag:x 53/41, get parent:5 139/104, get file+children 130/94, search 41/34,
  search-bullets 65/40, backlinks 346/350, links 114/104, index 147/133.
- **A write given `--overlay` without `--no-write` is refused**, not run: it would land the
  overlay's unwritten text on disk with no compare-and-swap. Not in the plan; chosen as the
  safe answer to a case the plan left open.
- **Ids minted under `--no-write` race only through the sequence hint.** The web backend treats
  a `--no-write` command as a read, so two may run at once; both read the vault and the overlay
  before minting, but neither sees the other's overlay. Duplicates are what `index` reissues.
- **A refusal is cheaper than a half-supported path.** `--args-stdin` refuses `file-put` rather
  than letting its bytes be eaten as arguments.
- **One loader, and nothing dodges it** (`source.rs`).
- **`files` lists `.md`, and that is the boundary, not a gap** (the user, 2026-09-22). Core parses
  bullets and tasks; **file management is not core's job and is not common across the clients** — a
  terminal and the nvim client have one, the browser does not, so the web client grows its own
  (web's D23). "List every file, images too" is answered *there*. The two-line `--all` flag here is
  refused on purpose. Core keeps the byte plumbing both clients use — `file-get`, `file-ensure`,
  `file-set`, `file-put`, `file-bytes` — with no listing, no walking, no notion of a folder or a
  file kind.

- **`file-move` is core's although file management is not** (2026-09-30): what a rename must
  rewrite is where links land, and that rule is `links.rs`. It moves one file and refuses a
  folder. A link is rewritten when the vault *after* the move (`Lookup::after_move`) would land
  it elsewhere than it landed before, which catches the moved file's own relative links and a
  `[[name]]` whose shortest match the new name takes over with one comparison — and only when
  some way of writing it lands where it did.

- **A vault-relative path is checked once, by `VaultPath`** (2026-12-13). Six copies — `inside_vault`,
  `overlay_key`, `file_move::clean`, `resolve_vault_path`, the config's `relative_path` — agreed
  only by luck. The refactor kept every answer, so two things stayed as they were on purpose: a
  disk path is still joined from the path *as written* (`a.md/` names no file; its cleaned name
  would), and `links::normalize` is not a copy — it walks a link's `..` from its file, which is
  resolving, not checking.
- **A refactor is pinned by `scripts/pin-outputs.py`** (PROCEDURES *Pinning a refactor*): the
  binary before and after, ~60k cases over `test-vault`, byte for byte. Running it with one binary
  on both sides found the two nondeterminisms a pin must step around: the id-sequence hint lives
  in `$TMPDIR` (parallel runs shared it), and `query-debug` prints `IncludeState`'s states from a
  `HashSet`, in a different order run to run — an answer no client reads (they read `ast`), left
  as it is. `--help` prints argv[0], so both binaries run under one name.

## Identity

- **Two writers of an id, differing in what each may assume.** `index_vault` renumbers from the
  smallest free id after reading the whole vault, so it may fill gaps; `mint_id` hands out **one**
  id and must land above everything, because it cannot know what a later pass does with gaps. Both
  read every id first — the sequence cache is a hint a hand-edit can have overtaken.
- **"Does this vault use ids?" is answered by the vault, not a flag.** No ids ⇒ `mint_id` answers
  `None`, so a never-indexed vault stays unmarked. Nothing to sync, nothing to migrate.
- **Any bullet may carry an id; the pass mints fresh ones for tasks only** (2026-09-16). A plain
  bullet is a portal's source, so `taken_ids`, `index_task` and `index_vault`'s duplicate half read
  every bullet line — an id the pass did not count is one it hands out twice. But a prose bullet
  gets an id only when somebody asks for *that* bullet (`index --task-id` / `--uid` / `--file`).
- **`bullet --uid` answers `null` with code 200 for an id nothing wears.** A removed source is
  something a client *draws*, and every client turns `code >= 400` into an error toast.
- **`bullet-set --expect-sha256` answers 409 for an id nothing wears** (2026-12-12), where the
  same write without the flag answers 400: the source moved on since the read, the client reads
  again and finds it gone, so the two `--expect-sha256` flags mean one thing. The hash comes from
  `bullet --uid`'s own read (`bullet_by_uid_hashed`), never a `file-get` beside it, so the words
  merged over and the hash compared are one read.
- **A path is how a client names a bullet it cannot address.** The outline editor's document has no
  blank lines and its own indent width, so a `path:line` from it is a guess. `bullet.rs`'s walk
  mirrors `markdown.ts::parseMarkdownIntoTree` and the answer carries the line's `text` so the
  caller verifies before trusting the id. C10 made them agree on prose and headings (below,
  *The web's outline reader*); they can still disagree on odd indents.

## The web's outline reader and core's

`web/frontend/src/utils/markdown.ts::parseMarkdownIntoTree` and `outline.rs` read one tree
(C10, 2026-11-22: prose, a heading or a fence at any indent is the open bullet's text; blank
lines kept). Where they disagreed under C9 — flush prose, headings, indented prose after a
child, a flush fence, blank lines in a text — is in `git log` (batch C, 2026-10-30). **When
`outline.rs` changes, re-run the web's `make-bullet-fixtures.ts`** (below, *What the clients
share*). They can still disagree on odd indents: the web floors to levels of two.

## Query, grep and the state vocabulary

- **The two-phase design means a query needs only a *superset* grep.** `filter_tasks` re-checks
  precisely in memory, so `analyze_query` may pick any single narrowing strategy. **A prefilter may
  over-return and must never under-return** — one narrowing on its own guess is how a matching task
  goes missing.
- **`--query` is the one way to filter** (2026-09-28). `get` had five flags beside it (`--tag`,
  `--property`, `--state`, `--exclude-state`, `--title`) that neither client sent, and a second
  filter path through its own strategy — removed with the `tasks_filter_by_*` functions behind them.
- **`get` is the list, and nothing else** (2026-09-28). It was seven commands under one name, chosen
  by an if-else chain in which passing two silently ran the first. `task`, `children`, `parent` and
  `query-debug` are subcommands now, so each one's flags are its own. `--next-state` and
  `--previous-state` are gone: the cycle is the `states` list, and both clients step through it.
- **One engine (`grep_task_lines`) behind one entry point (`tasks_grep(config, &strategy)`)**,
  taking a `LineCheck` the strategy derives: the enum passes *intention*, not behaviour. It answers
  `Vec<TaskAddress>`, not `"file:line:content"` — a round trip through a format nothing outside the
  process saw, and one a path containing a `:` cannot survive.
- **`config.states` decides what a state is, and nothing else does.** There were four answers, two
  of which never read the config. Two bugs came straight out of it: `#TODOLIST` parsed as a state,
  and on `- thing #TODO #URGENT` the **last** uppercase tag won, losing `TODO` from the tags too.
- **The first recognised state on a line is the line's state; a second is an ordinary tag.**
- **A state is a whole tag, never a substring.** `task_change_state` replaced the text `#TODO` and
  so rewrote a `#TODOLIST` tag as `#DONELIST` — a silent edit to the user's own words. The swap
  goes through `TAG_RE` (`line_with_state`).
- The cost of that fix was the signature, not the logic: `Task::from_string`, `has_state`,
  `compute_parent`, `scan_direct_child_lines`, `task_get_from_lines` and `is_task_line` all take
  `&AgendaConfig`. That is the price of the vocabulary being config, and the reason it had drifted.
- **The state is a keyword, not a hashtag** (shipped 2026-12; asked 2026-11-03). After indent,
  `-`/`*`/`+` and a space, the first word, exactly a configured state and case-sensitive, followed
  by a space or the line's end: `* TODO title`. One cut across core, web and nvim, no dual reading
  — a vault half converted reads two ways. A state hashtag in a title is an ordinary tag, and the
  state-inside-inline-code and heading-as-task bugs ended with it.
- **Converting a vault** (`scripts/convert-state-keyword.py SRC OUT`) copies, rewrites only the
  copy, and refuses to pass unless the old core and the script see the same tasks, every task reads
  back unchanged, and every other line is byte-identical. It must run while the installed core
  still reads hashtags. A non-bullet task (heading, prose) is bulletized, `## #TODO H` as
  `- TODO H`, the heading level dropped; a plain bullet opening with a state word is escaped,
  `* \TODO list`; a task in a table row or blockquote is reported, never rewritten.

## The vault's own config

- **`.agenda/config.json`, every key optional** (2026-09-13). Before it, `AgendaConfig` was built
  twice in `cli.rs` and both times with the defaults, so every "it is config" claim in this repo
  was aspirational and both clients kept copies of the state list.
- **A config that cannot be read is an error, not a silent fallback.** An unknown key is refused
  *and the real ones named*; a `doneStates`/`defaultState` outside `states` is refused as
  unreachable; a path leaving the vault is refused. A config quietly doing nothing is
  indistinguishable from one that works.
- **Naming `states` and not `doneStates` drops the built-in done states.** A vault of
  `OPEN`/`DOING`/`SHIPPED` must not keep `DONE`, `CANCELLED`, `ARCHIVED` as terminal states no task
  can reach.
- **`--input` reads no config file** — handed-in content has no directory behind it, and
  `vault_dir` is `.` there.
- **`agenda-core config` answers what a run is actually using**, which is the one question a
  config that appears to do nothing raises.

## Sorting

- **One function, and the vault's `sort` is the default.** `tasks_sort(config, tasks, criteria)`;
  empty criteria means the vault's. The two it replaced had `scheduled`/`priority` hardcoded in
  one of them.
- **`tag:<name>` sorts the carriers first** — how "these come first" is said without a second flag.
- **A bare date is the *end* of its day** (`sortable_value` appends `TZZ:ZZ`), so 09:00 comes
  before "sometime that day". A task without the property sorts last.

## Rust housekeeping

- **`pub const X: Lazy<Regex>` is a trap** — `const` inlines at every use site, so the regex
  recompiles on every call. Must be `static`. Fixing this took the suite from ~25s to ~0.5s. A
  `Lazy`/`LazyLock` declared `const` is a bug, full stop.
- **Core is rustfmt-clean** (checked 2026-10-09: `cargo fmt --check` passes), so `cargo fmt`
  after a change touches only the change. Keep it that way.
- **`clippy --fix` over-indents the bodies of collapsed `if let … && …` blocks.**
- **Options that only make sense together belong in a struct.** `TaskFields<'a>` replaced seven
  positional options. Preserve one subtlety: `properties` is `Some` exactly when the flag was
  *given*, not when parsing produced a non-empty map — that is what decides the `--line` conflict.
- **A "fold these two together" note can be a semantics decision in disguise.** Two backlink
  collectors looked like duplicates; one double-counted a source that linked the target twice.
  Read what the difference *does* before deleting one.

## What has been measured

- **`mint_id` reading the whole vault on every capture is not a problem.** On 200 files and 5,000
  indexed tasks: `capture` 19 ms, `get --state TODO` 66 ms, `states` 2 ms. **Do not optimise
  without a new measurement** — a cache buys milliseconds and costs the guarantee that a
  hand-typed id is seen.
- **The new measurement, and what it bought** (batch A, 2026-10-30; release build, a generated
  vault of 3,000 files / 36k tasks / 36k ids, a 4-core machine busy with another agent — trust
  ratios). "Where is uid N now" has one way in (`index::first_wearer`, behind `bullet_wearing`
  and `task_wearing`): files read in parallel, `find_map_first` for vault order, and only a line
  spelling `@id(N)` is parsed — a file without one builds no outline. Still no cache; every id
  is read. Medians before → after: `task --uid` 281 → 44 ms (miss 277 → 43), `change --uid`
  284 → 40, `bullet --uid` 84 → 25, `capture --target-uid` 193 → 83, `capture` (`mint_id`)
  130 → 67, `index --uid --path` 238 → 84, `get --query parent:N` 609 → 396 (the rest is
  `parent:` loading the whole vault, the *One `Query` type* item). **Lesson:** the lookup never
  needed the task parser — a substring test is a superset of "wears this id", which is all a
  prefilter must be.
- **Trees, one file per call** (same day). `--include-children` resolved every node by
  re-reading its file and built a tree for every match before dropping non-roots;
  `compute_parent` scanned the whole file per task. Now a matched task under a matched task is
  skipped before any tree is built, an answer reads each file once (`OutlinedFile`), and the
  listing builds one `Outline` per file. One file of 4,000 tasks / 8,000 lines: `get` 2.8 s →
  72 ms, `--include-body` 5.9 s → 68 ms, `--include-children` 33 s → 98 ms. 3,000 files:
  `--include-children` 2.1 s → 0.9 s. The buffered writer (bytes identical) is lost in that
  machine's noise on a 7.7 MB `get` (~690 → ~600 ms).

- **`search-bullets` on 2 000 files / 200 000 lines** (2026-09-26, the `#[ignore]`d
  `measure_a_large_vault`): 20–40 ms for a selective query, ~95 ms when the prefilter names every
  file, ~200 ms for a word on every line. The last is spent building candidates, which is why a
  match's trail and task are built only for the `limit` answered, and why ASCII text is searched
  with `str` rather than folded a char at a time.

- **Links, read once per vault** (2026-12-13, maintenance review). `Lookup` scanned the whole
  file list per link (up to four times for a wikilink), and `backlinks` resolved every bullet —
  a task's whole tree, re-reading its file — before asking whether it linked. Now `Lookup` is
  hash sets and a name → paths map, `backlinks` tests the bullet's own text (`bullet::own_text`)
  and resolves only hits, `file-references` is one pass, `file-move` describes its edits while
  planning. `scripts/bench.sh` on `gen-bench-vault.py`, ms before → after: backlinks --path
  455 → 57, backlinks --uid 326 → 50, file-references 468 → 70, file-move --dry-run 104 → 55,
  links 142 → 115. On a link-dense vault (3,000 files, ~12 links each): links 4.7 s → 0.6 s,
  file-references 10 s → 0.4 s, file-move 9 s → 0.6 s.

## Trees and edits as one answer

- **`--include-ancestors` answers in the sorted list's order** (2026-10-30): a root where its first
  match is, siblings likewise — it came out of a `HashMap`, a different order per run. The
  reviewer's "subtrees dropped with `--include-children`" was real: the forest builder cleared
  every task's `children`, the subtree `--include-children` had just resolved included. A
  "not reproduced" note is a reason to write the scenario, not to drop the suspicion.
- **`change` is one load and one write** (`task_change` + `LineChange`, 2026-10-30). Three
  load/write cycles could keep the first edit and refuse the second (a state outside the
  vocabulary made the line stop being a task for the next load). The edits are pure line edits,
  folded in the old order — state, property, removed tags, added tags — so the bytes are the
  same; web's line-token fixtures need no change for that reason.

## Two edits, on purpose

- **`change` edits the line in place; `set` re-renders it.** `change` leaves the rest of the line
  byte for byte; `set` sorts properties by key, writes `@id` first and moves tags to the end. Kept
  deliberately (2026-09-13) and written into `API.md`: `change` for a surgical edit to a line a
  person wrote, `set` when the line is being rewritten anyway. `index` stamps `@id` as a text edit
  for the same reason — a pass over the vault must not become a reformat of the user's notes.

## What the clients share

- **Filter → query is written down in `API.md` and pinned on both sides**
  (`web/frontend/unit/FilterQuery.test.ts`, `nvim/tests/filter_query.lua`). They had
  already drifted, and writing the tables found a real bug: the plugin emitted `property:=high` for
  an empty key. **Two implementations of one grammar are allowed only because a change to one that
  the other does not follow now fails a suite.**
- **The web client re-implements `change`'s token edits** (R19, 2026-10-10: a menu act edits
  the browser's copy of the file, no round trip) — `web/frontend/src/repository/line-tokens.ts`,
  held to this binary's own answers by `web/frontend/unit/fixtures/line-tokens.json`. **When
  `change`, the tag/property grammar, the uid lookup or the fence rule changes, re-run
  `bun unit/fixtures/make-line-token-fixtures.ts` in `web/frontend` (after `cargo install`) and
  run `unit/LineTokens.test.ts`.**
- **…and core's bullet reading and `bullet-set`** (R16, 2026-10-12: a journal day — later a
  portal — reads and splices its bullet in the browser) — `web/frontend/src/repository/bullet-text.ts`,
  held by `web/frontend/unit/fixtures/bullet-text.json`. **When `bullet.rs`, `body_end`,
  `dedent_lines`, `child_indent` or the fence rule changes, re-run
  `bun unit/fixtures/make-bullet-fixtures.ts` (after `cargo install`) and `unit/BulletText.test.ts`.**
- **`API.md` here is the one CLI reference; the clients document their own use of it.** All three
  copies drifted: `--content` became `--title` (breaking nvim's capture), `--group` was documented
  for a year after removal, and every copy had six states of nine.
- **A changelog inside a reference is sediment.** What is still true belongs in the section
  documenting that behaviour; what changed is in `git log`.

- **A file effect is a source method; never `std::fs` in a domain module** (2026-12-05). The CLI
  used to keep two hand-written allowlists of writing commands and five domain functions asked
  `is_writable()`; a new writing command had to be added by hand or it wrote through `--input`.
  Now `VaultSource` answers every effect per adapter (`Dir` disk, `Memory` refuses, `Overlay`
  holds line edits and refuses whole-file effects), so the first write refuses. A command's `WRITES`
  (`cli.rs`, `JsonCommand`) stays for one reason: `--overlay` needs `--no-write` for a write, and
  only writing commands answer `files`. A function that must do work before its first write (reading stdin in
  `file-put`, a vault-wide `index`) asks `accepts_whole_file` first.

## The query owns the read pipeline (2026-12-06)

- `Query::prepare(config, text)?.tasks(&Include{..})` is the one path for `get`, `children` filters
  and the tests; no caller wires strategy, read, context, filter, sort and trees by hand, so
  `parent:` is the same everywhere. Sort runs after the filter. `GrepStrategy::Files` makes `file:`
  and `parent:` read only their files (the file names are intersected with `list_files`, so a
  `.txt` or ignored file still answers nothing). `query-debug`'s `strategy` shows `Files` for
  `file:` terms (clients read only `ast`).
- Benchmark (3,000-file vault, release, best of 5, ms; before = S0 baseline): get 179 -> 145,
  get tag:x 53 -> 40, get parent:5 139 -> 25, get file: --include-children 130 -> 14, search 41 ->
  34, search-bullets 65 -> 40, backlinks 346 -> 346, links 114 -> 104, index 147 -> 137.

- **`Query::tasks` has no `load_all_tasks` fallback, on purpose** (2026-12-13, maintenance review).
  `load_all_tasks` is `load_tasks_for_query(All)`, the same function: the only failure is
  `Regex::new` on the strategy's pattern, and every narrowed pattern (`tags_pattern`,
  `states_pattern`, `PropertyValue::pattern`) is built from `regex::escape`d parts, so it cannot
  fail where the `All` pattern compiles (bar a size-limit blowup on thousands of terms). A fallback
  would only repeat the same call. `load_all_tasks` is now test-only.
