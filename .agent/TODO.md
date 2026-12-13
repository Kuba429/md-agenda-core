# TODO

Every item carries `@effort(low|medium|high)` and `@priority(A|B|C|D)`.

- **effort** — `low` under an hour · `medium` a session · `high` spans sessions or crosses the
  `core`/`web` boundary.
- **priority** — `A` user-facing or blocking · `B` worth doing · `C` hygiene · `D` nice to have.

Pick by the ratio, not by what is freshest. Correct an estimate in place when it turns out wrong.
**Finished items are deleted, not archived** — what shipped is in `git log`; what was worth
learning goes to `LOG.md`.

**Intake** is written out once in `web/frontend/.agent/TODO.md` and applies here unchanged.

## Needs Decision

Everything waiting on the user, from all three vaults, is gathered under **Waiting on you** in
`web/frontend/.agent/TODO.md`. Add a question here and list it there too.

Re-confirmed 2026-12-13 (maintenance review) on a scratch vault with a release build; each
refuses or changes something clients see today, so none was done unasked.

- TODO `change --state BOGUS` writes `- BOGUS a`, answers 200, and the task vanishes @effort(low) @priority(A)
    - `task_change` never checks the state; `set` and `capture` do.
    - (a) **refuse with 400** at the top of `task_change` (`config.is_valid_state`, beside
      `tags.check`), a scenario under `test-vault/` — recommended: no client sends a state outside
      `agenda-core states`, and the answer today destroys the task's state; (b) leave it.
- TODO A missing vault answers an empty agenda @effort(low) @priority(A)
    - `--vault-dir /nonexistent get` answers `[]`. `AgendaConfig::load` never checks the
      directory; `Query::tasks` retries a failed read with `load_all_tasks` and `get` then
      `unwrap_or_default()`s.
    - (a) **refuse a `Dir` vault that is not a directory at config load** (every command answers
      `{"code":400,…}`), drop the retry and the default — recommended; web reads `code`, check
      nvim's `Fetch.api` handles an object where it expects a list; (b) only `get` answers 500.
- TODO `set --property bogus` answers 200 "task updated" and changes nothing @effort(low) @priority(C)
    - `cli.rs` `PROP_ARG_RE` is a second property grammar and skips what it cannot read.
    - (a) **refuse with 400** (`parse_property_arg` in `task.rs`) — recommended; (b) leave it.
- TODO Tree nodes carry `body` without `--include-body` @effort(low) @priority(C)
    - `--include-children`/`--include-ancestors` nodes carry it; `API.md` says `""` without the flag.
    - (a) **honour the flag in trees** after a grep of both clients for a child's `body` —
      recommended; (b) document that trees carry bodies.
- TODO `tabWidth` is the body indent step, not a tab's width @effort(low) @priority(C)
    - A tab counts 2 columns (`line.rs` `TAB_WIDTH`); `config.tab_width` (4) indents a written body.
    - (a) rename to `bodyIndent`, reading `tabWidth` as an alias (C3 refuses unknown keys);
      (b) make it the tab width (changes indentation where set); (c) **document it in `API.md`**
      — recommended by the walkthrough, nothing visible changes. The web's list recommends (a);
      pick one.
- TODO `defaultFile` is read by nothing since `add` went (C8) @effort(low) @priority(D)
    - `config` still answers it; dropping the key breaks configs that name it.
    - (a) **stop answering it, read it tolerated-and-ignored** — recommended; (b) leave it.
- TODO Serialise `get`'s tasks straight to the writer? @effort(low) @priority(D)
    - Measured 2026-12-13: a whole-vault `get` (5.6 MB) is ~250 ms, ~175 ms with an empty answer,
      so building the `Value` is a part of ~75 ms. Writing the structs directly **changes the key
      order**: `serde_json`'s `Value` sorts keys, and `properties` would come in line order instead
      — visible to any client iterating them.
    - (a) **drop the item** — recommended, the gain is small and the order is a contract nobody
      wrote down; (b) do it and pin `properties` order in `API.md`.

## Needs Review

- _(none)_

## Planned

