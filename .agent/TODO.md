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

## Needs Review

- _(none)_

## Planned

- #TODO address a task by its `uid`, not by `path:line` @effort(high) @priority(C)
    - Every id in the API is `path:line` — built in `repository.rs` and `task.rs`, split apart by
      `task_filename_get`/`task_line_get`. It is an *address*, not an identity: inserting a line
      changes the address of everything below it, so an id handed out by one call can be stale by
      the next and no two versions of a file can be compared by it.
    - `get --uid` (`handle_get_by_uid`) already resolves one, by loading every task and scanning —
      fine for one click, not for a hot path, since the CLI is spawned per HTTP request. Anything
      resolving uids in bulk needs an index, not this in a loop.
    - Replacing it is a cross-repo change: core would resolve a `uid` at every entry point and both
      clients would move off addresses. **Decide first what happens to a task with no uid** — an
      unindexed vault, or one typed by hand between index runs — since under this scheme it becomes
      unaddressable.

## AI Suggestions — pending

- #TODO a non-bullet line with a state tag is listed as a task by `get` @effort(low) @priority(B)
    - Found 2026-10-09 writing the `overlay` scenario: a prose line in a `.md` file,
      `and a file … #TODO`, came back from `get --query state:TODO` (and plain `get`) on a
      plain directory. `AGENTS.md` and the glossary both say it is not a task.
    - Cause: `grep.rs::line_check_for` gives `All`, `IncludeState` and `ExcludeState`
      `LineCheck::PatternOnly` — "the pattern is state tags and nothing else, so every match is
      a task line" — and nothing after it asks `is_line_bullet`. `TaskLine` and
      `TaggedTaskLine` do not ask either.
    - Fix is one bullet check in `line_check_passes`, but it changes what every view in both
      clients lists for a vault with `#TODO` in prose or headings, so file it rather than slip it
      into the overlay work. Prove it first with a scenario under `test-vault/`.

- #TODO `change --property` expands `$` in the value @effort(low) @priority(B)
    - Found 2026-10-10 recording the web client's line-token fixtures: `task_change_property`
      replaces an existing `@key(...)` with `replace_all(&content, format!("@{}({})", key, val))`,
      and a replacement string expands `$0`, `$name`, `$$` — `change --property price 'a$0b$$c$5'`
      writes `@price(a$c)`. Appending (no existing property) writes it literally. The fix is
      `regex::NoExpand`. The browser writes the value as typed (not pinned until core agrees);
      add a fixture case when this lands.

- #TODO `change`'s tag and property edits reach past the token @effort(medium) @priority(C)
    - A tag edit sees a `#tag` inside a code span: `--remove-tag x` empties the span
      `` `#x` ``, and `--add-tag x` finds `` `#x` `` carried and adds nothing. A property removal
      squeezes **every** double space on the line and trims its end, carried property or not.
      Both cut against "a menu act changes only the token it names" (R15). The browser's copy
      mirrors the first two (pinned) and skips the squeeze when nothing was removed. Changing
      the code-span rule also changes what `tags_populate` reads, so what queries list — a
      decision, asked of the user 2026-10-10.

- #TODO `sort` by state is alphabetical, not the cycle order @effort(low) @priority(C)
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
