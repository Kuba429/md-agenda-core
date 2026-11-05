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

- #IN_PROGRESS the state is a keyword after the bullet marker: `* TODO title`, no hashtag @effort(high) @priority(B)
    - **Branch `state-keyword`** (off `vibe`, pushed to `origin` and `cloud`). Built there, merged
      into `vibe` only when the user says ship; until then `vibe` keeps the hashtag format and
      this checklist is updated on `vibe` after each step, so the state of the work reads here.
      Resume: `git switch state-keyword && git merge vibe`.
    - Progress:
        - [x] converter, on `vibe` (it must run while the installed core still reads hashtags)
        - [x] core: parser, writers, grep pattern, unit tests (`9c5d469d`) — `line::lead_word`/
          `state_slot`, `task::state_of` (was `state_tag`); the rg pattern is
          `^[^\S\n]*[-*+] (STATES)(\s|$)`; a tag query's pattern is the tags alone; `links`
          no longer filters states out of tags
        - [x] core: `test-vault` fixtures converted by the converter, all checks passed; 547 tests
          green (`9c5d469d`)
        - [x] core: `API.md`, `README.md`, `AGENTS.md`, `.agent/GLOSSARY.md` (`bb91e3f9`)
        - [x] web: frontend grammar (`task/grammar.ts` `leadWord`/`writtenState`/`stateOnLine`),
          readers and writers, backend capture; unit 1691, component 841, backend 80, e2e 342
          green against the branch build (2026-11-05)
        - [x] nvim: `taskline.lua`, highlight, README; smoke 108 green against the branch build
        - [ ] ship (next, the user): convert the real vault, then from the repo root:
          `git switch state-keyword && git merge vibe`, `git switch vibe && git merge state-keyword`,
          `cargo install --path core`, restart the servers, `./push-upstream.sh`
        - Open after ship: the outline's `bulletMarker` takes several spaces after the marker and
          core one (`-  TODO x` is a task to the web, prose to core); the export dialog's
          Markdown/Plain text switch no longer changes anything (only the state differed); the
          `.agent/TODO.md` files are written `- #TODO …` themselves
    - Decided 2026-11-04: S1 a non-bullet task (heading, prose) is bulletized, `## #TODO H` as
      `- TODO H`, the heading level dropped; S2 a plain bullet opening with a state word is
      escaped, `* \TODO list`; S3 a second state hashtag stays an ordinary tag. Tasks in a table
      row or blockquote are reported by the converter for the user, never rewritten.
    - Asked 2026-11-03. One cut across core, web and nvim — no dual reading, or a vault half
      converted reads two ways. Rule: after indent and `-`/`*`/`+` and a space, the first word,
      exactly a configured state, then a space or the line's end. Case-sensitive.
    - **Converter**: `scripts/convert-state-keyword.py SRC OUT` copies the vault, rewrites only the
      copy, and refuses to pass unless (1) the old installed core's `get` sees exactly the tasks the
      script reads, (2) every task reads back unchanged in the new format, (3) every other line is
      byte-identical. Clean on every `test-vault/` case. Run it before core changes, while the
      installed binary still reads the old format. Covers `.agenda/templates` too.
    - **Core**: `task.rs` — `state_tag`, `tags_populate`, `from_string` (title drops the keyword),
      `line_with_state` (swap the keyword, or insert it after the marker), `task_line_render`.
      `grep.rs` — the rg candidate pattern becomes `^\s*[-*+] (STATES)( |$)`; `line_has_any_state`
      and the tag strategies' union (tag OR state) stop sharing one `#` pattern. `links.rs:427`
      stops filtering states out of tags. `has_state` callers (`index`, `bullet`, `bullet_search`)
      follow. Today `get` counts a non-bullet line (heading, prose) as a task and a state inside
      inline code as one too (the prefilter never re-checks code spans) — both end with the cut.
      58 `test-vault` files, unit tests in `task.rs`/`grep.rs`/`line.rs`, `API.md`, `README.md`.
    - **Web**: `src/task/line.ts` (`stateLead`, `parseTaskLine`, `renderTaskLine`,
      `lineWithoutState`, `stateTagOf`), `task/line-parts.ts`, `task/grammar.ts`,
      `utils/inline-markdown.ts`, `utils/outline-diff.ts`, `utils/filter.ts`,
      `utils/markdown-format.ts`, `outline/{editable-line,drop,bullet-link,crumb,body-actions,bullet-trail}.ts`,
      `EditableBulletItem.vue`/`EditableBulletList.vue`; backend `index.ts:587` capture writes
      `#TODO`; 21 test files.
    - **Nvim**: `taskline.lua` (parse, state swap at :140, capture at :264), `view.lua:49`, syntax.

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

