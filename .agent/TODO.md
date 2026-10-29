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

- #TODO **IN PROGRESS on branch `refactor/line`: `line.rs`, one module for what a bullet line says** @effort(high) @priority(A)
    - The roadmap (`core/.agent/ROADMAP-line.md`) exists only on that branch. To work on it:
      `git checkout refactor/line`, read the roadmap, do the first step, commit there, and go back
      to `vibe` for anything else, without being told either way. Never commit this work to `vibe`.
      Merge only when the user says. The merge deletes this item.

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

Three read-only reviews (task/grep/repository/search · cli/query/config/date · source/index/
bullet*/links/file*/fs_utils/code_block), merged and de-duplicated. Timings are release builds on
generated vaults (3,000 files / 23k tasks), a noisy 4-core machine — trust ratios over absolutes.
**Measured fine, leave alone:** start-up and config load 2 ms, a literal `date` 4 ms. Bugs marked
✓ were reproduced again in the main session; the rest come from a reviewer's reproduction.

#### A · low effort

- #TODO `change --state` takes a state that is not one, and the task disappears ✓ @effort(low) @priority(A)
    - `cli.rs:795` → `task_change_state` (`task.rs:994`) never checks; `set` and `capture` do.
      `change --state BOGUS` writes `#BOGUS`, answers 200, and `get` stops listing the task.
    - Refuse with `config.is_valid_state` before writing (or in the one `task_change` below).
      Scenario under `test-vault/`.
- #TODO renamed`,
      `parent: null`, its body stranded. Same family: `task_change_property` (`:1124`) uses a char
      index as a byte index in `split_at`; `subtask_insert_index` (`:672`) counts spaces only.
    - One `split_indent(line) -> (&str, &str)` used by all three.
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
- #TODO Finding a task or bullet by uid parses the whole vault @effort(low) @priority(A)
    - `repository.rs:95` `task_address_by_uid` runs `load_all_tasks` (every task, every
      `compute_parent`) for `task --uid`, `set`/`change --uid` and `parent:`. 635 ms vs 12–15 ms
      through the grep (`get --query uid:N`) — 10–40× on clicks; both clients edit by uid. The
      uid readers in `index.rs`/`bullet.rs`/`links.rs` run a full `Task::from_string` per bullet:
      `bullet --uid` miss 0.45 s, `capture` (`mint_id`) 0.44 s; `capture --target-uid` and
      `index --uid` walk the vault twice.
    - Tasks: `load_tasks_for_query(Property{id=N})` + the exact check. Bullets: `line_uid` (from
      the `index` item) with an early return, one `vault_ids()` scan in rayon shared by capture
      and index. LOG says "do not optimise `mint_id` without a new measurement" — this is it
      (19 ms at 200 files → 440 ms at 3,000); every id is still read, no cache. A step toward,
      not the replacement of, *address a task by its uid* (Planned).
