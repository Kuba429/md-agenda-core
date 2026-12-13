# Glossary

Terms this crate uses in a specific way. Definitions only — rules and traps are in `LOG.md`,
task syntax in `AGENTS.md` and `README.md`.

## Vault

The user's directory of markdown files where tasks live. `--vault-dir`, falling back to
`AGENDA_VAULT_DIR`. Never hardcoded. See `AgendaConfig::vault_dir`.

## AgendaConfig

`config.rs` — `vault_dir`, `states`/`done_states`, `capture_file`, `tab_width`
(how far a body indents under its task line; not what a tab counts as when indentation is
measured, which is `line::TAB_WIDTH`, two). Loaded from `.agenda/config.json`, every key optional.

## Line

`line.rs` — the one owner of what a bullet line says: indent (a tab counts `TAB_WIDTH`, two, which is
not `AgendaConfig::tab_width`), bullet marker and text, `prose` (inline code blanked byte for
byte), the tag, property, `@id` and link readers, and the writers that edit one token and leave
the rest of the line alone. Text in, text out: no config, no vault. The web's
`line-tokens.ts` mirrors it.

## Task

One bullet line opening with a state word, parsed (`task.rs`, reading through `line.rs`): `title` (state, tags and properties lifted
out), `state`, `tags`, `raw` (the line verbatim), `body` (the lines nested under it), `id`
(`"filename:line"`), `parent`/`children`, `properties` (insertion-ordered `IndexMap`, so order
round-trips) and `uid` (only once indexed). A bullet opening with any other word, a heading or a
prose line is not a task.

**Field names are the contract and no client typechecks them** — read the struct, never trust
existing client code.

## uid vs id

`id` is `"filename:line"` — an **address**, which changes the moment a line is inserted above it.
`uid` is **identity**: an `@id(...)` in the line, hoisted out of `properties` into `Task.uid` so
no client has to hide it. `get --uid` resolves one back. Every id in the API is still the address.

## State

A task's stage: the first word after the bullet marker, `* TODO title` — a word, not a hashtag
(until 2026-11 it was `#TODO` anywhere on the line; `scripts/convert-state-keyword.py` moves a
vault across). A `#TODO` written as a hashtag is an ordinary tag. The live set is `AgendaConfig::states` (with `done_states`);
`grep::TASK_STATES` is only the default `new()` seeds from. Ask `agenda-core states`.

## Tag vs Property

A **tag** (`#tagname`) is a free label. A **property** (`@key(value)`) is a typed pair, which is
what makes sorting, comparison and date arithmetic possible. A new queryable or orderable
attribute should almost always be a property. *Grouping* by either is the client's job — core
sorts and has no `--group`.

## Query DSL / FilterExpr

The language `parse_query` accepts — `tag:`, `property:key[=value]`, `state:`, `title:"…"`,
`file:`, `uid:`, `parent:`, `AND`/`OR`, `-` negation, parens — parsed into `FilterExpr`, evaluated
per task by `evaluate_in` (with the `QueryContext` `parent:` needs). Documented for consumers in `API.md`;
`query.rs` is the source of truth.

## Grep strategy

Lives in `query.rs`, behind `Query` (`prepare` then `tasks`, which owns `get`'s whole pipeline;
`grep.rs` and `scan.rs` import nothing of queries). The plan `analyze_query` derives from a
`FilterExpr` to decide *how* to search before any in-memory filtering: `All`, `Tag`, `MultiTag`,
`IncludeState`, `ExcludeState`, `Property`, `Union` (alternatives OR'd, for a query no single regex
pattern expresses) or `Files` (`file:` and, once `QueryContext` has resolved it, `parent:` — only
those files are read; beside any other alternative, and under `Not`, it is `All`, so it never
under-returns). `GrepStrategy::lines` makes the pattern and its line check together. Two phases — cheap
prefilter, then precise `evaluate_in` — which is why a query bug hides in the *strategy* layer
while parsing and filtering each look right. Test end to end.

## Vault scan

`scan.rs` — the one reader of the vault's files: `scan(source, prefilter)` lists `source.list_files()`,
reads each file once in parallel (rayon) and keeps those the prefilter matches; `scan_every` keeps all.
A `ScannedFile` holds the lines and gives `matching_lines`, `code_mask` and `outline`. `get`,
`search-bullets`, `search`, `index`, `links`, `backlinks`, `file-references` and `file-move` read
through it.