- #TODO suspicions left by the `line.rs` review (2026-10-29) @effort(low) @priority(C)
    - `search_bullet_links` (`search.rs:17`, behind `file-references`) reads `[[id:…]]` with its
      own regex, inline code included, while `backlinks` reads links through `line::links`,
      which skips code: the two disagree on ``use `[[id:7]]` ``. Kept literal on purpose so
      far (`one_pass_finds_what_a_search_per_id_does` pins it to `search_text`): decide
      whether a quoted link is a reference before deleting a bullet.
    - `dedent_lines` with tabs and spaces mixed in one body can still flatten nesting:
      `   z` / `\t\tx` / `     y` dedents by 3, the overshooting tab stays (`\tx`, 2 columns)
      and `y` lands at 2 too, a sibling of `x`. Rare; a fix is a rule (round up? re-indent?).
    - `line.rs` has two indent alphabets: `indent`/`strip_indent` count space and tab,
      `split_indent`/`is_bullet`/`bullet_text`/`is_heading` trim any Unicode whitespace. A
      bullet indented with a no-break space is a bullet at 0 columns: `body_end` and
      `compute_parent` read it top-level, `set` keeps its indent. Pick one alphabet.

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
    - 2026-10-17 review: the same path lists `- note #TODOLIST` with `state: ""`
      (`line_has_any_state`, `grep.rs:127`, is a substring match). The task-line test is written
      three times (`index.rs:180`, `task_at`, `scan_direct_child_lines:637`) — one
      `is_task_line(config, line, in_code)` applied to every candidate retires `LineCheck::TaskLine`.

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

### Refactor and performance review — 2026-10-17

**Not agreed yet** (the user, 2026-10-30): walk it through with context first, in groups.
C9 and the batch A items landed (2026-10-30, merged in batch C); **C10 is ready** (web Planned 39; chunk 39a of `web/frontend/docs/handoff-2026-11-03-batch.md`); the rest waits on that walkthrough.


Three read-only reviews (task/grep/repository/search · cli/query/config/date · source/index/
bullet*/links/file*/fs_utils/code_block), merged and de-duplicated. Timings are release builds on
generated vaults (3,000 files / 23k tasks), a noisy 4-core machine — trust ratios over absolutes.
**Measured fine, leave alone:** start-up and config load 2 ms, a literal `date` 4 ms. Bugs marked
✓ were reproduced again in the main session; the rest come from a reviewer's reproduction.

#### A · low effort

- #TODO `change --state` takes a state that is not one, and the task disappears ✓ @effort(low) @priority(A)
    - `task_change` (`task.rs`, one load and one write since batch A) never checks; `set` and
      `capture` do. `change --state BOGUS` writes `#BOGUS`, answers 200, and `get` stops listing
      the task.
    - Refuse with `config.is_valid_state` at the top of `task_change`, beside `tags.check`.
      Scenario under `test-vault/`. Left out of batch A on purpose: it refuses what is accepted
      today, and this group waits on the walkthrough.
- #TODO A missing vault, or a failing grep, answers an empty agenda ✓ @effort(low) @priority(A)
    - `AGENDA_VAULT_DIR=/nonexistent get` answers `[]`, exit 0. `config.rs:85` never checks the
      vault exists; `cli.rs:688` retries through the same grep and `unwrap_or_default()`s;
      `grep.rs:198` ignores `rg`'s exit status (2 = error, partial output), and a missing `rg` is
      `[]` too. LOG: "a config that cannot be read is an error, not a silent fallback".
    - Refuse a `Dir` vault that is not a directory; `rg` exit 2 / spawn failure → `Err` with
      stderr; drop the fallback; answer `{"code":500,…}`. **API:** `get` answers an object on
      failure — both clients must accept it (web reads `code`; check nvim's `Fetch.api`, which
      already does).
