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

- _(none)_

## Needs Review

- _(none)_

## Planned

**Architecture review 2026-12-05** (`reports/architecture-review-2026-12-05.html`): all four strong
deepening candidates shipped (2026-12-05 `VaultSource` effects; 2026-12-06 `OutlinedFile`, vault
scan, `Query`) — LOG has the rules and the benchmarks. The last of what they touched — the
`task.rs` split, the `Command` trait and `VaultPath` — shipped 2026-12-13.

- TODO address a task by its `uid`, not by `path:line` @effort(high) @priority(C)
    - Every id in the API is `path:line` — built in `repository.rs` and `task_edit.rs`, split apart by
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
| **C11** | **`change --state` outside the vocabulary is a 400**, nothing written (2026-12-13, (a)): written, the line is no task any more and vanishes from every view. |
| **C12** | **A `Dir` vault that is not a directory is refused at config load** — every command answers `{"code":400,…}` — and `get` no longer retries a failed read or answers `[]` for it; a read that fails answers 500 (2026-12-13, (a)). Both clients already treat an object with `code >= 400` as a refusal. |
| **C13** | **`set`/`capture --property` in neither `key=value` nor `key(value)` is a 400**, one grammar (`task::parse_property_arg`) (2026-12-13, (a)). |
| **C14** | **Tree nodes honour `--include-body`**: without it every node of an `--include-children`/`--include-ancestors` tree answers `body: ""` (2026-12-13, (a)). No client read a tree node's body without asking for it. |
| **C15** | **`tabWidth` stays, documented in `API.md` as the body indent step** — a tab is always 2 columns (2026-12-13, (c)). Nothing visible changed. |
| **C16** | **`defaultFile` is read and ignored**, no longer answered by `config` (2026-12-13, (a)). |
| **C17** | **`get` keeps building a `Value`** — serialising its structs straight to the writer would save ~75 ms of 250 on a 5.6 MB vault and reorder `properties` (2026-12-13, (a): item dropped). |
