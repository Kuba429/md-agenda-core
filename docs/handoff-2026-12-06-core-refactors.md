# Handoff 2026-12-06 — core refactors: one outlined-file edit · one vault scan · the query owns the read pipeline

The user (2026-12-06): "plan a batch of work for next refactors from the plan — plan work in a way
that has clear checkpoints in which app is fully usable and the progress can be continued later."
The refactors are the three remaining strong candidates of the architecture review of 2026-12-05
(`core/.agent/reports/architecture-review-2026-12-05.html`), each a plan in `core/docs/`:

- **A** `core/docs/plan-outlined-file-edit.md` — one `OutlinedFile` owns a file's lines and outline
  for one command; every mutation is load → verbs → commit.
- **B** `core/docs/plan-vault-scan.md` — one in-process scan, no `rg`.
- **C** `core/docs/plan-query-pipeline.md` — `Query::prepare(...).tasks(...)` owns `get`'s pipeline.

Order A → B → C (B hands out A's outlined files; C asks B's scan). **Each plan ends in a
checkpoint**: merged into `vibe`, core installed, full core suite and full web e2e green, pushed —
the app is fully usable there and the next plan can start in a later session from this file.
Core only: no client code changes (web, nvim, desktop call the CLI; answers must not change except
B's intended file-set change). **Self-deleting: the last step deletes this file.**

## Progress

Ticked by the orchestrator with the commit range.

- [x] S0 Set-up, baseline, benchmark vault and baseline numbers (36c42d16..2c57bf2a)
- [x] A1 Contract: every writer's exact output pinned; one shared tempdir helper (1b0d3f1e..f1a38375)
- [x] A2 `OutlinedFile` module; task.rs writers move onto it (22109a01..9fb5625d)
- [x] A3 bullet.rs and index.rs move onto it; the ~12 helpers become one; docs (ef4ca235..fd399071)
- [x] **Checkpoint A** — review, fixes, full suites, merge into `vibe`, push (a1e8f8c7 fix; core 635, web unit 1137, e2e 406)
- [x] B1 Contract: new scenarios (`.txt`, gitignored folder, symlink) + benchmark before (1b3ef39b; benchmark before = *Baseline*)
- [x] B2 `scan.rs`; `grep.rs` and `bullet_search.rs` read through it; `rg` gone (1e27afa0..818da267; get 179→145 ms, search-bullets 63→41)
- [x] B3 `search.rs`, `index.rs`, `links.rs` read through it; benchmark after; docs (4fdaa9ac..23193299)
- [x] **Checkpoint B** — review, fixes, full suites, merge into `vibe`, push (8bab54a7 fix; core 646, web unit 1137, e2e 406)
- [x] C1 Contract: the `get` cases the plan lists (4a3b6a5a)
- [x] C2 `Query::prepare` / `tasks`; strategy pattern and line check as one type; the cycle broken (b5b0a075)
- [x] C3 cli and the test sites call `Query`; `Files` strategy; sort after filter; benchmark; docs (see *Questions found*)
- [ ] **Checkpoint C** — review, fixes, full suites, merge into `vibe`, push
- [ ] Landing

## Branch and worktree

- Work branch `vibe`. Batch branch `core-refactors-2026-12-06` from it.
- Worktree `../agenda-monorepo-wt-core-1206`
  (`git worktree add -b core-refactors-2026-12-06 ../agenda-monorepo-wt-core-1206 vibe`).
- Install: `cd web/frontend && yarn install --frozen-lockfile --ignore-engines`; `cd ../backend &&
  bun install`; core builds in the worktree (`cd core && cargo build`).
- The web e2e suite runs the **installed** `agenda-core`. `cargo install --path core` happens
  **only at a checkpoint**, with nothing else running (memory: never rebuild core mid-run).
- Each checkpoint first `git merge vibe` (never rebase), then lands as a merge into `vibe` from the
  main tree: `git merge --no-ff core-refactors-2026-12-06 -m "AI: changed: todo - merge core
  refactors checkpoint <A|B|C>"`, then `./push-upstream.sh` and `git push origin vibe`,
  `git push cloud vibe`. The batch branch carries on from there.
- **Resuming in a later session:** the first unticked box; recreate the worktree from the batch
  branch if it is gone (`git worktree add ../agenda-monorepo-wt-core-1206 core-refactors-2026-12-06`).

## Agents

Roster `wiki/agents.md`. One run per step; the orchestrator does checkpoints' merges itself.

| Step | Agent (model) | Brief |
|---|---|---|
| S0 | `suite-runner` (haiku) + `builder` (sonnet) for the generator | full / pointer |
| A1, B1, C1 | `contract-writer` (sonnet) | pointer: *Rules*, the step, its plan |
| A2, A3, B2, B3, C2, C3 | `implementer` (opus; **sonnet override while the account's opus limit holds** — it reset 2026-12-06 22:00) | pointer: *Rules*, *Decisions*, the step, its plan whole |
| Checkpoint review | `diff-reviewer` (sonnet) | `core <range> core/docs/plan-<x>.md` |
| Checkpoint fixes | orchestrator inline if ≤5 small, else `fixer` (sonnet) | full: the findings |
| Checkpoint suites | `suite-runner` (haiku) | full: the commands in *Checkpoint* |
| Landing 1–2 | `scribe` (haiku) | full: the edits |

All sequential: every step edits core and runs the core suite. Nothing else runs on the machine
while a checkpoint's web e2e runs.

## Brief contract

"Read `core/docs/handoff-2026-12-06-core-refactors.md`, sections *Rules for every agent*,
*Decisions*, *Orchestrator's notes* and *<step>*; and `core/docs/plan-<x>.md` whole. Work in
`/home/kuba/projects/agenda-monorepo-wt-core-1206`; do <step>." Reports ≤200 words: commits (hash +
subject), test counts, deviations and why, questions (also appended to *Questions found*).

## Rules for every agent

- Work only in the worktree. **Never read, write or clean the user's real vault**; only
  `core/test-vault` and `web/test-vault` (disposable: `git checkout -- <vault>`, `git clean -fdq
  <vault>`; never commit what suites leave there).
- Read first: `core/AGENTS.md`, `core/.agent/GLOSSARY.md`, the plan file; `core/.agent/LOG.md`
  where the plan says.
- Tests: from `core/`: `AGENDA_VAULT_DIR=test-vault cargo test --lib -- --test-threads=1` (full);
  one test `… cargo test --lib <name> -- --test-threads=1`; `cargo clippy` (no new warnings on
  touched files). Long runs to a file (`… > out.txt 2>&1; echo EXIT $? >> out.txt`), never piped to
  `tail`. **Never `cargo install`** (checkpoints only). Format only the files you touch
  (`rustfmt --edition 2024 <file>`).
- Scenario TDD (`core/AGENTS.md`): one `test-vault/<case>/` per case with a `## Test Case` header,
  one function each in `src/integration_tests.rs`. New tempdir tests use the shared helper (A1
  makes it; until then, the one C1 of 2026-12-05 added in `file_effects_scenario`).
- **Tests first. Never lose user text**: a writer's output is pinned byte-exact before it moves.
- A failing test that means nothing is deleted, not forced. Run only your step's gate.
- **No CLI answer changes** except where the plan says (B's file set). A JSON answer that would
  change: stop, write it under *Questions found*, report.
- Commits: one change, one commit, one line, no body, no trailers, `git add <paths>` only (never
  `-A`), never amend/rebase/reset. Format `verb: namespace - description` (core), this file and
  TODOs `AI: changed: todo - …`. Comments are a last resort.
- Benchmarks: release build (`cargo build --release`), the generated vault from S0, nothing else
  running; best of 5; trust ratios.

## Decisions (planner, settled — do not reopen)

- **D1 (A) — Body indent stays two verbs.** The plan's question (written body: children's indent vs
  `tabWidth`) is a visible change and maybe a spec rule — not decided here. Keep
  `set_body_at_tab_width` and `set_body_like_children`; the question goes under *Waiting on you*
  in `web/frontend/.agent/TODO.md` at Checkpoint A (recommendation: children's indent, falling back
  to `tabWidth` — the user's "indent follows the file").
- **D2 (A) — `body` in JSON unchanged**; internally `subtree` vs `body`.
- **D3 (B) — The file set change ships.** `.txt` tasks no longer listed; gitignored folders listed;
  a symlinked folder walked once. B1 greps `web/frontend/src`, `web/backend`, `nvim/lua`,
  `desktop/src` for reliance on the old set; none expected — if one is found, stop and ask.
- **D4 (B) — The speed bar.** Scan > 1.5× `rg` on the 3,000-file vault: stop before deleting `rg`,
  report, the orchestrator asks the user.
- **D5 (C) — Parser error positions (walkthrough #12) are out of scope**: the parser is moved, not
  changed; error answers byte-identical.
- **D6 (C) — `parent:` through the CLI is the correct answer**; tests that disagree move to it.

## S0 Set-up (orchestrator: suite-runner, then builder)

suite-runner, verbatim, from `/home/kuba/projects/agenda-monorepo`:

1. `git worktree add -b core-refactors-2026-12-06 ../agenda-monorepo-wt-core-1206 vibe && mkdir -p ../agenda-monorepo-wt-core-1206/.baseline`
2. `cd ../agenda-monorepo-wt-core-1206/web/frontend && yarn install --frozen-lockfile --ignore-engines`; `cd ../backend && bun install`
3. `cd ../../core && AGENDA_VAULT_DIR=test-vault cargo test --lib -- --test-threads=1 > ../.baseline/core.txt 2>&1; echo EXIT $? >> ../.baseline/core.txt`; `cargo clippy > ../.baseline/clippy.txt 2>&1`

builder: a generator `core/scripts/gen-bench-vault.py` (if none exists) writing a deterministic
3,000-file / ~23k-task vault (nested folders, tags, properties, dates, `@id`s, links, code fences,
journal days) to a path given as argument — never inside the repo; default
`/tmp/claude-1000/agenda-bench-vault`. And `core/scripts/bench.sh <vault>` timing (release, best of
5): `get`, `get 'tag:x'`, `get 'parent:…'`, `get 'file:…' --include-children`, `search <word>`,
`search-bullets <word>`, `backlinks --path <f>`, `links`, `index` (on a copy). Commit both; run it,
write the numbers under *Baseline*.

Baseline (2026-12-06, release, best of 5, `scripts/gen-bench-vault.py` → 3,000 files, 15,355 top-level tasks, 3,435 `@id`s; `scripts/bench.sh`):

| Command | ms |
|---|---|
| `get` | 179 |
| `get tag:x` | 53 |
| `get parent:5` | 139 |
| `get file:<f> --include-children` | 130 |
| `search alpha` | 41 |
| `search-bullets alpha` | 65 |
| `backlinks --path <f>` | 346 |
| `links` | 114 |
| `index` (fresh copy each run) | 147 |

The generated vault is lighter on wikilinks than the 2026-10-17 review's, so `links`/`backlinks` read
far below its 8 s / 14 s: compare ratios against this table only.

## A1 Contract: writers pinned (contract-writer)

**Goal:** the plan's *Contract* list is a passing scenario test each, on today's code.
**Read:** plan A *Contract*, *Why*; `src/integration_tests.rs` (find which writer each existing
test covers).
1. A table in your report: writer case → existing test or new one.
2. Add the missing ones (set each field, `--body` with/without children, tab-indented files, code
   fence (1ff5e879), lone marker (e5fae655), `change` token edits, `capture` into file / under
   task / under uid, `bullet-set` text / body / both, `bullet-add` positions, `index` single
   targets).
3. One shared tempdir helper module; new tests use it (old ones move in A3).
**Gate:** full core suite green.

## A2 `OutlinedFile` (implementer)

**Goal:** `src/outlined_file.rs` with load / reads / edit verbs / `commit`, pure unit tests from
`from_lines`; `task.rs`'s writers (`set`, `change`, `capture`, subtask insert) go through it;
`TaskFileRef` is gone.
**Read:** plan A whole; D1, D2.
1. Unit tests per verb first (red), then the module.
2. Move task.rs writers one per commit, A1's tests green after each.
**Gate:** full core suite; clippy.

## A3 bullet.rs and index.rs; helpers; docs (implementer)

**Goal:** plan A's *Done when*, all of it.
1. `bullet.rs`, then `index.rs` writers through `OutlinedFile`, one commit each.
2. The ~12 copy helpers → the shared one (mechanical; one commit).
3. GLOSSARY (new entry, *TaskFileRef* replaced), LOG rule.
4. Report the *Done when* greps.
**Gate:** full core suite; clippy; the greps.

## Checkpoint (A, B, C — orchestrator)

1. `diff-reviewer` on the plan's range against `core/AGENTS.md` and the plan's *Done when*.
2. Fixes (inline ≤5 small, else `fixer`); full core suite after.
3. Orchestrator: `git merge vibe` in the worktree if it moved.
4. suite-runner, verbatim, in the worktree, nothing else running:
   `cargo install --path core`; core full suite → `.baseline/cp<X>-core.txt`; `cd web/frontend &&
   DISPLAY=:0 yarn test > ../../.baseline/cp<X>-web-unit.txt 2>&1`; `cd web && DISPLAY=:0
   ./test-e2e --bail > ../.baseline/cp<X>-e2e.txt 2>&1` (each with `; echo EXIT $? >> <file>`);
   then restore both test vaults.
5. Green → merge into `vibe` (see *Branch*), push, tick; the plan file is deleted in the same
   checkpoint (`git rm core/docs/plan-<x>.md`, its `core/.agent/TODO.md` line removed, references
   to it fixed). Red → fixed before anything else; a web failure caused by an answer change is a
   *Questions found* item and a stop.
6. Checkpoint A also: D1's question into *Waiting on you* (`web/frontend/.agent/TODO.md`), with
   the scenario, options and recommendation.

## B1 Contract: scan (contract-writer)

**Goal:** the plan B *Contract*'s new cases as scenarios — `.txt` not listed, gitignored folder
listed, symlinked folder walked once — written as `#[ignore]` tests named `b2_…` (red today), plus
the client grep of D3 in the report. Also pins: `search-bullets` ranking order on a case where
ties matter; `Memory` lists non-`.md` it was handed.
**Gate:** full core suite green (ignored skipped).

## B2 `scan.rs`; grep and bullet_search (implementer)

**Goal:** `src/scan.rs` (`scan(source, prefilter)`, parallel for `Dir`/`Overlay`, each file read
once); `grep.rs` and `bullet_search.rs` read through it; `rg` spawns deleted; B1's ignored tests
pass.
**Read:** plan B whole; D3, D4; S0's *Baseline* numbers.
1. Unit tests for the scan per source adapter (`Dir`, `Overlay`, `Memory`) first.
2. Benchmark the scan path against `rg` **before** deleting `rg` (D4).
3. `Cargo.toml`: `rayon` in, the unused `grep` crate out.
**Gate:** full core suite; clippy; benchmark.

## B3 search, index, links; docs (implementer)

**Goal:** plan B's *Done when*, all of it, including the benchmark after in `.agent/LOG.md`, the LOG
rule about shelling out deleted, GLOSSARY *Vault scan*, README/install mention of `rg`.
**Gate:** full core suite; clippy; greps; benchmark.

## C1 Contract: query (contract-writer)

**Goal:** plan C's *Contract* cases as passing scenarios on today's CLI: `parent:` through the CLI
(and through the test helper — pin the CLI's answer, D6, note the difference in the report),
`file:` with `Not`, a `Union` strategy, a date property against a datetime, include-children /
include-ancestors order (59df8077), a bad query's error answer byte-exact.
**Gate:** full core suite.

## C2 `Query` (implementer)

**Goal:** `Query::prepare(&config, text)?` and `query.tasks(Include{…})?`; strategy = prefilter +
line check + file set, made together; one "date matches datetime"; `grep.rs`/`scan.rs` do not
import `query`.
**Read:** plan C whole; D5, D6.
**Gate:** full core suite; clippy.

## C3 Callers; speed; docs (implementer)

**Goal:** plan C's *Done when*: `cli.rs` `get` / `children` / `filter_by_query` and the 17 test
sites call `Query`; `GrepStrategy::Files` for `file:`/`parent:` (never under-returning on `Not`);
sort after filter, `sortable_value` once per task; benchmark in LOG; GLOSSARY *Grep strategy*.
**Gate:** full core suite; clippy; benchmark.

## Landing (orchestrator; scribe for the edits)

After Checkpoint C (already merged and pushed):
1. `core/.agent/TODO.md`: the *Architecture review 2026-12-05* paragraph says all four candidates
   shipped (2026-12-06); review items #19, #26, #21, #3, #18, #20, #11 removed where still listed.
2. Delete this file and the `#NEXT` line pointing at it; merge into `vibe`, push.
3. Report to the user; ask before deleting branch and worktree.

## Test schedule

| When | Core | Web | Benchmark |
|---|---|---|---|
| S0 | full | — (green at 2026-12-05 Gate 1: e2e 406) | before |
| each step | full | — | B2, B3, C3 |
| Checkpoint | full | unit + full e2e `--bail`, installed core | — |

## If something goes wrong

- A contract case cannot be kept, or a JSON answer would change → stop, *Questions found*, ask.
- D4's speed bar fails → stop before deleting `rg`, ask.
- A regression at a checkpoint → fixed before the next plan starts; the previous checkpoint on
  `vibe` is the usable app meanwhile.
- An agent finds the plan wrong → the plan file (or this one) is updated first, then the code.
- An agent stops half-way → it writes a *State* paragraph under its step; a fresh agent of the same
  kind continues from it.

## Orchestrator's notes

- S0: core 580 passed, 1 ignored; clippy 5 warnings (baseline). Bench vault has fewer wikilinks than the 2026-10-17 review's — compare ratios against *Baseline* only. `parent:5` has no children there (times the query path).
- A1: 45 byte-exact tests in `mod writers_contract`, inline tempdirs (accepted: whole-file expectations read better inline than `test-vault/` folders); helper `TempVault` in `core/src/test_support.rs` — every new tempdir test uses it. Core 625 passed. The childless-indent inconsistency (A1's question) is pinned as is and joins D1's question at Checkpoint A.
- A2: core 633 passed. Accepted: the four task.rs writers moved in one commit (removing `TaskFileRef` makes them compile only together); free `child_indent` stays until bullet.rs moves (A3 removes it); `set_body_like_children`/`insert_child` land in A3. rustfmt edition is 2024 (fixed in *Rules*).
- A3: core 634 passed; *Done when* greps clean. Accepted: the 12 helpers stay as one-line wrappers over `TempVault` (hundreds of call sites use their return type); `write_whole` stays a separate path (whole-file writes, files.rs); `bullet::walk_path` deleted (test-only).
- Checkpoint A: one review nit fixed inline (`replace_line` rebuilds the outline, a1e8f8c7). Plan A deleted; D1 plus A1's childless-indent finding are under *Waiting on you* (web TODO). The user (2026-12-06): push all remotes at each checkpoint and at the end.
- B1: 3 ignored `b2_…` tests in `mod scan_contract` (gitignore case needs `.git/HEAD`); D3 grep: no client relies on the old set. Decided: a file under a symlinked folder takes the name `list_files` gives it (first walked, `link/x.md`), the one name search and the drawer already use — `get`'s id for such a file changes from `real/x.md`; rare, told to the user at the end.
- B3: core 645 passed; every command at or under *Baseline* (backlinks 346→350, noise). Accepted: `scan_every(source)` for whole-vault walkers; `wearers_in`/`first_wearer`/`taken_ids` keep their early-exit parallel walk over `list_files`. Stale TODO items (rg in-process, rg prefilter vs file list, search.rs two loops) removed at Checkpoint B.
- Checkpoint B review: two nits fixed inline (stale `b2_` comment; `search_text` panicked on a regex over the size limit — test first). Accepted: `scan_every` collects every file's lines before work (memory peak, not speed; bench is at or under *Baseline*) — revisit only if a vault's size makes it matter.
- C1: 8 `c1_` tests in `mod query_contract` (core 654). The context-free path (`filter_tasks`/`parse_and_filter`/`evaluate`) answers `parent:` with nothing (and `-parent:` with everything); per D6 the CLI's answer is right — C2/C3 make every path go through `Query` so the context is always there.
- C2: core 661. Interface: `Query::prepare(&config, text)`, `Query::everything(&config)`, `query.tasks(&Include{children, ancestors, body, sort})`, `query.filter(tasks)`. Moved to C3 (accepted): the file-set strategy / `GrepStrategy::Files` (needs `parent:`'s context first); cli and the 17 test sites. C3 keeps the CLI's answer where `tasks()` errs today (cli swallows to `[]` — keep it, the missing-vault item in `core/.agent/TODO.md` changes that separately).
- C3: core 665. Accepted: `Query::explain()` for `query-debug`, whose `strategy` field now shows `Files` for `file:` (clients read only `ast`); only the hand-wired helper sites moved to `Query` — strategy/parser unit tests keep calling the parser directly.

## Edge cases found

## Questions found

- A1: three indent rules, pinned as they are (`writers_contract`). `set --body` writes at task indent + `tabWidth` (4); `capture` under a childless bullet, `bullet-add` and `bullet-set` body/continuation fall back to 2 spaces, not `tabWidth`, and with tab-indented children write 2 spaces, not a tab; `set --body` counts a tab as 2 columns. Feeds D1 (the user's "indent follows the file"): should the childless fallback be `tabWidth` everywhere, 2 everywhere, or the file's own?
- A2: the four writers moved in one commit, not one each (`TaskFileRef` removal means all four must compile together). `rustfmt --edition 2024` is needed (let chains), not 2021. `child_indent` free function stays for bullet.rs (A3 moves it); `OutlinedFile::child_indent` is the method. `set_body_like_children` and `insert_child` are A3's verbs.
- A3: the ~12 scenario copy helpers stayed as one-line wrappers over `TempVault::from_scenario` / `from_whole_scenario` / `into_parts` (their `(dir, config)` return shape has hundreds of call sites); one implementation, not one function. `write_whole` (`index_vault` in index.rs, files.rs) is a separate door from `write_file` and stays outside `OutlinedFile`. `bullet::walk_path` (pub, test-only users) was deleted; tests use `outline().walk`. `compute_parent` now takes `&OutlinedFile` (pub(crate)); `parse_task_body` is test-only. `ChildPosition` moved to outlined_file.rs and is re-exported from bullet.
- B1: D3 client grep (`web/frontend/src`, `web/backend`, `nvim/lua`, `desktop/src`): no client relies on `.txt` tasks, gitignored folders or symlinks (only unrelated `.gitignore`/`.txt` mentions in the drawer's dotfile copy, new-entry naming and a desktop sidebar test). Today `rg` only honours `.gitignore` inside a git repo, so the gitignore case needs a `.git` entry to be red; a symlinked folder is today listed by `get` under its real path, after B2 under the first-walked name (`link/x.md`, C5 order) — an id changes for such vaults. `search-bullets` ties and `Memory` non-`.md` were already green and are pinned (`scan_contract`).
- B2: `scan(source, prefilter) -> Vec<ScannedFile>` (not an iterator: parallel collect, `list_files` order), `ScannedFile { file, lines }` with `matching_lines(&Regex)`, `code_mask()`, `outline()` computed on demand. `get` and `search-bullets` read through it; `rg` spawns and the `grep` crate gone (`rayon` was already in). Core 644 passed, 1 ignored (the pre-existing bench). The scan is faster than `rg` everywhere (D4 not triggered). Old vs new, ms, best of 5, same session: get 179/145, tag:x 53/41, parent:5 141/104, file+children 127/95, search 41/41, search-bullets 63/41, backlinks 345/334, links 112/114, index 145/146. `search-bullets` prefilter is `(?i)` regex of the longest word (was `rg -i -F`): simple case folding, same as before for practical text. `search.rs`, `index.rs`, `links.rs` untouched (B3).
- C1: `parent:` through the CLI handler resolves the id (`QueryContext`); through `evaluate`/`filter_tasks`/`parse_and_filter` (no context) it matches nothing, so `-parent:1` matches every task there. Both pinned (`mod query_contract`, `c1_` tests); C2 must make the helper path the CLI's. Include-children/ancestors order was already pinned (`include_ancestors`, `include-ancestors-order`), so `c1_include_children_and_ancestors…` only adds the combined children+ancestors shape. Without `--sort`, `get` answers in default sort order (a `scheduled` datetime sorts before a date-only value), not file order.
- C2: `Query::prepare(&config, text) -> Result<Query, QueryError>`, `Query::everything(&config)`, `query.tasks(&Include { children, ancestors, body, sort }) -> Result<Vec<Task>, String>` (read, context, filter, sort-after-filter, trees, ancestors), `query.filter(Vec<Task>)` for a caller holding a set. Pattern and line check are made together by `GrepStrategy::lines(&states) -> grep::TaskLines { pattern, check }`; grep.rs no longer imports `query` (it runs a `TaskLines`); the pattern builders and strategy tests moved into query.rs; "date matches datetime" is `PropertyValue::{matches, pattern}`. The `file set` half of the strategy and `GrepStrategy::Files` are left to C3 (`parent:` needs the context before the files are known). cli.rs and the 17 test sites are untouched (C3); `get`'s old swallow-errors-to-empty stays in cli until then (`Query::tasks` returns the error). Core 661 passed, 1 ignored; clippy 4 warnings (baseline 5, none in touched code).
- C3: core 665 passed, 1 ignored; clippy 4 (baseline). `get`/`children`/`query-debug` call `Query` (`explain()` added); the helper test sites (uid, parent, week, end-to-end) call `Query`; the remaining `parse_query`/`analyze_query` uses are strategy and parser tests. `GrepStrategy::Files` for `file:` and resolved `parent:` (`Files` beside another alternative = `All`; `-file:` stays `All`; file names intersect `list_files`). `query-debug`'s `strategy` shows `Files` for `file:` (clients read only `ast`; API.md describes it generically). Bench (Baseline -> now, ms): get 179->145, tag:x 53->40, parent 139->25, file+children 130->14, search 41->34, search-bullets 65->40, backlinks 346->346, links 114->104, index 147->137. `plan-query-pipeline.md` is left for Checkpoint C to delete.