- #TODO The `rg` prefilter and the file list disagree on what the vault is @effort(low) @priority(A)
    - `grep.rs:198` and `bullet_search.rs:178` run `rg … .`: it honours `.gitignore`/`.ignore`/
      `.rgignore` and `RIPGREP_CONFIG_PATH`, and searches non-`.md` files. `source.rs:294`
      lists every `.md` not under a dot-dir. A note in a gitignored folder vanishes from `get`
      and `search-bullets` while `files`, `links`, `index` see it; a `#TODO` bullet in
      `stray.txt` is listed as a task. LOG: a prefilter "must never under-return".
    - Short term `--no-ignore --no-config -g '*.md'`; for good, see *search in-process* (B).
- #TODO `links`, `backlinks --path`, `file-references`, `file-move`/`dir-move` are quadratic @effort(low) @priority(A)
    - `links.rs:114` `Lookup::exists` and `:563` `resolve_wikilink` scan the whole file list per
      link (up to four scans per wikilink); `file_move.rs:189,196` resolves each link twice.
      3,000 files: `links` 8.1 s (0.66 s at 750), `backlinks --path` 14.5 s, `file-references`
      19.8 s, `file-move --dry-run` 11.3 s. The floor (read every file + fences) is 85 ms.
    - `Lookup` builds once: a `HashSet` of files, a name → paths map pre-sorted by `(len, str)`
      (keeps the shortest-match tie-break), moves as a map + set. Expected ~0.2 s each.
- #TODO `backlinks` resolves every bullet in the vault before asking whether it links @effort(low) @priority(A)
    - `links.rs:231` `referring_bullets` calls `bullet::resolve` (≈10 whole-file passes, a disk
      re-read per child task) on every bullet, then `refers`. `backlinks --uid` with no hits:
      6.7 s on 3,000 files, 17.5 s on 23k tasks — the worst number any reviewer measured, and
      the nvim/web references panes call it.
    - Split `bullet_own_text(lines, code, index)` out of `split_text_and_body`, test `refers` on
      it, resolve and `trail_of` only the hits; skip a file early for `--path`. Expected ~0.1 s.
