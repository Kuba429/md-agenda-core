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

- **D2 · What does a capture into a vault that has never been indexed do?** @blocks(a new task is
  born with an id)
  - Minting an id there means an unindexed vault starts growing ids one task at a time, from a
    cache with nothing to check against; the first real `index` pass then renumbers from the
    smallest free number and those tasks change identity.
  - Options: **(a)** mint always — simple, and the renumber is the already-accepted cost of an
    index pass (`D28`, web vault); **(b)** mint only when the vault already has at least one id,
    so an unindexed vault stays untouched until the user asks; **(c)** mint always *and* stop
    renumbering indexed-by-capture tasks, which means giving up gap-filling.
  - **Recommendation: (b).** It keeps the promise that nothing writes an id into the user's files
    until they ask for it once, and after that first pass every capture is stable. (a) writes
    identities into a vault whose owner never opted in, and (c) trades a rule that is already
    written down for a special case.

## Needs Review

- _(none)_

## In Progress

- _(none)_

## Planned

- #TODO a new task is born with an id @effort(medium) @priority(B) @blockedBy(D2)
  - **Asked for 2026-08-16:** creating a task should give it its `@id(...)` there and then, rather
    than leaving it identity-less until the next index pass. Every client benefits at once — the
    diff can pair a task created since the last commit, and the web's changes view stops asking to
    be indexed after every capture.
  - `task_capture` (`task.rs:992`) writes the line through `task_line_render` with `None` for the
    id, and says why in a comment: *"ids are written only by `index`, so that a write command never
    has to be able to mint one."* This item reverses that deliberately, so the comment goes with it.
    `task_add` is the same shape and should follow.
  - The machinery is already there and is exactly what it was built for: `index.rs`'s sequence
    cache is documented as belonging to the **incremental** path — "adding one task to an
    already-indexed vault, where re-deriving everything would be absurd" — and an index pass leaves
    it at the vault's high-water mark. What is missing is a public way to take the next id;
    `index_vault` is the module's only `pub fn` today.
  - **The cache is a hint, not an authority.** A vault edited by hand between runs can already wear
    the id the cache would hand out, and two tasks may not share an identity. So a mint either
    checks the vault first (a full scan, on a path spawned per HTTP request — too expensive for
    every capture) or accepts that a collision is resolved at the next index pass, which already
    reissues the second wearer. Take the second, and say so in the report.
  - Decide **D2** first: what a capture does in a vault that has never been indexed.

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

## Decisions — answered 2026-07-25

- **C1 · Should a file round-trip byte-exactly?** → **No change.** A file normalises on
  write (LF endings, a trailing newline, `U+FFFD` for undecodable bytes) and that is now a
  written guarantee rather than an accident — see the module doc on `fs_utils`. What *is*
  guaranteed is the part that matters: the number of lines and their order never change, so
  a line is never lost. Rebuilding the representation to preserve bytes would mean giving up
  `Vec<String>`, which every module is written against.
