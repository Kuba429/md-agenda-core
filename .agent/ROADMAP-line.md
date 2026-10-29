# Roadmap: `line.rs`, one module for what a bullet line says

Deepening candidate 1 of the 2026-10-29 architecture review. Built one step at a time by
successive agents. **Delete a step from this file in the commit that finishes it** (the vault's
rule for finished work); when the last step goes, delete the file and fold the lasting *why*
into `LOG.md`.

**Branch: `refactor/line`**, cut from `vibe`. All steps are committed there, never on `vibe`.
This file exists only on that branch. The user does not say which branch to be on: an agent
told to work on this refactor checks out `refactor/line` itself; an agent asked for anything
else goes back to `vibe` first. `vibe` carries a pointer in `core/.agent/TODO.md`. Merging
into `vibe` happens only when the user says so.

## Decisions (grilled 2026-10-29)

- **Tab width stays a constant.** `line::indent` counts a tab as `TAB_WIDTH = 2` (today's
  literal); `AgendaConfig::tab_width` (default 4) stays what a body indents by. Measuring tabs
  differently would re-nest existing vaults and the web parser mirrors the current rule, so it
  is its own decision. The GLOSSARY claim that `tab_width` is "what a tab counts as when
  indentation is measured" is wrong; step 2 corrects it.
- **`line.rs` knows no config.** `state_tag`, `has_state`, `line_with_state` stay in `task.rs`
  and call `line::tags`. `line.rs` is testable on plain strings.
- **Duplicate `@id`**: the reader keeps the last, so `with_uid` replaces only the last and leaves
  the others. A second `index` run then answers `written: 0`.
