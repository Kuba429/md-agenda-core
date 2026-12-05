# Core review walkthrough — 2026-11-29

The 2026-10-17 refactor and performance review (`core/.agent/TODO.md` → *Refactor and performance
review*, groups A and B), checked against the code on 2026-12-02 and grouped so it can be agreed in
one sitting. Of the 33 items, C9, C10 and the batch A items landed earlier; **27 are left, and all
27 still stand**. None closed in full since October; three lost a part (below). One related item
outside A/B closed. Numbers are the review's (release build, 3,000 files / 23k tasks, a noisy
4-core machine); line numbers below are today's.

## What changed since the review

| item | what happened | commit |
|---|---|---|
| *a non-bullet line with a state tag is listed as a task* (AI Suggestions; the review's `#TODOLIST` note was folded into it) | **Closed.** The grep pattern is now "marker, whitespace, a configured state word, then whitespace or the end" (`grep.rs` `states_pattern`), so prose with `#TODO`, a heading and `- TODOLIST` no longer match; code lines are dropped after the match. Deleted from the TODO. | 9c5d469d (state-keyword ship) |
| 11 · grep pattern and line check in two modules; patterns unescaped | **Part closed:** every builder escapes now, and the tag pattern no longer ORs every state. The split (`query.rs:641` `strategy_regex` vs `grep.rs:117` `line_check_for`) stands, and S5 shows why it costs: 89abb78 had to change the `rg` pattern and `line::lead_word` in step to read `-  TODO x` as a task. A third reader that forgets one half lists one set of tasks on disk and another in an overlay. | 9c5d469d, 89abb78 |
| 21 · search in-process | **Part closed:** "a non-UTF-8 file vanishes from tag queries" — `read_string` decodes lossily now (C7). The rest stands. | C7 |
| 5 · `backlinks` resolves every bullet | **Smaller:** a task bullet's tree reads its file once (`OutlinedFile`), not once per child. Every bullet in the vault is still resolved before `refers` is asked (`links.rs:218`). | batch A |
| 15 · `tabWidth` is not the width of a tab | **Reshaped:** the tab-as-2 count is now a named, documented constant (`line.rs:18`, "`tab_width` is a different thing"). The key's name still says the wrong thing; the decision is unchanged. | — |

89abb78 (S5) touches nothing else here: it widens what reads as a task (`-  TODO x`, `-\tTODO x`), does
not reopen the prose-line bug, and both halves now trim the same Unicode whitespace.

## Group 1 — tasks that vanish or answers that lie (5 open)

**What you would see:** a task disappears from every view after a state change; an empty agenda
instead of an error when the vault path is wrong or `rg` is missing; notes in a gitignored folder
missing from views but present in the file drawer; an edit that answers "task updated" and changed
nothing; every task in `2026-10-17 10:00.md` missing.

| # | item | effort | cheap model? |
|---|---|---|---|
| 1 | `change --state BOGUS` writes `- BOGUS title`; `get` stops listing it (`task.rs:846`, no `is_valid_state`; `capture` checks at :867) | low | **yes** — one check + a scenario |
| 2 | missing vault / failing `rg` answers `[]`, exit 0 (`cli.rs:678–680` falls back and `unwrap_or_default`s; `grep.rs:210` ignores `rg`'s status) | low, **API change**: `get` answers `{"code":500,…}` on failure | yes, but check nvim `Fetch.api` and the web's `code` handling first |
| 3 | `rg` honours `.gitignore`/`.rgignore`/`RIPGREP_CONFIG_PATH` and reads non-`.md` files (`grep.rs:210`, `bullet_search.rs:172`); the file list does not | low (short term: `--no-ignore --no-config -g '*.md'`) | **yes** |
| 13 | `set --property bogus` is skipped silently, 200 (`cli.rs:477` `PROP_ARG_RE`, a second property grammar) | low, **API**: refuses what is accepted | yes |
| 22 | a `:` in a filename: `task_filename_get` splits on the first `:` (`task.rs:416`); `rg` output is split the same way (`grep.rs` `group_matches_by_file`). `bullet.rs:98` and `index.rs:356` already `rsplit_once` | medium | no — touches every address reader |

**Cost:** 1, 3, 13 are an hour each with a scenario under `test-vault/`. 2 and 13 refuse something
accepted today, so both clients must show the refusal. 22 is a session; it is cheapest done with
`TaskAddress::parse` at the CLI edge (and the `VaultPath` the item names).

**Recommendation:** do 1, 3 and 13 now as one sonnet batch. Do 2 next, with a grep of both
clients' error handling in the brief. Do 22 together with group 3's handler work (23/24), since both
move parsing to the CLI edge.

## Group 2 — speed (10 open)

**What you would see:** on a 3,000-file vault the references pane and a file rename take 7–20 s;
`backlinks --uid` with no hits 6.7 s (17.5 s on 23k tasks) — the worst number measured, and both
clients' references panes call it. A single file of 4,000 tasks takes 0.9 s (`--include-body` 3.2 s).
On small vaults (hundreds of files) none of this is visible.

| # | item | effort | expected | cheap model? |
|---|---|---|---|---|
| 4 | `links`/`backlinks --path`/`file-references`/`file-move` quadratic (`links.rs:102` `exists`, `:441` `resolve_wikilink` scan the file list per link) | low | 8–20 s → ~0.2 s | **yes** — the fix is spelled out (a set + a name map sorted `(len, str)`) |
| 5 | `backlinks` resolves every bullet before asking `refers` (`links.rs:203–218`) | low | 6.7 s → ~0.1 s | yes, with a benchmark in the brief |
| 8 | `file-references` walks the vault three times (`links.rs:262`) | low, after 4 and 5 | — | yes |
| 9 | `get` sorts the grep superset before filtering; `sortable_value` (`task.rs:600`) allocates per compare | low | 25–60 ms | yes |
| 6 | `get` builds a `Value` before writing (`cli.rs` `json!(tasks)`) | low | ~110 ms of 334 on a 4 MB answer (estimate) | yes |
| 14 | `file_move` re-reads changed files to describe them (`file_move.rs:231`) | low | small | yes |
| 17 | `code_lines` quadratic on unclosed fences (`code_block.rs:26`) | low | pathological files only | yes |
| 19 | one outline per file, built once (rest of it: `task_at`, `child_indent`, `subtask_insert_index`, `task_get_direct_children`, `bullet.rs` still call `Outline::of`; `TaskFileRef` and `OutlinedFile` are two wrappers) | high | 874 ms → tens | no |
| 20 | one `Query` type owns `get`'s pipeline (wired by hand in `cli.rs:658–688`, and again in the tests — 17 call sites outside `query.rs`; `file:`/`parent:` load the whole vault) | medium | per-file view 132 → 15 ms | no |
| 21 | search in-process instead of `rg`; read each file once | medium | removes `rg` from PATH, the overlay special case, and item 3 for good | no |

**Cost:** 4+5+8 is one session and the largest user-visible win. 19/20/21 are each a session or
more and redraw module lines; 21 also retires a LOG rule ("anything that shells out must handle
the overlay").

**Recommendation:** 4, 5, 8 as one sonnet batch, measured before and after on a generated
3,000-file vault. 9, 6, 14, 17 as fillers in a later batch, or drop 6 and 17 (smallest gain). Of the
big three, **21 first** (it closes item 3 properly and simplifies 11), then 20, then 19 — strongest
model, one per batch.

## Group 3 — hygiene and two small decisions (12 open)

**What you would see:** nothing today, except 25 (a vague "Cannot read l.md" where the cause is a
permission) and two choices below. The cost of leaving them is that every change in `cli.rs` and
`task.rs` is slower to make and review.

| # | item | effort | cheap model? |
|---|---|---|---|
| 10 | all modules `pub`, so ~15 dead items and the unused `grep = "0.3.2"` crate go unreported (`lib.rs`; keep `TaskRepository`) | low | **yes** — do first, it shrinks the rest |
| 11 | pattern and line check chosen in two modules (rest of it, see above) | low | yes |
| 12 | query error positions are token indices (`query.rs:251…`); fold `is_known_prefix`/`prefix_token` | low | yes |
| 16 | small copies and pass-throughs (`Date` builds the full config, `to_gnu_expression` never `None`, `cli.rs:813` clone, `is_overlaid` clones a file, `IdSequence` max twice, `MarkdownTaskRepository::new(config.clone())`) | low | yes |
| 18 | `search.rs`'s two scan loops | low | yes |
| 25 | `file-get` swallows why a file cannot be read | low | yes |
| 27 | `defaultFile` read by nothing since `add` went (no client reads it either) | low | yes, once decided |
| 23 | ~25 handlers build their own refusal JSON; `search-bullets` says 500 (`cli.rs:895`) where the rest say 400 | medium | no |
| 24 | a command's flags, handler and "does it write" in four places (`output_for` `cli.rs:1083`, `command_writes` :357, `command_writes_lines` :378, the binary early return) | medium | no |
| 26 | split `task.rs` (1,609 lines); `repository.rs` the deep read module | high | no |
| 7 | **decision:** tree nodes carry `body` without `--include-body`; `API.md` says `""` | low | yes, once decided |
| 15 | **decision:** `tabWidth` is the body indent step, not a tab's width | low | yes, once decided |

**Decisions:**
- **7.** (a) Honour the flag in trees — smaller, faster answers; a client that shows a child's body
  without asking for bodies would lose it. (b) Change `API.md` to say trees carry bodies.
  Recommend (a) after a grep of both clients for a child's `body`.
- **15.** (a) Rename the key (`bodyIndent`), reading `tabWidth` as an alias so existing configs
  keep loading (C3 refuses unknown keys). (b) Make it the tab width — changes body indentation in
  vaults that set it. (c) Leave the name, document it in `API.md`. Recommend (c): nothing visible
  changes and `line.rs` already says it.
- **27.** (a) Stop answering it and read it tolerated-and-ignored. (b) Leave it. Recommend (a).

**Recommendation:** 10 first, then 11/12/16/18/25 as one sonnet batch. 23 and 24 together, with
22, as one strongest-model session. 26 last, after 19 — it splits along the outline that 19 builds.

## Suggested order

1. Sonnet batch: 1, 3, 13 (group 1) and 10.
2. Sonnet batch with a benchmark: 4, 5, 8.
3. 2 with a client check; 7, 15, 27 once decided.
4. Sonnet filler batch: 11, 12, 16, 18, 25, 9, 14 (6 and 17 optional).
5. Strongest model, one per batch: 21 → 20 → 22+23+24 → 19 → 26.
