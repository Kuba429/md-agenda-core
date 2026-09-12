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

- _(none)_

## Needs Review

- _(none)_

## Planned

- #TODO prune the noise: comments, tests, vault @effort(high) @priority(B)
    - Delete comments that restate the code beside them; a comment earns its place by saying *why*,
      or what breaks if the code changes. Keep only load-bearing tests. Same for this vault's own
      `LOG.md` and `TODO.md`. A file at a time, suites green between.

- #TODO make `tasks_sort`'s default criteria config-driven @effort(medium) @priority(C)
    - `scheduled`, `priority` are hardcoded in `task.rs`. Blocked on `tasks_sort` not taking a
      config parameter — the signature ripples into tests and callers.
    - Also make it possible to sort by tag: tasks carrying it come before those that don't.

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

- LATER #TODO fold `collect_backlinks_using_index` into the `_with_duplicates` variant
  @effort(low) @priority(C)
    - Only tests call the non-duplicates one. See the TODO in `backlinks.rs` and the `LOG.md` note
      on why they are not equivalent.

## AI Suggestions — pending

- #TODO two files with the same stem in different directories collide in the backlink index
  @effort(medium) @priority(C)
    - `scan_vault_files` keys on the **basename stem** into a `HashMap<String, PathBuf>`, so
      `a/notes.md` and `b/notes.md` are one key and the later scan wins — one of them silently has
      no backlinks.
    - The key is right for the syntax: a `[[link]]` names a file by its stem alone, so an index
      keyed on the vault-relative path could not be looked up from a link. The question is what an
      *ambiguous* link should do — pick the nearest, pick both, or report the collision — and that
      is a syntax decision. Decide before changing anything.

- #TODO nothing can construct a config, so "it is config" is not yet true @effort(high) @priority(A)
    - `config.rs` says behaviour is tuned "by constructing a different config — not by editing call
      sites", and `CLAUDE.md` tells clients to ask `agenda-core states` rather than copy a list
      "which is how every copy of it has gone stale". Outside tests, `AgendaConfig` is built in
      exactly two places (`cli.rs:239`, `cli.rs:252`) and both take the defaults. No file is read,
      no flag sets a field, and one unit test in `grep.rs` is the only code in the repo that ever
      assigns `states`.
    - So `states`, `done_states`, `default_state`, `capture_file`, `default_file`, `tab_width` and
      `subtask_indent` are constants wearing a struct. `agenda-core states` can only ever answer the
      bundled nine, which is why the frontend demoted reading it (`web/frontend/.agent/TODO.md` M7)
      and why `nvim/lua/md-agenda/init.lua` keeps its own copy of the nine.
    - It is the blocker under several items in all three vaults, so it is worth naming as one thing
      rather than three symptoms. **Decide the shape first**: a `.agenda/config.json` beside the
      other vault documents, or flags, or both. A file is the answer the clients are already shaped
      for — the web serves its own config from the backend, and nvim's `opts` is a file too.

- #TODO one grep entry point: a `GrepStrategy` owns its pattern and its line check @effort(medium)
  @priority(B)
    - `repository.rs::load_tasks_for_query` is a forty-line match mapping the seven `GrepStrategy`
      variants onto six `tasks_grep_*` functions, each of which builds a pattern from the
      `pattern_get*` family and picks a `LineCheck`. `query.rs::strategy_regex` already builds a
      pattern for **every** variant out of the same helpers.
    - So the enum has two pattern builders. They can drift without failing: a variant handled in one
      and not the other yields a candidate set that is too small, and a prefilter that returns too
      little hides tasks rather than erroring (`grep.rs` documents exactly this hazard).
    - The `LineCheck` is a pure function of the strategy — `Tag`/`MultiTag` need `TaggedTaskLine`,
      `Property`/`Union` need `TaskLine`, the three state variants need nothing past the pattern —
      so both halves derive from the same value.
    - Shape: `tasks_grep(config, &GrepStrategy)` as the one public entry, `pattern_get*` and the five
      wrappers private, `load_all_tasks` becomes `GrepStrategy::All`. `repository`'s match goes.
      Callers to move: both loaders in `repository.rs`, `task.rs::tasks_ids_get`, the `grep.rs` tests.

- #TODO `grep_task_lines` returns a string its only caller immediately re-parses @effort(low)
  @priority(B)
    - `candidate_matches` builds `HashMap<String, Vec<(usize, String)>>`; `grep_task_lines` flattens
      it into `"file:line:content"` lines joined by newlines; `repository::parse_task_ids` splits
      every one of them back on `:`. A serialise/parse round trip inside one process, left from when
      the function handed back `rg`'s stdout verbatim.
    - It costs correctness too: a vault-relative path containing `:` cannot survive the trip, and
      `task_filename_get` / `task_line_get` carry the same assumption into every id in the API.
    - Return `Vec<(String, usize)>`, or a named `TaskAddress` that `task_filename_get` and
      `task_line_get` become methods on. While there: `grep_task_lines` sorts kept matches by line
      number **across files**, which orders nothing meaningful and is re-sorted by filename in
      `parse_task_ids` anyway.

