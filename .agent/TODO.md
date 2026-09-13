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

- _(none)_

## Needs Review

- _(none)_

## Planned

- #TODO prune the noise: comments, tests, vault @effort(high) @priority(B)
    - Delete comments that restate the code beside them; a comment earns its place by saying *why*,
      or what breaks if the code changes. Keep only load-bearing tests. Same for this vault's own
      `LOG.md` and `TODO.md`. A file at a time, suites green between.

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

- LATER #TODO fold `collect_backlinks_using_index` into the `_with_duplicates` variant
  @effort(low) @priority(C)
    - Only tests call the non-duplicates one. See the TODO in `backlinks.rs` and the `LOG.md` note
      on why they are not equivalent.

## AI Suggestions — pending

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

- #TODO two files with the same stem in different directories collide in the backlink index
  @effort(medium) @priority(C)
    - `scan_vault_files` keys on the **basename stem** into a `HashMap<String, PathBuf>`, so
      `a/notes.md` and `b/notes.md` are one key and the later scan wins — one of them silently has
      no backlinks.
    - The key is right for the syntax: a `[[link]]` names a file by its stem alone, so an index
      keyed on the vault-relative path could not be looked up from a link. The question is what an
      *ambiguous* link should do — pick the nearest, pick both, or report the collision — and that
      is a syntax decision. Decide before changing anything.

- #TODO `get` is seven commands under one name @effort(medium) @priority(C)
    - `Commands::Get` carries seventeen flags, and `get_output` dispatches them through an if-else
      chain of seven mutually exclusive branches: `--query-debug`, `--uid`, `--task-id`,
      `--next-state`, `--previous-state`, `--parent-of`, `--parent`, then the filtered fallback.
      Passing two is not refused — whichever comes first in the chain silently wins.
    - `--next-state` and `--previous-state` touch no vault: they are `config.state_next`, the same
      question `states` answers, reached through a command that takes a vault directory.
    - As separate subcommands each one's flags would be its own and clap would refuse the
      combinations rather than picking one. **Breaking for both clients** — needs a decision, and it
      is cheap to defer.

## Decisions — answered

| | decision |
|---|---|
| **C1** | **A file normalises on write** — LF endings, a trailing newline, `U+FFFD` for undecodable bytes — and that is a written guarantee (see the module doc on `fs_utils`), not an accident. What matters is guaranteed: the number of lines and their order never change, so a line is never lost. Byte-exact round-tripping would mean giving up `Vec<String>`, which every module is written against. |
| **D2** | **A capture into a never-indexed vault mints nothing.** `mint_id` answers `None` for a vault with no ids, so `capture` and `add` write a plain task line; once a vault has been indexed even once, every task made afterwards is born with an id. Chosen over minting always because indexing rewrites every file and is offered behind a confirmation for that reason — creating a task must not be what quietly starts writing identities into notes whose owner never asked. The cost is named: the check reads every task line on each capture, on a path the user triggers by hand. |
| **C3** | **A vault's own settings live in `.agenda/config.json`**, every key optional, refusing an unknown key rather than ignoring it (2026-09-13). Chosen over flags because the CLI is spawned per HTTP request — flags would have put the vocabulary in the web backend rather than in the vault — and because the clients are already shaped for a file. `agenda-core config` answers what a run is actually using. |
| **C4** | **`change` and `set` stay two edits.** `change` edits the line in place and keeps the author's ordering; `set` re-renders it. Both are documented in `API.md` with when to reach for which. Folding them would have meant either reformatting lines people hand-ordered on the first `set`, or giving up the one canonical shape a rewrite produces. |
