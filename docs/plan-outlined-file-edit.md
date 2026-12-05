# Plan: one outlined-file edit (merge `TaskFileRef` and `OutlinedFile`)

Candidate #2 of the architecture review of 2026-12-05
(`core/.agent/reports/architecture-review-2026-12-05.html`). Strong. Subsumes the rest of TODO
*One outline per file, built once* (walkthrough #19) and prepares *Split `task.rs`* (#26).
**Delete this file when it ships.**

**Done before this:** VaultSource owns every file effect (2026-12-05) (it makes `Overlay` a full test adapter for
writes, which this plan's tests lean on). Line numbers below are from 2026-12-05; re-locate by
function name.

## Why

Every mutation hand-rolls the same dance — read the file's lines, build `Outline::of`, splice a
`Vec<String>`, join (`lines_content`), `source.write_file`:

- `task.rs` — `task_set_fields` (~665-762), `task_change` (~846-855), `capture` (~893-935), the
  subtask insert (~634-639)
- `bullet.rs` — `bullet_set` (~161-223), `bullet_add` (~238-315)
- `index.rs` — `index_task` / the bullet and file targets (~282-352, ~365-432)

Two file wrappers already exist and overlap: `TaskFileRef` (`task.rs:~428-472`, private: filename,
validated line, lines, `write()`) and `OutlinedFile` (`task.rs:~157`, lines + outline for reads).
bullet.rs and index.rs cannot use `TaskFileRef` and rebuild it. `Outline::of` is rebuilt several
times on the same lines inside one call (`task.rs:120,511,531,542,736`, `bullet.rs:178-183`).

Two rules disagree:

- **Body.** `Task.body` is everything under the line (`task.rs:~251`); `BulletRef.body` starts at
  the first child (`bullet.rs:~49-67` `split_text_and_body`). Same word, two meanings.
- **Body indent on write.** `set --body` indents at `task_indent + config.tab_width`
  (`task.rs:~733-756`) and replaces text and children together; `bullet-set` copies the existing
  child indent (`child_indent`) and splits text from body (`bullet.rs:~180-212`).
- **Line writer.** `task_line_render` (`task.rs:~476-502`, used by `set` and `capture`) re-renders
  the line canonically; `LineChange` (`task.rs:~811-855`) does token edits through `line.rs`. This
  one is **decided** (C4: `change` and `set` stay two edits) — keep both writers, put both behind
  the new module.

Testability: every writer above is reachable only through tempdir copies in
`integration_tests.rs`, which defines ~12 near-identical `copy()`/`vault()` helpers (lines ~1976,
2436, 2511, 3041, 3219, 3380, 4220, 4557, 4935, 5059, 5281, 5394).

## What changes

One module (suggested `src/outlined_file.rs`, name it in GLOSSARY) that owns a file's lines and
its outline for the length of one command:

- `OutlinedFile::load(source, file) -> Result<Self, …>`; `from_lines(lines)` for tests.
- reads: `line(i)`, `outline()`, `task_at(i)`, `bullet_at(i)` — the questions now answered by
  `OutlinedFile`, `task_at`, `bullet::resolve`.
- edits (each keeps the outline valid — rebuild after a splice, or update it): `replace_line(i,
  text)`, `replace_subtree(i, lines)`, `insert_child(i, position, lines)`, `set_body(i, body)`,
  `insert_after_subtree(i, lines)`.
- `commit(self, source) -> Result<(), String>` — the one write.
- `TaskFileRef` becomes this; the address parsing it does (`task_filename_get`/`task_line_get`)
  stays where it is until `plan-…address…` (not written yet; walkthrough #22).

Every mutation in task.rs, bullet.rs and index.rs is rewritten as load → verbs → commit.

## Decision needed before the body rule is unified

Unifying `set --body` and `bullet-set`'s body indent changes what one of them writes. This is
**a visible effect and possibly a spec rule** (`wiki/spec/` — CLAUDE.md *Spec or client?*). Ask
the user: which indent does a written body take — the existing children's indent (bullet-set's
rule, follows the file) or `tabWidth` (set's rule)? Note memory: the user wants indent to follow
the file's own indent (raised for desktop, "indent follows file, later") — recommend
`child_indent`, falling back to `tabWidth` when the bullet has no children. Until answered, keep
both rules as two verbs (`set_body_at_tab_width`, `set_body_like_children`) and move on.

The *meaning* of `body` in JSON (`Task.body` vs `BulletRef.body`) is API (`core/API.md`) — do not
change either answer; name the two internal notions differently (`subtree` vs `body`).

## Contract

Before any move, pin every writer's exact output with a scenario test per case (most exist in
`integration_tests.rs` — list which writer each covers and add what is missing): `set` with each
field, `--body` on a task with and without children, tab-indented files, a task opening a code
fence (1ff5e879), a lone marker (e5fae655), `change` token edits, `capture` into a file/under a
task/under a uid, `bullet-set` text-only/body-only/both, `bullet-add` positions, `index` single
targets. Then **one shared tempdir helper** replaces the ~12 copies.

## Tests that become possible

Pure tests: `OutlinedFile::from_lines(lines)` → verbs → `.lines()` compared with expected lines,
no disk. Each writer's edge cases move to unit tests beside the module; integration tests keep one
end-to-end case per command.

## Files to read

`src/task.rs` (the functions above, `TaskFileRef`, `OutlinedFile`, `child_indent`,
`subtask_insert_index`, `dedent_lines`), `src/bullet.rs` (whole), `src/index.rs:230-432`,
`src/outline.rs` (whole — the C10 rule, `end`, `text_end`, `children`), `src/line.rs` (writers),
`src/code_block.rs`. Vault: `.agent/GLOSSARY.md` (*Outline*, *TaskFileRef*, *Bullet path*),
`.agent/LOG.md` ("All task file access goes through `TaskFileRef`", outline entries), decisions
C1, C4, C9, C10 in `.agent/TODO.md`.

## Done when

- No `Outline::of` call in task.rs/bullet.rs/index.rs outside the new module.
- No `write_file` call outside `OutlinedFile::commit` and `files.rs`/`file_move.rs`.
- Contract tests unchanged and green; the ~12 copy helpers are one.
- GLOSSARY entry for the module; *TaskFileRef* entry replaced; LOG rule updated.
- The body-indent question asked (and answered or parked under *Waiting on you* in
  `web/frontend/.agent/TODO.md`).