- #TODO four answers to "what is this line's state" @effort(medium) @priority(A)
    - `Task::tags_populate` — any `#(\w|-)+` tag whose letters are all uppercase (`is_state_tag`),
      last one wins. `has_state` — the regex `#[A-Z]`. `grep::line_has_any_state` and
      `task_change_state` — `line.contains("#" + state)` over `config.states`.
    - Only the last two consult `config.states`, which is documented as the vocabulary.
      `Task::from_string` takes no config at all, so it *cannot* honour a custom one — which is the
      same root as the config item above.
    - Two things follow concretely. A tag like `#TODOLIST` is read as a **state** by `is_state_tag`,
      since every letter is uppercase. And `task_change_state` replaces by substring, so cycling a
      task carrying `#TODOLIST` rewrites it to `#DONELIST`.
    - One predicate taking `&AgendaConfig`. The ripple is the work: `Task::from_string(line, id)` is
      called without a config from `index.rs`, `task.rs` and the tests.

- #TODO `set` and `change` are two implementations of one operation, and they disagree
  @effort(medium) @priority(B)
    - `task_set_fields` parses the line into a `Task`, edits the struct, and re-renders it with
      `task_line_render` — which sorts properties by key, writes `@id` first and moves every tag to
      the end. `task_change_state` and `task_change_property` edit the raw text in place and keep
      whatever order the author wrote.
    - So `set --property a=1` reformats the user's whole line and `change --property a 1` does not,
      for one user-visible intention. `index.rs::line_with_id` already argues the in-place case in
      its doc comment — "re-rendering would turn an index pass into a reformat of the user's notes"
      — and that argument does not stop being true for `set`.
    - Pick the regime, then delete the other. If in-place wins, `Change` is a thin alias for `Set`
      and a whole subcommand leaves the CLI surface. **Both clients call both**, so decide first.

- #TODO `backlinks` is the one reader that does not go through `VaultSource` @effort(medium)
  @priority(C)
    - `source.rs` states the rule: "there is one loader, not two". `backlinks.rs` has
      `scan_vault_files` / `scan_dir_recursive` (a second markdown walker beside
      `source::collect_markdown_files`), its own `read_file_content` / `write_file_content`, and
      `run` throws the config away for a `&str` path on its first line.
    - The two walkers already disagree: `source` skips dot-prefixed entries, `scan_dir_recursive`
      does not. And `--input` could never serve backlinks even in principle — today that is hidden
      behind its being refused as a *write* command.
    - The stem key stays: a `[[link]]` names a file by its stem, so the index must be keyed that way.
      That is a different key over the same loader, not a second loader. Pairs with the stem-collision
      item above.
    - Small and adjacent: `collect_backlinks` is a one-line pass-through to
      `collect_backlinks_parallel`.

- #TODO `mint_id` reads the whole vault on every capture @effort(medium) @priority(C)
    - `task_add` and `task_capture` call `mint_id`, which calls `taken_ids`, which reads and parses
      **every file in the vault** — and the binary is a fresh process per HTTP request, so nothing
      carries between calls. D2 names the cost in one clause; this is the item for measuring it.
    - The two questions inside it have very different prices: "does this vault use ids at all" can be
      answered by the first id found, "is this candidate taken" needs everything. The sequence cache
      (`read_last_id`) exists but is only a hint and does not shorten the scan.
    - Measure before building. On a small vault this is free, and the point of the note is that the
      cost is known rather than discovered on a big one.

- #TODO `get` is seven commands under one name @effort(medium) @priority(C)
    - `Commands::Get` carries seventeen flags, and `get_output` dispatches them through an if-else
      chain of seven mutually exclusive branches: `--query-debug`, `--uid`, `--task-id`,
      `--next-state`, `--previous-state`, `--parent-of`, `--parent`, then the filtered fallback.
      Passing two is not refused — whichever comes first in the chain silently wins.
    - `--next-state` and `--previous-state` touch no vault: they are `config.state_next`, the same
      question `states` answers, reached through a command that takes a vault directory.
    - As separate subcommands each one's flags would be its own and clap would refuse the
      combinations rather than picking one. **Breaking for both clients** — needs a decision, and it
      is cheap to defer.

## Decisions — answered

| | decision |
|---|---|
| **C1** | **A file normalises on write** — LF endings, a trailing newline, `U+FFFD` for undecodable bytes — and that is a written guarantee (see the module doc on `fs_utils`), not an accident. What matters is guaranteed: the number of lines and their order never change, so a line is never lost. Byte-exact round-tripping would mean giving up `Vec<String>`, which every module is written against. |
| **D2** | **A capture into a never-indexed vault mints nothing.** `mint_id` answers `None` for a vault with no ids, so `capture` and `add` write a plain task line; once a vault has been indexed even once, every task made afterwards is born with an id. Chosen over minting always because indexing rewrites every file and is offered behind a confirmation for that reason — creating a task must not be what quietly starts writing identities into notes whose owner never asked. The cost is named: the check reads every task line on each capture, on a path the user triggers by hand. |