- #TODO Serialise `get`'s tasks straight to the writer instead of `json!(tasks)` first @effort(low) @priority(C)
    - The buffered writer shipped in batch A (bytes identical). The `Value` built first is
      ~110 ms of 334 on a 4 MB answer (a reviewer's estimate, not measured separately).
- #TODO Do tree nodes carry `body` without `--include-body`? @effort(low) @priority(C) @blocks(decision)
    - `--include-children` and `--include-ancestors` nodes carry it (the tree is built with
      bodies); `API.md` says `body` is `""` without the flag. Left from the include-ancestors
      item (batch A fixed its order and the subtree it dropped).
- #TODO `file-references` walks the vault three times and builds the whole graph @effort(low) @priority(B)
    - `links.rs:276` runs `backlinks`, `vault_links` (all ~135k links, 10.7 MB, filtered to one
      `to`) and `search_bullet_links`. One pass per file after the two link items above.
- #TODO `get` sorts before it filters, and allocates per comparison @effort(low) @priority(C)
    - `cli.rs:693` sorts the grep superset; `sortable_value` (`task.rs:764`) formats on every
      compare — 25–60 ms on 10–20k tasks with an empty answer. Filter first (stable sort, same
      order); `sort_by_cached_key`.
- #TODO Modules are all `pub`, so the compiler cannot report dead code @effort(low) @priority(C)
    - `lib.rs`: only `main.rs` uses the library. `pub(crate)` everything but `cli` and
      `#[cfg(test)] mod integration_tests` → 15 dead items, among them `state_next/prev/step`,
      `evaluate`/`filter_tasks`/`parse_and_filter` (tests only), `tasks_get`, `tasks_ids_get`,
      `tasks_group_by_filename`, `flatten_and_collect`, `TaskAddress::id`,
      `index.rs` `changed`/`address`, `task_get_by_id` (an alias of `resolve_task_tree` that
      answers a fake empty `Task` for a bad address), `files_list` (pass-through), and the unused
      `grep = "0.3.2"` crate.
    - **Keep `TaskRepository`** — LOG (Deep modules) keeps it for a non-Markdown backend; mark it
      `#[allow(dead_code)]` with a pointer to that line.
- #TODO The grep pattern and its line check are chosen in two modules; patterns are unescaped @effort(low) @priority(C)
    - `query.rs:641` `strategy_regex` vs `grep.rs:111` `line_check_for` — grep.rs's own comment
      calls them "two halves of one answer". `pattern_get*` don't `regex::escape`; a stray
      character is an `rg` exit 2 (silently `[]`) on disk but an `Err` on an overlay. The tag
      pattern ORs every state, so a `tag:` query reads every file with a task.
    - `grep::grep_pattern(strategy, states)`, private escaped builders, tag pattern `#tag(|…)`.
      Also breaks the `query` ↔ `repository` import cycle with *one `Query` type* (B).
- #TODO Query error positions are token indices, not characters @effort(low) @priority(C)
    - `query.rs:251…370`: `state:TODO OR` says "position 3". Tokens carry their char start; fold
      `is_known_prefix`/`prefix_token` and the duplicated `-prefix:` branches.
- #TODO An unreadable `--property` is dropped without a word @effort(low) @priority(C)
    - `cli.rs:488` `PROP_ARG_RE` is a second property grammar; `set --property bogus` answers 200
      "task updated" having changed nothing. `parse_property_arg` in `task.rs`, refusing with 400.
      **API:** something accepted today is refused.
- #TODO `file_move` re-reads every changed file to describe its edits @effort(low) @priority(C)
    - `file_move.rs:230` `described`; record the `LinkEdit` in `plan`, and skip lines with neither
      `[[` nor `](` before the regexes.
- #TODO `tabWidth` is not the width of a tab @effort(low) @priority(C) @blocks(decision: name or meaning)
    - `config.tab_width` (4) is the body indent step (`task.rs:906`); `compute_line_indent` counts
      a tab as 2 (`:282`, its own TODO). nvim was just aligned to 2. Rename the key, or make it
      the tab width — a config change the user should pick.
- #TODO Small copies and pass-throughs @effort(low) @priority(D)
    - `Date` builds the full config (`cli.rs:1097`) though it touches no vault — run it first;
      `to_gnu_expression` returns an `Option` never `None`; `cli.rs:842` tag `Vec` clone;
      `is_overlaid`/`held` clone whole files to test membership (`contains_key`); `overlay_key`
      allocates per read; `IdSequence::resuming`/`high_water` compute one max twice;
      `MarkdownTaskRepository::new(config.clone())` deep-copies an `--input` vault.
- #TODO `code_lines` is quadratic on unclosed fences @effort(low) @priority(D)
    - `code_block.rs:24` scans to EOF from every opening fence nobody closes. Remember "nothing
      closes this marker after i". Pathological files only.
- #TODO `search.rs`'s two scan loops @effort(low) @priority(D)
    - `search_text`/`search_bullet_links` share list → read → `code_lines` → prose lines; one
      `prose_lines()`; `TextMatch` carries a `TaskAddress` so `links.rs` stops prefix-matching.

#### B · medium effort and up

- #TODO One outline per file, built once — the task tree and the bullet tree @effort(high) @priority(B)
    - Every task re-scans its file: `compute_parent` walks back with `code_lines(whole file)`,
      bodies scan fences twice more, `resolve_task_tree` re-reads the file **from disk per node**,
      `tasks_resolve_trees` builds a tree for every match then drops the non-roots. One file:
      500 tasks 64 ms → 4,000 tasks 874 ms (`--include-body` 3.2 s); `--include-children` 718 ms vs
      `get` 167 ms (ten default web views send it). The bullet side scans fences 8× per resolve
      (`bullet.rs`), `bullet_search.rs` has its own stack walk, `trail_of` is O(depth²·n).
    - `outline.rs`: one forward pass with an ancestor stack → fence mask, indent, parent, siblings,
      subtree end, own text, body, uid; `nodes/children/parent/path/walk/trail/own_text/body`.
      Tasks and bullets read it; a per-call `HashMap<file, Outline>`; `TaskFileRef` becomes the
      write wrapper; `TrailStep`/`without_id` move in.
    - Done in batch A (2026-10-30): the rules (C9, `outline.rs`), the quick win (matches under a
      match skipped; `OutlinedFile`/`OutlinedFiles` read each file once per answer; the listing
      builds one outline per file) — numbers in LOG. Left: single questions (`task_at`,
      `child_indent`, `subtask_insert_index`, `task_get_direct_children`, `bullet.rs`) still
      call `Outline::of` themselves, `TaskFileRef` and `OutlinedFile` are two file wrappers, and
      `search-bullets`/`backlinks` keep their own per-file loops.
- #TODO One `Query` type owns `get`'s pipeline @effort(medium) @priority(B)
    - Parse → analyse → load → context → filter is wired by hand in `cli.rs:667` and `:508`, and
      five more times in `integration_tests.rs` (some skip `QueryContext`, so `parent:` differs
      there). `filter_tasks_in` clones every survivor; `title:` lowercases per task; `file:` and
      `parent:` always load the whole vault (`parent:` 255 ms vs 167 for plain `get`; the web's
      per-file view 132 ms vs 15 ms when only that file is read).
    - `Query::prepare(config, input)` → `strategy()`, `retain(&mut Vec<Task>)`, matchers compiled
      once; one `tasks_query` used by `get`, `children` and the tests; `GrepStrategy::Files` for
      `file:`/`parent:` (narrowing must never under-return; `Not(file:)` stays `All`).
- #TODO Search in-process instead of spawning `rg`; read each file once @effort(medium) @priority(B)
    - Three source paths in `grep.rs:185` (memory regex, `rg`, `rg` minus overlay plus memory),
      then every hit file read again by `read_string` and again by `repository::parse`. A
      non-UTF-8 file passes state queries but vanishes from tag queries (`read_to_string`).
    - rayon over `list_files()`, `read_lines` once, a whole-content `is_match` to skip a file,
      the outline built from the same lines. One way in for all sources (retires LOG's "anything
      that shells out must handle the overlay"), no `rg` on PATH, the `.md` boundary kept. The
      in-memory path already answers in 19 ms vs `rg`'s 14 — measure on 2,000 files first.
- #TODO `path:line` is parsed apart below `TaskAddress`; a `:` in a filename breaks everything @effort(medium) @priority(B)
    - `task_filename_get`/`task_line_get` (`task.rs:516`) split on the **first** `:` — a file
      named `2026-10-17 10:00.md` gives `get` `[]` and `task` `null`. `repository.rs:67` formats an
      id that `compute_parent`/`parse_task_body` parse again; `query.rs:479` `file:`, `links.rs`
      prefix-matches, `task_capture` guesses address-or-file by `contains(':')`; `index.rs:301`,
      `bullet.rs:117` split addresses their own way.
    - `TaskAddress::parse` (`rsplit_once` + a numeric line) once at the CLI edge; internals take
      `&TaskAddress`; `Task.id` formed on output. Path cleaning is written five ways too
      (`overlay_key`, `inside_vault`, `file_move::clean`, `links::normalize`,
      `resolve_vault_path`; `Overlay::new` refuses `./a.md`, `file_move` cleans it) — a validated
      `VaultPath` beside it.
- #TODO Handlers build their own refusal JSON @effort(medium) @priority(C)
    - ~25 copies of `Ok → {"code":200}` / `Err → {"code":400}` (`cli.rs:551-1273`);
      `with_changed_files` reads `answer["code"]` back out of JSON; `search-bullets` says 500 where
      the rest say 400. `Refusal { code, error }`, handlers return `Result<Value, Refusal>`, `?`.
- #TODO A command's flags, handler and "does it write" live in four places @effort(medium) @priority(C)
    - `output_for` (`cli.rs:1110`, ~190 lines of destructuring), `command_writes`,
      `command_writes_lines`, the `FilePut` check, the binary early-return + `unreachable!`.
      `Commands::Set(SetArgs)`-style `clap::Args` structs and a `Command` trait (`writes()`,
      `run()`). Keep every attribute (`allow_hyphen_values`, LOG's deliberate absences);
      `cli_hyphen_values` pins them; smoke the release binary (duplicate short flags only panic
      in debug).
- #TODO `file-get` swallows why a file cannot be read @effort(low) @priority(C)
    - `read_string` answers `None` for a missing file and a permission error alike ("Cannot read
      l.md"). Carry the reason. (Non-UTF-8 now reads lossily, C7.)
- #TODO Split `task.rs`; make `repository.rs` the deep read module @effort(high) @priority(C)
    - 1,690 lines, four jobs (outline, trees, sort, write commands; the line grammar left for
      `line.rs`, 2026-10-29); reads spread
      over `cli.rs:667`, `task_at`, `task_parent_get`, `task_get_direct_children`.
      `MarkdownTaskRepository<'a>` borrowing the config with `tasks(strategy, Include)`, `task`,
      `task_by_uid`, `children`, `parent` over the outline. After the outline, in-process search and `TaskAddress` items.
- #TODO `defaultFile` is read by nothing since `add` went (C8) @effort(low) @priority(D)
    - `config` still answers it and a vault config may set it; core refuses an unknown key
      (C3), so dropping it breaks configs that name it. Drop it with a tolerated-and-ignored
      read, or leave it.

## Decisions — answered

| | decision |
|---|---|
| **C1** | **A file normalises on write** — LF endings, a trailing newline, `U+FFFD` for undecodable bytes — and that is a written guarantee (see the module doc on `fs_utils`), not an accident. What matters is guaranteed: the number of lines and their order never change, so a line is never lost. Byte-exact round-tripping would mean giving up `Vec<String>`, which every module is written against. |
| **D2** | **A capture into a never-indexed vault mints nothing.** `mint_id` answers `None` for a vault with no ids, so `capture` and `add` write a plain task line; once a vault has been indexed even once, every task made afterwards is born with an id. Chosen over minting always because indexing rewrites every file and is offered behind a confirmation for that reason — creating a task must not be what quietly starts writing identities into notes whose owner never asked. The cost is named: the check reads every task line on each capture, on a path the user triggers by hand. |
| **C3** | **A vault's own settings live in `.agenda/config.json`**, every key optional, refusing an unknown key rather than ignoring it (2026-09-13). Chosen over flags because the CLI is spawned per HTTP request — flags would have put the vocabulary in the web backend rather than in the vault — and because the clients are already shaped for a file. `agenda-core config` answers what a run is actually using. |
| **C4** | **`change` and `set` stay two edits.** `change` edits the line in place and keeps the author's ordering; `set` re-renders it. Both are documented in `API.md` with when to reach for which. Folding them would have meant either reformatting lines people hand-ordered on the first `set`, or giving up the one canonical shape a rewrite produces. |
| **C5** | **The vault walk skips a folder it has already walked**, so a symlink back up lists a file once and linked-in folders are kept (2026-10-30). |
| **C6** | **A mistyped flag answers `{"code":400,…}` on stdout, exit 0**, as `API.md` promises, instead of clap's exit 2 (2026-10-30). |
| **C7** | **`file-get` decodes a non-UTF-8 file lossily**, as every other read does, and hashes what it answered (2026-10-30). |
| **C8** | **`add` is removed**; `capture` covers it and no client calls it (2026-10-30). |
| **C9** | ~~**One outline rule**: a non-blank non-code line pops ancestors at its indent or deeper~~ closing part superseded by C10; **One outline rule**: a non-blank non-code line pops ancestors at its indent or deeper; any heading ends the outline; a `#tag` line is no heading (2026-10-30). |
| **C10** | A line with no bullet marker under a bullet — prose, a heading at any indent, code — is that bullet's text whatever its indent; only a later bullet at the same or a smaller indent ends it. A file with such a line at column 0 is an invalid outline to the clients (D122), still read this way (2026-10-31). |
