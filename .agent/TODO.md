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

- **Natural-language date resolution** @effort(high) @priority(B)
  - A `date` subcommand (`agenda-core date --expr "next friday"`): pass `2025-09-29` / `2025-09-29T15:49` through unchanged, resolve `today` / `today+3` / `today-7` natively, otherwise shell out to GNU `date -d` (argv, never a shell string). Answer `{ input, date }`, with `date: null` when it does not resolve — a null is a normal answer here, not an error.
  - This is half a feature: the frontend drives it, and the full plan is in `web/frontend/.agent/TODO.md` item 2.

- **Make `tasks_sort`'s default criteria config-driven** @effort(medium) @priority(C)
  - `scheduled`, `priority` are hardcoded in `task.rs`. Blocked on `tasks_sort` not taking a config parameter — the signature ripples into tests and callers.
  - also make it possible to sort by tag - tasks that have the tag come before those that don't

- LATER **Fold `collect_backlinks_using_index` into the `_with_duplicates` variant** @effort(low) @priority(C)
  - Only tests call the non-duplicates one. See the TODO in `backlinks.rs`.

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