- **Core first, web last.** Core steps never regenerate fixtures, never touch `web/` or `nvim/`,
  and never `cargo install` (the installed `agenda-core` is the one the user's servers run).
  The web client follows in the final phase, once core is done.
- **The tab-indent fixes (step 3) are in scope**, each its own commit with its scenario first.

## Why

No module owns "a line". Each consumer re-derives a slice of it:

- Inline code is blanked in four places (`task.rs::without_inline_code`, three
  `INLINE_CODE_RE` sites in `links.rs`) and not at all in `index.rs::line_with_id`.
- `@id` has a reader that keeps the **last** match (`task.rs::written_properties`) and a writer
  that takes the **first**, code included (`index.rs::line_with_id`). That is the TODO bug
  "`index` rewrites `@id(` inside inline code, and never settles". `bullet_search.rs::ID_RE` is a
  third reader.
- Indent is measured by `compute_line_indent` (22 uses in `task.rs`, 8 in `bullet.rs`, 3 in
  `links.rs`, 2 in `bullet_search.rs`), by `trim_start` length (`dedent_lines`, `written_links`)
  and by counting spaces (`task_set_fields`, `subtask_insert_index`). Tabs disagree.
- Seven call sites run a full `Task::from_string` only to read a uid.

The deletion test passes: delete the copies and the rules concentrate in one place.

## Target interface (what callers learn)

`src/line.rs`, all functions over `&str`, no config, no I/O, no vault. Names are a starting
point; an agent may adjust them if the step's tests read better, but keep the **one owner per
rule** and never leave a second copy behind.

- `indent(line) -> usize`, `split_indent(line) -> (&str, &str)`: leading whitespace and the rest.
  A tab counts `TAB_WIDTH` (today a literal `2` in `compute_line_indent`, with the config's
  `tab_width` a separate notion; step 2 settles it, do not fold them silently).
- `bullet_marker(line) -> Option<char>`, `is_bullet(line)`, `bullet_text(line)`.
- `prose(line) -> String`: the line with inline code blanked byte for byte (today
  `without_inline_code`). The one place `INLINE_CODE_RE` lives.
- Token readers: `tags(line)`, `properties(line)`, `uid(line)`, `links(line)` (ranges index the
  line as written). `uid` reads exactly as `properties` does: outside code, last match wins.
- Token writers: `with_tag`, `without_tag`, `with_state`, `with_property`, `without_property`,
  `with_uid`, `without_tokens`. A writer sees the same tokens the reader reports.

`Task::from_string` stays; it becomes one consumer. `web/frontend/src/repository/line-tokens.ts`
mirrors the token grammar and is pinned by `unit/fixtures/line-tokens.json`; the `bullet-text`
fixtures pin `bullet.rs`.

## Rules for every step

- One step, one commit, `verb: line - description`, one line, no body, no trailers.
- Behaviour-preserving unless the step says **BEHAVIOUR CHANGE**. A move step changes no test
  expectation. Never mix a move with a fix.
- Before committing: `cargo build`, `cargo clippy --all-targets`,
  `AGENDA_VAULT_DIR=test-vault cargo test --lib -- --test-threads=1` from `core/`,
  `cargo fmt --check`. Do not rebuild or `cargo install` core while another suite runs.
- Core steps 1 to 10 touch nothing outside `core/`. The web suite is allowed to be stale on this
  branch until phase W.

## Steps

### 1. Create `line.rs` with the code-blanking rule

Add `src/line.rs` (register in `lib.rs`) holding `INLINE_CODE_RE` and `prose(line)`, moved out
of `task.rs` (`without_inline_code`). `task.rs`, `links.rs` (its three sites, including
`written_links`) call `line::prose`. Unit tests in `line.rs`: code blanked byte for byte,
multi-byte text around code, unmatched backtick, adjacent spans. No behaviour change.

### 2. Move indent into `line.rs`

Move `compute_line_indent` to `line::indent`; add `split_indent`. Replace every caller (all four
files) mechanically; leave `dedent_lines`, `task_set_fields`, `subtask_insert_index` and
`task_change_property` on their own measuring for now. Write the tab-width question down in
`LOG.md` if the literal `2` and `AgendaConfig::tab_width` are two notions; do not change either.
No behaviour change.

### 3. Adopt `split_indent` in the three places that disagree **BEHAVIOUR CHANGE**

`dedent_lines` and `written_links` (`trim_start` length), `task_set_fields` and
`subtask_insert_index` (spaces only), `task_change_property` (char index used as a byte index
in `split_at`). Each one in its own commit, each with a scenario under `test-vault/` first
(`\t- child` under a parent: `set` keeps the indent and the parent, `change --property`
keeps it, `add` inserts at the right line). This closes the TODO item "`set` drops a tab indent
and moves the task to the top level". Delete that TODO item with the last commit.

### 4. Move the bullet marker and bullet text

`is_line_bullet` (task.rs), `bullet.rs::marker_of`, `bullet.rs::bullet_text` become
`line::is_bullet`, `line::bullet_marker`, `line::bullet_text`. Callers updated, including
`index.rs::is_task_line`, and `bullet.rs::indent_child_line` moves with them if it reads
naturally there. Unit tests for `*`, `-`, `+`, no marker, `-x` (not a bullet), tabs. No
behaviour change.

### 5. Move the token readers

`tag_ranges`, `written_tags`, `written_properties` and their structs into `line.rs`, exposed
as `line::tags` and `line::properties`; `state_tag` and `has_state` stay in `task.rs` (they need
the config) and call them. `links::written_links` moves too (`line::links`) with its regexes.
Pure move: same bodies, same tests moved with them. No behaviour change.

### 6. Add `line::uid` and use it where only a uid is wanted

`uid(line) -> Option<&str>` over `properties`, last match wins, outside code. Replace the
seven `Task::from_string(...).uid` sites (`bullet.rs` x2, `index.rs` x3, `links.rs` x2,
`bullet_search.rs` x2 where only the uid is used). Confirm `Task::from_string` derives its
`uid` from the same function so there is one definition. Add a test that the two agree on every
line of a corpus (the test-vault files). No behaviour change; faster as a side effect, say so
in the commit only if measured.

### 7. Move the token writers

`line_with_state`, `line_with_tag`, `line_without_tag`, `line_without_tokens`,
`opens_a_word`, `carries_tag`, and the property edit inside `task_change_property` (extract a
`line::with_property(line, key, value)` / `line::without_property(line, key)` first, in its
own commit, then move). Callers keep the file I/O; `line.rs` does the text. Move their tests.
No behaviour change.

### 8. One owner for the `@id` writer **BEHAVIOUR CHANGE**

Write the failing scenarios first under `test-vault/`: `` `@id(x)` `` in inline code is left
alone and the task gets a fresh `@id`; a line with `@id(5) ... @id(1)` rewrites the one the reader
reports, so a second `index` run reports `written: 0`. Then `line::with_uid(line, uid)` built on
`line::properties` (replace the last real match, else append), and `index.rs::line_with_id`
becomes a call to it (delete the old body). `bullet_set` and `index` share it. Delete the
TODO item "`index` rewrites `@id(` inside inline code, and never settles". Check
`web/frontend/src/repository/line-tokens.ts` for the same first-match and file what you find
rather than editing it here.

### 9. Remove the last `@id` reader

`bullet_search.rs::ID_RE` / `without_id` becomes `line::without_property(text, "id")` over the
same grammar (inline code kept, one space removed as `change` does). This is a
**BEHAVIOUR CHANGE** if `search-bullets` answered text differently for an `@id(` in code; add
the scenario first. Delete `ID_RE`.

### 10. Close out

`grep -n "INLINE_CODE_RE\|compute_line_indent\|trim_start().len()\|\"@id(\"" src/*.rs`: every
remaining hit is inside `line.rs` or is a deliberate non-line use, named in a comment-free way
(a `LOG.md` line). Update `GLOSSARY.md` (add **Line**: `line.rs`, the one owner of indent,
bullet marker, prose, tokens and their edits; point the **Task** entry at it), `README.md`'s
module map, and `AGENTS.md` if it names moved symbols. Add to `LOG.md`: the web
`line-tokens.ts` mirrors `line.rs`, and its fixtures are the pin. The TODO item "Split
`task.rs`" gets its `line.rs` half struck (the outline half stays). List the behaviour changes
made (steps 3, 8, 9) at the top of phase W as the exact set of fixture diffs to expect. Do not
delete this file yet: phase W follows.

## Phase W: the web client follows

Only after step 10. Work in `web/frontend` under its own rules (`AGENTS.md`, `CODING_STANDARDS.md`,
the `.agent/LOG.md` sections for the repository; commit format `AI: verb: context - description`;
run `frontend-reviewer` on the range at the end).

### W1. Regenerate the fixtures against the branch's binary, and read the diff

`cargo build --release` in `core/`, then run both generators with that binary first on `PATH`
(`PATH=<abs>/core/target/release:$PATH bun unit/fixtures/make-line-token-fixtures.ts`, same for
`make-bullet-fixtures.ts`). Never `cargo install`. The diff of `line-tokens.json` and
`bullet-text.json` must be exactly the behaviour changes of steps 3, 8 and 9, nothing else.
Any other difference is a regression in a core move step: fix it in core first, on this branch.
Commit the fixtures alone.

### W2. Bring `line-tokens.ts` and `bullet-text.ts` to the fixtures

Make `unit/LineTokens.test.ts` and `unit/BulletText.test.ts` pass again: the same `@id` rule
(outside code, last match, collapse nothing), the tab-indent rule, whatever W1 showed. One
commit per rule. Check `line-tokens.ts` for a first-match `@id` reader and fix it here.

### W3. Full web suites, once, fail-fast

`yarn lint`, `yarn test`, then `./test-e2e --bail` from `web/` (ports and `DISPLAY=:0` per the
memory rules; no edits during the run). Then close out: delete this file, remove the pointer in
`vibe`'s `core/.agent/TODO.md` as part of the merge, and ask the user whether to merge
`refactor/line` into `vibe`.