**Architecture review 2026-12-05** (`reports/architecture-review-2026-12-05.html`): all four strong
deepening candidates shipped (2026-12-05 `VaultSource` effects; 2026-12-06 `OutlinedFile`, vault
scan, `Query`) — LOG has the rules and the benchmarks. Left from what they touched: *Split
`task.rs`* (#26) below, which `OutlinedFile` prepares.

- TODO address a task by its `uid`, not by `path:line` @effort(high) @priority(C)
    - Every id in the API is `path:line` — built in `repository.rs` and `task.rs`, split apart by
      `task_filename_get`/`task_line_get`. It is an *address*, not an identity: inserting a line
      changes the address of everything below it, so an id handed out by one call can be stale by
      the next and no two versions of a file can be compared by it.
    - `task --uid` (`handle_get_by_uid` → `index::first_wearer`) already resolves one, reading every
      file with a substring prefilter (~44 ms on 3,000 files) — fine for one click, not for a hot
      path. Anything resolving uids in bulk needs an index, not this in a loop.
    - Replacing it is a cross-repo change: core would resolve a `uid` at every entry point and both
      clients would move off addresses. **Decide first what happens to a task with no uid** — an
      unindexed vault, or one typed by hand between index runs — since under this scheme it becomes
      unaddressable.

## AI Suggestions — pending

- TODO suspicions left by the `line.rs` review (2026-10-29) @effort(low) @priority(C)
    - `search_bullet_links` (`search.rs:17`, behind `file-references`) reads `[[id:…]]` with its
      own regex, inline code included, while `backlinks` reads links through `line::links`,
      which skips code: the two disagree on ``use `[[id:7]]` ``. Kept literal on purpose so
      far (`one_pass_finds_what_a_search_per_id_does` pins it to `search_text`): decide
      whether a quoted link is a reference before deleting a bullet.
    - `dedent_lines` with tabs and spaces mixed in one body can still flatten nesting:
      `   z` / `\t\tx` / `     y` dedents by 3, the overshooting tab stays (`\tx`, 2 columns)
      and `y` lands at 2 too, a sibling of `x`. Rare; a fix is a rule (round up? re-indent?).
    - `line.rs` has two indent alphabets: `indent`/`strip_indent` count space and tab,
      `split_indent`/`is_bullet`/`bullet_text`/`is_heading` trim any Unicode whitespace. A
      bullet indented with a no-break space is a bullet at 0 columns: `body_end` and
      `compute_parent` read it top-level, `set` keeps its indent. Pick one alphabet.

- TODO `sort` by state is alphabetical, not the cycle order @effort(low) @priority(C)
    - `compare_by` compares `a.state.cmp(&b.state)`, so `--sort state` gives ARCHIVED, CANCELLED,
      DELEGATED, DONE, IN_PROGRESS, LATER, NEXT, TODO, WAIT. Nobody wants that order; the cycle
      order (`config.states`) is what "sort by state" reads as, and the config now has it in hand.
    - `test_tasks_sort_by_state` pins the alphabetical answer, but it reads as written-to-match
      rather than written-to-pin: the name says "sort by state" and nothing says why DONE comes
      before TODO.
    - **Left alone deliberately** — it reorders every view that sorts by state in both clients
      (nvim's bundled views all do, `sort = { "priority", "state", "scheduled" }`), so it is a
      visible change to make on purpose rather than as a side effect of making the default config.

### Refactor and performance review — 2026-10-17

Walkthrough: `reports/core-review-walkthrough-2026-11-29.md`. **2026-12-13 maintenance review**
(`reports/maintenance-2026-12-13.md`) did every item that changes nothing a client sees — the
link speed-ups, dead code, query positions, `file-get`'s reason, the small copies — and moved
the ones that refuse or change an answer to *Needs Decision*. What is left here is structural.

Three read-only reviews (task/grep/repository/search · cli/query/config/date · source/index/
bullet*/links/file*/fs_utils/code_block), merged and de-duplicated. Timings are release builds on
generated vaults (3,000 files / 23k tasks), a noisy 4-core machine — trust ratios over absolutes.
**Measured fine, leave alone:** start-up and config load 2 ms, a literal `date` 4 ms.

- TODO `path:line` is parsed apart below `TaskAddress`; a `:` in a filename breaks everything @effort(medium) @priority(B)
    - Re-confirmed 2026-12-13: `get` answers `[]`, `task` `null` for `2026-10-17 10:00.md`.
    - `task_filename_get`/`task_line_get` (`task.rs:516`) split on the **first** `:` — a file
      named `2026-10-17 10:00.md` gives `get` `[]` and `task` `null`. `repository.rs:67` formats an
      id that `compute_parent`/`parse_task_body` parse again; `query.rs:479` `file:`, `links.rs`
      prefix-matches, `task_capture` guesses address-or-file by `contains(':')`; `index.rs:301`,
      `bullet.rs:117` split addresses their own way.
    - `TaskAddress::parse` (`rsplit_once` + a numeric line) once at the CLI edge; internals take
      `&TaskAddress`; `Task.id` formed on output. Path cleaning is written five ways too
      (`overlay_key`, `inside_vault`, `file_move::clean`, `links::normalize`,
      `resolve_vault_path`; `Overlay::new` refuses `./a.md`, `file_move` cleans it) — a validated
      `VaultPath` beside it.
- TODO Handlers build their own refusal JSON @effort(medium) @priority(C)
    - ~25 copies of `Ok → {"code":200}` / `Err → {"code":400}` (`cli.rs:551-1273`);
      `with_changed_files` reads `answer["code"]` back out of JSON; `search-bullets` says 500 where
      the rest say 400. `Refusal { code, error }`, handlers return `Result<Value, Refusal>`, `?`.
- TODO A command's flags, handler and "does it write" live in four places @effort(medium) @priority(C)
    - `output_for` (`cli.rs:1110`, ~190 lines of destructuring), `command_writes`,
      `command_writes_lines`, the `FilePut` check, the binary early-return + `unreachable!`.
      `Commands::Set(SetArgs)`-style `clap::Args` structs and a `Command` trait (`writes()`,
      `run()`). Keep every attribute (`allow_hyphen_values`, LOG's deliberate absences);
      `cli_hyphen_values` pins them; smoke the release binary (duplicate short flags only panic
      in debug).
- TODO Split `task.rs`; make `repository.rs` the deep read module @effort(high) @priority(C)
    - ~1,450 lines, four jobs (outline, trees, sort, write commands); reads spread over
      `task_at`, `task_parent_get`, `task_get_direct_children`, `resolve_task_tree`.
      `MarkdownTaskRepository<'a>` (it borrows the config since 2026-12-13) gains `task`,
      `task_by_uid`, `children`, `parent` over the outline. After the outline, in-process search and `TaskAddress` items.

## Decisions — answered

| | decision |
|---|---|
| **C1** | **A file normalises on write** — LF endings, a trailing newline, `U+FFFD` for undecodable bytes — and that is a written guarantee (see the module doc on `fs_utils`), not an accident. What matters is guaranteed: the number of lines and their order never change, so a line is never lost. Byte-exact round-tripping would mean giving up `Vec<String>`, which every module is written against. |
| **D2** | **A capture into a never-indexed vault mints nothing.** `mint_id` answers `None` for a vault with no ids, so `capture` and `add` write a plain task line; once a vault has been indexed even once, every task made afterwards is born with an id. Chosen over minting always because indexing rewrites every file and is offered behind a confirmation for that reason — creating a task must not be what quietly starts writing identities into notes whose owner never asked. The cost is named: the check reads every task line on each capture, on a path the user triggers by hand. |
| **C3** | **A vault's own settings live in `.agenda/config.json`**, every key optional, refusing an unknown key rather than ignoring it (2026-09-13). Chosen over flags because the CLI is spawned per HTTP request — flags would have put the vocabulary in the web backend rather than in the vault — and because the clients are already shaped for a file. `agenda-core config` answers what a run is actually using. |
| **C4** | **`change` and `set` stay two edits.** `change` edits the line in place and keeps the author's ordering; `set` re-renders it. Both are documented in `API.md` with when to reach for which. Folding them would have meant either reformatting lines people hand-ordered on the first `set`, or giving up the one canonical shape a rewrite produces. |
| **C5** | **The vault walk skips a folder it has already walked**, so a symlink back up lists a file once and linked-in folders are kept (2026-10-30). |
| **C6** | **A mistyped flag answers `{"code":400,…}` on stdout, exit 0**, as `API.md` promises, instead of clap's exit 2 (2026-10-30). |
| **C7** | **`file-get` decodes a non-UTF-8 file lossily**, as every other read does, and hashes what it answered (2026-10-30). |
| **C8** | **`add` is removed**; `capture` covers it and no client calls it (2026-10-30). |
| **C9** | ~~**One outline rule**: a non-blank non-code line pops ancestors at its indent or deeper~~ closing part superseded by C10; **One outline rule**: a non-blank non-code line pops ancestors at its indent or deeper; any heading ends the outline; a `#tag` line is no heading (2026-10-30). |
| **C10** | A line with no bullet marker under a bullet — prose, a heading at any indent, code — is that bullet's text whatever its indent; only a later bullet at the same or a smaller indent ends it. A file with such a line at column 0 is an invalid outline to the clients (D122), still read this way (2026-10-31). |
