# Plan: one vault scan, in process (no `rg`)

Candidate #3 of the architecture review of 2026-12-05
(`core/.agent/reports/architecture-review-2026-12-05.html`). Strong. This is TODO *Search
in-process instead of spawning `rg`; read each file once* (walkthrough #21) and closes #3
(`rg` honours `.gitignore`, reads non-`.md`) and #18 (`search.rs`'s two scan loops) for good.
**Delete this file when it ships.**

Best after `plan-outlined-file-edit.md` (the scan hands out outlined files), but it can go first:
then it hands out lines and the outline is built by the caller as today. Line numbers from
2026-12-05; re-locate by name.

## Why

Five modules walk the vault, two by spawning ripgrep:

| Walker | How |
|---|---|
| `grep.rs:~185-267` (`grep_task_lines`, used by `get`) | spawns `rg <pattern> .` — no `-g '*.md'`, honours `.gitignore`/`.rgignore`/`RIPGREP_CONFIG_PATH`, does not follow symlinks; three paths for three sources (memory regex, `rg`, `rg` minus overlay plus memory) |
| `bullet_search.rs:~152-191` (`search-bullets`) | spawns `rg` too, own `Memory`/`Overlay` fallback, then filters through `list_files` |
| `search.rs:~121-179` | two hand loops: list → read → `code_lines` → prose lines |
| `index.rs:~155-226` | `contains` scan over every file |
| `links.rs:~203-236` | walks every file and resolves every bullet (`referring_bullets`) |

They disagree on which files are the vault: `source::list_files` (`source.rs:~222`, and
`markdown_files` ~293-331) takes only `.md`, skips dotfiles, follows links and walks a folder once
(C5); `rg` does none of that. So a `- TODO x` in `notes.txt` is listed by `get` but never by
search; a gitignored folder's tasks vanish from views while the file drawer lists them.
Every matched file is read up to three times per `get` (rg; `read_string` + `.lines()` at
`grep.rs:~262`; `read_lines` in `repository.rs:~58`), more with `--include-children/-ancestors`.
LOG carries a rule that exists only because of this: "anything that shells out must handle the
overlay".

## What changes

One module (suggested `src/scan.rs`, GLOSSARY name *Vault scan*):

- `scan(source, prefilter: &Regex) -> impl Iterator<Item = ScannedFile>` over
  `source.list_files()`, in parallel (rayon) for `Dir`/`Overlay`, each file read **once**
  (`read_lines`), skipped with one whole-content `is_match` before line work;
- `ScannedFile { file, lines, code mask, matching line indices }` — and the outline, built lazily,
  if `plan-outlined-file-edit.md` landed (`OutlinedFile`).
- `grep.rs` keeps the *line check* (`LineCheck`, `line_check_for`) and becomes a filter over the
  scan's matching lines; the `rg` spawn and the three source paths are deleted.
- `bullet_search`, `search.rs` (both loops), `index.rs`'s scan and `links.rs` read through it.

`Cargo.toml`: add `rayon` (check it is not there); remove the unused `grep = "0.3.2"` crate
(walkthrough #10) while here.

## Contract

- Same answers for `get` (every strategy: `All`, `Tag`, `MultiTag`, `IncludeState`,
  `ExcludeState`, `Property`, `Union`), `search`, `search-bullets`, `backlinks`, `links`,
  `file-references`, `index` on `test-vault` — the scenario suite is the contract; run it before
  and after unchanged.
- **Behaviour change, intended, pin as new scenarios:** a task in a `.txt` file is no longer
  listed; a task in a gitignored folder is listed; a file reached through a symlinked folder is
  listed once (C5). Ask the user before shipping only if a client relies on the old set (grep
  `web/frontend/src` and `nvim/lua` for `.txt`/gitignore assumptions — expected none).
- `Memory` (`--input`) lists exactly what it was handed, non-`.md` included (documented on
  `list_files`) — keep.
- Order of answers: `get` sorts after filtering; the scan's order must not leak (sort is the
  query's job). `search-bullets` ranks — keep its ranking.

## Speed

Measure before and after on a generated 3,000-file / 23k-task vault (release build; the review
of 2026-10-17 has the numbers and generator notes in `.agent/TODO.md` *Refactor and performance
review*). The in-memory path already answered in 19 ms vs `rg`'s 14 ms on the small case —
**measure on 2,000+ files first**; if the scan is more than ~1.5× slower than `rg` on the
3,000-file vault, stop and report before deleting `rg`.

## Files to read

`src/grep.rs` (whole), `src/bullet_search.rs` (whole), `src/search.rs`, `src/source.rs`
(`list_files`, `markdown_files`, `read_lines`), `src/repository.rs`, `src/index.rs:150-230`,
`src/links.rs:195-300`, `src/query.rs` (`GrepStrategy`, `strategy_regex` ~507-660 — the
prefilter pattern comes from there). Vault: `.agent/GLOSSARY.md` (*Grep strategy*, *LineCheck*),
`.agent/LOG.md` (search "rg", "overlay", "shell"), walkthrough
`.agent/reports/core-review-walkthrough-2026-11-29.md` groups 1–2.

## Done when

- No `Command::new("rg")` in `src/`; no `rg` needed on PATH (update `README.md`/`install.sh` if
  they mention it).
- One place lists vault files (`list_files`); every walker reads through the scan.
- Scenario suite green; new scenarios for `.txt`, gitignored folder, symlink.
- Benchmark before/after written to `.agent/LOG.md`.
- LOG rule "anything that shells out must handle the overlay" deleted; GLOSSARY gains *Vault scan*.