- #TODO Folder symlinks are followed: a file listed under many paths, `index` renumbers it forever @effort(low) @priority(B) @blocks(decision: follow linked folders?)
    - `source.rs:305` `path.is_dir()` follows links (`file_move.rs:151` does not, and its comment
      claims the vault walk doesn't either). `a/up -> ..`: `files` lists `a/n.md` 41 times; each
      `index` reassigns its id, breaking every link to it.
    - Either skip a canonical folder already visited, or stop following links like `rg` does
      (drops linked-in external folders — the user's call).
- #TODO JSON answers go out through an unbuffered `println!` @effort(low) @priority(B)
    - `main.rs:6`. A 2.3 MB `get` answer: 32–73 ms vs 7–14 ms through
      `serde_json::to_writer(BufWriter::new(stdout().lock()))`. Bytes identical. Follow-up:
      serialise tasks straight to the writer instead of `json!(tasks)` first (~110 ms of 334 on
      4 MB, not measured separately).
- #TODO `--include-ancestors` answers in hash order @effort(low) @priority(B)
    - `task.rs:434,457` build the forest from a `HashMap`: three runs of `get … --include-ancestors
      --sort scheduled` gave three root orders; `attach_children:491` clones each child vector.
      (A reviewer also saw subtrees dropped with `--include-children` together; **not reproduced**
      on `Root > Mid #NEXT > Leaf` — re-check while fixing the order.)
    - `IndexMap` seeded from the sorted input; move out of `children_map`. **API:** order becomes
      defined. Also decide whether tree nodes carry `body` without `--include-body` (they do;
      `API.md` says `""`).
- #TODO `change` loads and writes once per field, and can half-apply @effort(low) @priority(B)
    - `cli.rs:795-812`: up to three load/write cycles plus a fourth read; an error after the first
      write answers 400 with that write kept and no `files` for a `--no-write` client.
    - `task_change(config, &addr, &LineChange { state, property, tags })`: check, load once, fold
      the pure line edits, write once. Re-run the line-token fixtures.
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
- #TODO `API.md` says the CLI never exits non-zero @effort(low) @priority(C) @blocks(decision: JSON for clap errors?)
    - clap rejections exit 2 with empty stdout; a bad `--args-stdin` exits 1 on stderr. (a)
      correct `API.md`; or (b) `try_parse_from` and answer `{"code":400}` with exit 0, retiring the
      `Option` + `required()` workarounds LOG records — a change both clients see.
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
      write wrapper; `TrailStep`/`without_id` move in. **Quick win first** (@effort(low)): skip
      matched tasks whose ancestor also matched before resolving trees, and cache loaded files
      for the call.
    - Blocked on the item below for the rules it must agree on.
- #TODO Where a subtree ends is decided three ways @effort(medium) @priority(B) @blocks(decision: one outline rule)
    - Three heading definitions (`HEADING_RE` any level; `is_line_heading` `"# "` only, used by
      `compute_parent`; `starts_with('#')` in `subtask_insert_index`, which also matches a `#tag`
      line). `compute_parent` steps over prose and `## B`; `scan_direct_child_lines`/`body_end`
      stop. So `- A #TODO / ## B / - B #TODO` (B indented): `parent B` = A, `children A` = [].
      The bullet tree disagrees again: `bullet` puts `  later prose` after a blank into a bullet's
      text, `search-bullets` answers it as its own line.
    - A fourth: `subtask_insert_index` (`task.rs:570`) stops at any `trim_start().starts_with('#')`,
      so a body line opening with a tag (`  #later follow up`) makes `add` insert mid-body,
      before the existing children. Found in the `line.rs` review (2026-10-29).
    - Pick one rule (recommended: any non-blank non-code line pops ancestors at its indent or
      deeper, any heading ends the outline — what `body_end` does), check it against the web's
      `parseMarkdownIntoTree`, pin with scenarios, re-run `make-bullet-fixtures.ts`.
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
- #TODO `file-get` refuses a non-UTF-8 file that `get` reads @effort(medium) @priority(C) @blocks(decision: lossy file-get?)
    - `source.rs:163` `read_string` is strict and swallows the reason ("Cannot read l.md");
      permission errors read as "no such file". Carry the reason; and decide whether `file-get`
      decodes lossily (C1 already normalises on write) — `file_content_swap` must hash exactly
      what was returned. **API.**
- #TODO Split `task.rs`; make `repository.rs` the deep read module @effort(high) @priority(C)
    - 1,690 lines, four jobs (outline, trees, sort, write commands; the line grammar left for
      `line.rs`, 2026-10-29); reads spread
      over `cli.rs:667`, `task_at`, `task_parent_get`, `task_get_direct_children`.
      `MarkdownTaskRepository<'a>` borrowing the config with `tasks(strategy, Include)`, `task`,
      `task_by_uid`, `children`, `parent` over the outline. After the outline, in-process search and `TaskAddress` items.
- #TODO Three rules for "a heading" @effort(low) @priority(C)
    - `line::is_heading` is `# ` only (it ends a task's body), `line::strip_heading` strips `#+`
      and whitespace from any level, and `task.rs::subtask_insert_index` stops a new subtask at
      any line starting with `#`, `#tag` included. A suspicion, not a reproduced bug: decide
      which a heading is, put it in `line.rs`, and let the three call it.
- #TODO `add` duplicates `capture` @effort(low) @priority(D) @blocks(decision: remove `add`?)
    - `task_add` (`task.rs:936`) re-implements `capture_as_subtask`/`capture_into_file` and accepts
      a non-bullet parent `capture` refuses; no client calls `add`. Implement it through
      `task_capture`, or remove the command (API).

## Decisions — answered

| | decision |
|---|---|
| **C1** | **A file normalises on write** — LF endings, a trailing newline, `U+FFFD` for undecodable bytes — and that is a written guarantee (see the module doc on `fs_utils`), not an accident. What matters is guaranteed: the number of lines and their order never change, so a line is never lost. Byte-exact round-tripping would mean giving up `Vec<String>`, which every module is written against. |
| **D2** | **A capture into a never-indexed vault mints nothing.** `mint_id` answers `None` for a vault with no ids, so `capture` and `add` write a plain task line; once a vault has been indexed even once, every task made afterwards is born with an id. Chosen over minting always because indexing rewrites every file and is offered behind a confirmation for that reason — creating a task must not be what quietly starts writing identities into notes whose owner never asked. The cost is named: the check reads every task line on each capture, on a path the user triggers by hand. |
| **C3** | **A vault's own settings live in `.agenda/config.json`**, every key optional, refusing an unknown key rather than ignoring it (2026-09-13). Chosen over flags because the CLI is spawned per HTTP request — flags would have put the vocabulary in the web backend rather than in the vault — and because the clients are already shaped for a file. `agenda-core config` answers what a run is actually using. |
| **C4** | **`change` and `set` stay two edits.** `change` edits the line in place and keeps the author's ordering; `set` re-renders it. Both are documented in `API.md` with when to reach for which. Folding them would have meant either reformatting lines people hand-ordered on the first `set`, or giving up the one canonical shape a rewrite produces. |
