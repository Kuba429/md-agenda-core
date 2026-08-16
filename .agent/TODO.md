# TODO

Every item carries `@effort(low|medium|high)` and `@priority(A|B|C|D)`, in the
app's own property syntax, so that "what next" is decided against something
written down rather than re-argued each session.

- **effort** — `low` under an hour · `medium` a session · `high` spans sessions,
  or crosses the `core`/`web` boundary.
- **priority** — `A` user-facing or blocking · `B` worth doing · `C` hygiene ·
  `D` nice to have.

Pick by the ratio, not by what is freshest. Correct an estimate in place when it
turns out wrong — a wrong one is worse than none.

**Finished items are deleted, not archived.** What shipped is in the code and in
`git log`; what was worth learning goes to `LOG.md` as a lesson.

## Intake — how a request from the user becomes items in this file

The standing procedure is written out once, in `web/frontend/.agent/TODO.md`, and applies
here unchanged: take the user's words as the requirement, ground the item in the code
before filing it, split out anything only they can answer into **Needs Decision** (options
+ a recommendation + `@blocks`), check it against decisions already made, say what it
breaks, route by who is blocked, number stably (`D<n>` decisions), and then do whatever is
unblocked in the same pass. The user should never have to restate this.

## Needs Decision

- _(none)_

## Needs Review

- _(none)_

## In Progress

- _(none)_

## Planned

- **Make `tasks_sort`'s default criteria config-driven** @effort(medium) @priority(C)
  - `scheduled`, `priority` are hardcoded in `task.rs`. Blocked on `tasks_sort` not taking a config parameter — the signature ripples into tests and callers.
  - also make it possible to sort by tag - tasks that have the tag come before those that don't

- LATER **Fold `collect_backlinks_using_index` into the `_with_duplicates` variant** @effort(low) @priority(C)
  - Only tests call the non-duplicates one. See the TODO in `backlinks.rs`.

- #TODO address a task by its `uid`, not by `path:line` @effort(high) @priority(C)
  - Every id in the API is `path:line` — built in `repository.rs`, `task.rs` (children,
    `compute_parent`), split back apart by `task_filename_get` / `task_line_get`. It is an
    *address*, not an identity: inserting a line at the top of a file changes the address of
    every task below it, so an id handed out by one call can be stale by the next, and no two
    versions of a file can be compared by it.
  - Tasks now also carry `@id(...)` → `Task.uid`, written by `agenda-core index`. It was added
    **beside** the address deliberately, so nothing broke: `web`'s cache keys, its URLs
    (`?task=notes.md:7`) and `nvim`'s Store registry are all `path:line` today.
  - **One entry point already resolves one**: `get --uid` (`handle_get_by_uid`, `cli.rs:397`),
    which the web's diff view uses to open a task from a past commit rather than trusting the
    address it wore then (`web/frontend/.agent/TODO.md` D30). It answers by loading every task
    and scanning for the id — fine for one click, not for a hot path, since the CLI is spawned
    per HTTP request. Anything that resolves uids in bulk needs an index, not this in a loop.
  - Replacing it is the real fix and is a cross-repo change: core would resolve a `uid` to a
    file and line at every entry point, and both clients would move off addresses. The part
    that needs deciding first is what happens to a task with **no** uid — an unindexed vault, or
    a task typed by hand between index runs — since under this scheme it becomes unaddressable.

## Ideas

- _(none)_

## AI Suggestions

### Pending

- #TODO two files with the same stem in different directories collide in the backlink index
  @effort(medium) @priority(C)
  - Found while deleting `scan_dir_recursive`'s dead `vault_path`. `scan_vault_files` keys on
    the **basename stem**, and `files_map` is a `HashMap<String, PathBuf>`, so `a/notes.md` and
    `b/notes.md` are one key and the later scan wins — one of them silently has no backlinks.
  - The key is right for the syntax: a `[[link]]` names a file by its stem alone, so an index
    keyed on the vault-relative path could not be looked up from a link. The question is what
    an *ambiguous* link should do — pick the nearest, pick both, or report the collision — and
    that is a syntax decision, not an implementation one. Decide before changing anything.

## Decisions — answered

- **D2 · What does a capture into a vault that has never been indexed do?** (2026-08-16)
  → **Nothing.** `mint_id` answers `None` for a vault with no ids in it, so `capture` and `add`
  write a plain task line there. Once a vault has been indexed even once, every task made
  afterwards is born with an id. Chosen over minting always because indexing rewrites every file
  in the vault and is offered behind a confirmation for that reason — creating a task must not be
  what quietly starts writing identities into notes whose owner never asked. The cost is named:
  the check reads every task line in the vault on each capture, which is one scan on a path the
  user triggers by hand, not a hot one.

## Decisions — answered 2026-07-25

- **C1 · Should a file round-trip byte-exactly?** → **No change.** A file normalises on
  write (LF endings, a trailing newline, `U+FFFD` for undecodable bytes) and that is now a
  written guarantee rather than an accident — see the module doc on `fs_utils`. What *is*
  guaranteed is the part that matters: the number of lines and their order never change, so
  a line is never lost. Rebuilding the representation to preserve bytes would mean giving up
  `Vec<String>`, which every module is written against.