## LineCheck

`grep.rs` — what a grepped line must satisfy beyond the pattern (`PatternOnly` / `TaskLine` /
`TaggedTaskLine`): the intention parameter of the one `grep_task_lines` engine.

## TaskRepository

`repository.rs` — the storage trait (`load_tasks`). `MarkdownTaskRepository` is the only
implementation and carries every read of tasks as inherent methods — the listing a query loads,
and `task`, `task_by_uid`, `tree`, `children`, `parent`, `trees`, `with_ancestors` over the
file's `Outline` (2026-12-13; they were free functions in `task.rs`). It exists so callers go through
one seam, and as the extension point for a non-file backend.

## VaultSource

`source.rs` — the one loader every read goes through, and the one door every file effect goes
through: text writes (`write_file`), whole-file writes, bytes read/write, remove, rename, folder
listing, and whether a scratch hint may be kept (`may_remember`). `Dir` reads the user's vault;
`Memory` (`--input`) is a JSON map of path to content handed in on the command line, for a client
that has the text but not on disk, and refuses every write itself. `Overlay` (`--overlay`) is the
directory with some files' content handed in over it; a line write lands in the overlay, which
remembers each file's content before the first write so `--no-write` can answer `files`; a
whole-file effect (put, set, ensure, delete, move, a vault-wide index) is refused there.

## VaultPath

`vault_path.rs` — a vault-relative path checked once (relative, no `..`) and held by the name the
vault lists it under (`./a//b.md` is `a/b.md`). `parse` refuses in the commands' words;
`check` answers `Outside` for a caller with its own (the config). `name_of` is the name alone,
for a lookup that need not refuse.

## Command

`cli.rs` — one subcommand: a `clap::Args` struct holding its flags, and an impl saying what it
answers and whether it writes. `JsonCommand` (`WRITES`, `READS_STDIN`, `run`) for every command
answering JSON, `Command` itself only for `file-bytes`, whose answer is bytes.

## OutlinedFile

`outlined_file.rs` — one file's lines with their `Outline`, for the length of one command: read
once, asked many times (`line`, `outline`, `child_indent`), edited by verbs that keep the outline
valid (`replace_line`, `set_body_at_tab_width`, `set_body_like_children`, `insert_child`,
`insert_after_subtree`, `append_line`) and written once by `commit`. Every mutation in task_edit.rs,
bullet.rs and index.rs is load, verbs, commit; tests build one with `from_lines`.

## TaskFields

`task_edit.rs` — what `task_set_fields` writes, one struct with `Default` instead of seven positional
`Option`s. A field is `Some` exactly when the **flag was given**.

## Outline

`outline.rs` — one file's tree, built in one pass under the one rule (C10): a bullet closes every
open bullet at its indent or deeper; any other line closes nothing and is the nearest open
bullet's. Answers
`end` (where a line's subtree stops — the one definition, shared by reader and writer; a blank
line inside is content, trailing blanks are the file's), `text_end`, `children`, `ancestors`,
`path`, `walk`, `is_bullet`, `code`. Parent, children, body, insert index, bullet paths and
search trails all read it.

## Bullet path / BulletRef

`bullet.rs` — a bullet named by its place in the outline rather than its line (`3.1` is the
second child of the fourth top-level bullet). Children are nested bullet lines under the
`Outline`'s rule; `Outline::walk` goes down, `Outline::path` reads back up. The web parser
(`markdown.ts::parseMarkdownIntoTree`) must read the same tree. A `BulletRef` is one resolved: `address`, `uid`, `path`, its `text`, its `body` (dedented
subtree) and the `task` on it if the line is one. `bullet_by_uid` answers `None` for an id nothing
wears — an answer, not an error; `bullet_set` is the write side.

## Index

`index.rs` — `index_vault` walks every file and writes an `@id(...)` into every task line that
has none, answering an `IndexReport`. Ids use a bijective `1`-`9` `a`-`z` alphabet (no zero),
handed out from the smallest free number. `mint_id` is the one-task counterpart. It rewrites every
file, so it is a deliberate act, never a side effect of reading.

## `--args-stdin`

`cli.rs` — argv caps near 128 KB (`MAX_ARG_STRLEN`) and a task body reaches it, so the whole
argument vector may arrive as a JSON array on stdin. `file-put` is **refused** under it: stdin
cannot carry both the arguments and the bytes.
