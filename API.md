# md-agenda-core CLI

Manage tasks in markdown files. All output is JSON, always on stdout, one object
per invocation.

This is the contract both clients — the web app and the neovim plugin — are
written against. Neither parses markdown itself.

## Global flags

| Flag | Description |
|------|-------------|
| `--vault-dir <PATH>` | The vault to work in. Falls back to the `AGENDA_VAULT_DIR` environment variable. A path that is not a directory is refused by every command (`{"code":400,…}`), never read as an empty vault. |
| `--input <JSON>` | Read the vault's content from a JSON object of vault-relative path → content, instead of from a directory. **Read-only**: a command that writes is refused, because handed-in content has nowhere to be written back to. Used for a file's previous version, which lives only inside git. |
| `--overlay <JSON>` | Some files' content handed in **over** the vault directory: a JSON object of vault-relative path → content, written as the vault names the file (`notes/a.md`, never `./notes/a.md`). Every read takes these files from here and the rest from disk. Excludes `--input`. See [Overlay and no-write](#overlay-and-no-write). |
| `--no-write` | Run a write command into the overlay instead of the vault, and answer the files it changed. Needs `--overlay` (it may be `{}`). A read accepts it and ignores it. |
| `--args-stdin` | Passed **alone**: the whole argument vector is read from stdin as a JSON array instead of from argv. The kernel caps one argument near 128 KB (`MAX_ARG_STRLEN`) and a task body reaches it. `file-put` is refused on this route — its bytes are already on stdin, and stdin cannot carry both. |

```bash
echo '["set","--id","notes.md:1","--body","- const re = /\d+/g;"]' | agenda-core --args-stdin
```

Global flags go **before** the subcommand: `agenda-core --overlay '{}' --no-write change …`.

## Overlay and no-write

A client that holds file content it has not written yet — text typed a moment
ago, a state changed from a menu — still needs queries to see it, and needs a
mutation to start from it. `--overlay` hands that content in: core reads the
vault directory, but takes each overlaid file's content from the request instead
of from disk. A file only in the overlay exists (`files` lists it, `get` finds
its tasks); a task on disk that the overlaid content no longer has is gone.

`--no-write` runs a write without touching the vault. The command writes into the
overlay — a later read **in the same command** sees it, which is how `capture`
answers the task it just made — and the answer is the command's usual answer
plus `files`: every file it changed, as it was and as it would have been written.

```bash
agenda-core --overlay '{"notes.md":"- TODO a @id(1)\n"}' --no-write change --uid 1 --state DONE
# {"code":200,"task":{…,"state":"DONE"},
#  "files":{"notes.md":{"before":"- TODO a @id(1)\n","beforeSha256":"…","after":"- DONE a @id(1)\n"}}}

agenda-core --overlay '{}' --no-write capture --title "new" --target inbox.md
# {"code":200,"taskId":"inbox.md:1","task":{…},
#  "files":{"inbox.md":{"before":null,"beforeSha256":null,"after":"* TODO new\n"}}}
```

- `before` is the content the command started from — the overlay's when the
  file was overlaid, the disk's otherwise — and `null` when the file did not
  exist. `beforeSha256` is its `sha256`, as `file-get` would answer it.
- `after` is exactly what a write to disk would have put there (LF endings, one
  trailing newline), so a client holding it holds what will land.
- A file written back as it was is not listed. A refused command (`code` 400 or
  404) has no `files`, and nothing it did is kept.

The writes that run under `--no-write` are the ones that edit lines: `set`,
`change`, `capture`, `bullet-set`, `bullet-add`, and `index` **with** a
root (`--task-id`, `--uid` or `--file`). The rest are refused with a 400 and
nothing written — `file-set`, `file-ensure`, `file-delete`, `file-put`,
`file-move`, `dir-move` and the whole-vault `index`: moving, deleting and whole-file
writes are the client's to do itself. A write given `--overlay` without
`--no-write` is refused too: it would put the overlay's unwritten content on
disk, unchecked against what is there now.

An id minted under `--no-write` (`capture`, `index`) is chosen against
the overlay as well as the disk, so two calls in a row — the second overlaying
the first's `after` — hand out two different ids.

Large overlays travel on `--args-stdin` like any other large argument.

## The vault's config — `.agenda/config.json`

A vault tunes what the CLI does by writing this file. It is **optional**: a vault
without one behaves exactly as it always has, and a file naming one key keeps the
default for everything it does not mention.

```json
{
  "states": ["OPEN", "DOING", "SHIPPED"],
  "doneStates": ["SHIPPED"],
  "defaultState": "OPEN",
  "captureFile": "inbox.md",
  "sort": ["scheduled", "priority"],
  "tabWidth": 4,
  "subtaskIndent": 2,
  "search": { "minLength": 3 }
}
```

| Key | Default | What it decides |
|-----|---------|-----------------|
| `states` | the nine below | Every state the vault recognises, **in cycle order**. This is what makes a line a task at all. |
| `doneStates` | `DONE`, `DELEGATED`, `CANCELLED`, `ARCHIVED` | Which of `states` mean finished — a delegated task is off your plate. Naming `states` and not this drops any default that the new vocabulary does not contain. |
| `defaultState` | `TODO` | The state a new task is given. |
| `defaultFile` | — | Read by nothing since `add` was removed: accepted, whatever its value, and ignored; `config` does not answer it. |
| `captureFile` | `capture.md` | Vault-relative file `capture` targets with no `--target`. |
| `tabWidth` | `4` | The step a body written by `set --body` is indented by under its task — **not** the width of a tab, which core always reads as 2 columns. |
| `sort` | `["scheduled", "priority"]` | What `get` sorts by with no `--sort` — see [Sort criteria](#sort-criteria). |
| `subtaskIndent` | `2` | Fallback indent step for a new subtask whose parent has no child to copy. |
| `search.minLength` | `3` | The fewest letters, over every word, a `search-bullets` query needs before anything is read. |

**A file that cannot be read is an error, not a silent fallback.** An unknown key
is refused and the real ones are named; a `doneStates` or `defaultState` naming
something that is not in `states` is refused, because it could never be reached;
a path leaving the vault is refused. A config that quietly does nothing is
indistinguishable from one that is working, which is the failure a config file
exists to avoid.

`--input` reads no config file: handed-in content has no directory behind it, so
the defaults are the whole answer.

Ask `agenda-core config` for what a run is **actually** using.

## Task IDs

Format: `<filename>:<line>` (e.g., `agenda.md:5`, `notes.md:10`), the line a
number from 1. It splits on the **last** `:`, so a file may hold one in its name
(`2026-10-17 10:00.md:3`). An id that is not this shape — no line, a line that is
not a number, line 0 — is a 400 for every command that takes one (`task`,
`children`, `parent`, `set`, `change`); an address past the end of its file is a
well-formed one that holds no task. This is an
**address**: insert a line above a task and its id changes, so it answers "reach
this task now" and cannot answer "is this the same task as that one".

A task may also carry a durable **identity**, `@id(...)` in its own line, lifted
out of `properties` into the response's `uid` field. `task --uid <id>` resolves
a task by it; `bullet --uid <id>` resolves **any bullet** by it. Every `--uid`
(and `parent:`) is the same lookup: a bullet outside fenced code whose line
carries `@id(<id>)` outside inline code; of two sharing an id until the next
index pass, the first in vault order (files sorted, lines top to bottom) — for a
task, the first that is a task. Three things write one, and never a read:

- `index` — the pass over the whole vault, which renumbers from the smallest
  free id and reissues duplicates.
- `index --task-id <addr>` (or `--uid` / `--file`, with `--path`) — one id for
  one bullet, on demand, task or not.
- `capture` — a task created in a vault that **already has ids** is born
  with one, so it can be paired in a diff before the next index pass. A vault
  with no ids in it is left alone: indexing rewrites every file and is a
  deliberate act, so creating a task is not what starts writing identities into
  notes whose owner never asked.

**Any bullet line may carry an id**, not only a task. A plain bullet with one is
a *source* something else points at (a client's portal: `![[id:7]]` embeds the
bullet wearing `@id(7)`). Every id in the vault counts as taken, whatever line
it is on, and a duplicate on a plain bullet is reissued by `index` exactly as a
duplicate on a task is — but the whole-vault pass hands **fresh** ids to tasks
only. A prose bullet gets one when somebody asks for that bullet.

## States

The cycle is config — a vault sets it in `.agenda/config.json` (above), and
`agenda-core states` answers what this vault actually uses. **Ask, never copy**:
every copy of this list that has been written down has drifted. The bundled
default is:

TODO → IN_PROGRESS → DONE → NEXT → WAIT → DELEGATED → LATER → CANCELLED →
ARCHIVED → (cycles back)

## `task` — One task

```bash
agenda-core task (--task-id <ID> | --uid <UID>)
```

Answers `{"task": …}` with the full child tree and body.

| Flag | Description |
|------|-------------|
| `--task-id <ID>` | The task at this address. `{"task": null}` when the line there is not a task — a plain bullet, a line of code, or an address past the file. |
| `--uid <UID>` | The task wearing this durable id, wherever it has moved to. `{"task": null}` when nothing does. |

Exactly one of the two; both, or neither, is refused with a 400.

## `children` — The tasks directly under a task

```bash
agenda-core children --task-id <ID> [--query <QUERY>]
```

A bare array of the direct children (no grandchildren), narrowed by `--query` when
one is given.

## `parent` — The task a task sits under

```bash
agenda-core parent --task-id <ID>
```

`{"task": …}`, or `{"task": null}` at the top of a file.

## `query-debug` — How a query is read

```bash
agenda-core query-debug --query <QUERY>
```

`{"ast", "strategy", "regex"}`: the parsed expression, the grep strategy it
picked and the regex that strategy reads files with.

**There is no next-state command.** The cycle is the `states` list, in order and
wrapping; a client steps through it itself.

## `get` — Query tasks

```bash
agenda-core get [--query <QUERY>] [FLAGS]
```

| Flag | Description |
|------|-------------|
| `--sort <CRITERIA>...` | Sort by criteria, left to right — see below. Omitted, the vault's own `sort` is used. |
| `--include-children` | Include all children of matched tasks: the full recursive subtree, deduplicated (a child is removed from the root level). Children are **not** filtered — every one comes along, whatever its state or tags. |
| `--include-ancestors` | Walk each matched task's parent chain to the root and return a tree: ancestors become the root tasks (`_ancestor: true`), with the matched tasks nested in their `children`. The order is the sorted list's: a root stands where its first match stands, and siblings likewise. With `--include-children` too, a matched task keeps its subtree. |
| `--include-body` | Populate each task's `body` (otherwise `""` on filtered gets) |
| `--query <QUERY>` | Filter expression (see below) |

**`--include-body`** — `get` leaves `body` empty by default (`task` returns it). This flag parses the indented lines beneath each matched task into its `body`, dedented to the shallowest one.

```bash
agenda-core get                                             # all tasks
agenda-core get --query "tag:bug"                           # filtered by tag
agenda-core get --query "tag:bug" --include-children        # bug tasks with full subtrees
agenda-core get --query "tag:bug" --include-ancestors       # bug tasks, nested under their parent chain
agenda-core get --query "tag:bug" --include-body            # bug tasks with their body text
agenda-core get --query "tag:foo AND property:priority=high"
```

**There is no `--group` flag.** Grouping is the client's: each groups its own way,
and a second rule here could only drift from theirs. Sorting stays (`--sort`),
because sorting is a property of the answer rather than of the presentation.

#### Sort criteria

Read left to right: the first criterion that separates two tasks decides, and
tasks no criterion separates keep the order they arrived in (file name, then line).

| Criterion | Orders by |
|-----------|-----------|
| `state` | the state as written |
| `tag:<name>` | the tasks carrying that tag first — "these come first", with no second flag |
| anything else | that property's value, as text |

A task that does not carry the property at all sorts **after** one that does. A
date with no time of day is treated as the end of its day, so `2026-01-01` comes
after `2026-01-01T09:00` rather than before it.

With no `--sort`, the vault's `sort` key decides (`scheduled`, then `priority`,
unless `.agenda/config.json` says otherwise).

### `--query` DSL Syntax

The `--query` flag accepts composable filter expressions with `AND`, `OR`, and `NOT` (`-` prefix):

| Expression | Description |
|-----------|-------------|
| `tag:foo` | Has tag "foo" |
| `-tag:foo` | Does NOT have tag "foo" |
| `property:key` | Has property "key" |
| `property:key=val` | Property "key" equals "val" |
| `-property:key=val` | Property "key" does NOT equal "val" |
| `title:"text"` | Title contains "text" (case-insensitive) |
| `title:text` | Title contains "text" |
| `state:TODO` | State is TODO |
| `-state:DONE` | State is NOT DONE |
| `uid:7` | The task wearing `@id(7)`. `uid:7 OR uid:a` is how many tasks are fetched by id in one request |
| `file:notes/daily.md` | The task's line is in that file — the vault-relative path its id carries, matched whole |
| `parent:7` | The tasks directly under the task wearing `@id(7)` — not grandchildren, the same set `children` answers. A term like any other: `parent:7 OR tag:garden`, `-parent:7`. By `@id` only, since a query is stored and an address moves |

Use `AND`/`OR` and parentheses `()` for composition:

```bash
agenda-core get --query "tag:foo AND property:priority=high"
agenda-core get --query "tag:foo OR tag:bar"
agenda-core get --query "(tag:foo OR tag:bar) AND -state:DONE"
agenda-core get --query "tag:foo AND property:bar=baz AND -tag:foo_bar"
```

`--query` is the only way `get` filters. Nothing is excluded by default: a done task is in the answer unless the query says `-state:DONE`.

#### Building a query from a filter

Both clients turn a filter — a set of states, tags, excluded states, excluded
tags, properties and a title — into one of these strings, and they must build the
**same** string. The rules, in the order the groups are joined:

| From | Becomes |
|------|---------|
| one state | `state:TODO` |
| several states | `(state:TODO OR state:NEXT)` |
| one tag | `tag:foo` |
| several tags | `(tag:foo OR tag:bar)` |
| each excluded state | `-state:DONE` |
| each excluded tag | `-tag:foo` |
| one value for a property key | `property:key=value` |
| several values for one key | `(property:key=a OR property:key=b)` |
| a key with **no** value | `property:key` — is the property there at all |
| a title | `title:"the words"` |

Groups are joined with ` AND `, in that order. A property whose key is empty, or
whose value is written as an empty string, is **dropped** — it asks nothing, and
emitting it produces `property:=value`, which core reads as a query for a
property with no name. A whole query being combined with something else is
wrapped in `(...)` first, unless it already opens and closes with one — without
that, `tag:a OR tag:b AND property:x=1` binds the `AND` to `tag:b` alone.

The clients each pin this with a table of filter → expected query
(`web/frontend/unit/FilterQuery.test.ts`,
`nvim/tests/filter_query.lua`), so a change on one side that the other does not
follow fails a suite rather than being discovered.

## `change` — Modify a task

```bash
agenda-core change (--task-id <ID> | --uid <UID>) [--state <STATE>] [--property <KEY> [VALUE]] [--add-tag <TAG>]... [--remove-tag <TAG>]...
```

`--uid` names the task by its `@id(...)` wherever it is now, as `set --uid` does;
an id nothing wears is a 404 and nothing is written. A `--state` that is not one
of `agenda-core states` is a 400 and nothing is written — written, the line would
no longer be a task. Every edit one `change`
asks for is made on one read of the file and written once, in the order state,
property, removed tags, added tags — a refusal writes nothing, never the first
edit alone.

```bash
agenda-core change --task-id "agenda.md:5" --state "DONE"
agenda-core change --task-id "agenda.md:5" --property "scheduled" "2024-01-15"
agenda-core change --task-id "agenda.md:5" --property "priority"  # removes property
agenda-core change --task-id "agenda.md:5" --add-tag work --remove-tag home
```

`--add-tag` appends ` #TAG` at the end of the line, unless the line already
carries that tag; nothing else on the line moves. `--remove-tag` removes every
`#TAG` token, whole — `#work` is not in `#work-life` — with one space beside it;
a tag the line does not carry is a no-op. Both repeat. A state is not a tag
(`--add-tag TODO` is a 400; use `--state`), a name that `#` would not read back
as itself is a 400, and so is one tag both added and removed — all checked
before anything is written. This is the tag edit for a line a person wrote:
`set --tag` replaces every tag and re-renders the line.

A `#tag` or an `@key(value)` inside inline code (`` `#x` ``, `` `@due(x)` ``) is
text, not an annotation: it is not read as one (an `@id` in code is no uid), not
removed by `--remove-tag x` or `--property key`, and does not count as carried
for `--add-tag x` or `--property key value`. A `--property` value is written exactly as given (`$` included).

A `#tag` is read only where it starts the line or follows whitespace, and ends the line or
meets whitespace or `.,;:!?)]`: a URL fragment (`x.org/#a`) and `a#b` are text, for tags and
states alike. Nor is one read inside a link's text — `[see #x](u)` and `[[note #x]]` carry no tag (D125);
a tag written right after a link is one.

Removing a property takes every `@KEY(...)` off the line with one space beside
each; every other space on the line stays, and removing one the line does not
carry changes nothing.

### `change` and `set` are not the same edit

Both can set a state or a property, and they write the line **differently on
purpose**:

- **`change` edits the text in place.** The rest of the line is left byte for
  byte as the author wrote it — property order, spacing, where the tags sit.
- **`set` re-renders the line** from the parsed task: properties sorted by key,
  `@id` written first, every tag moved to the end.

So `set --property a=1` reformats the whole line and `change --property a 1` does
not. Reach for `change` for a surgical edit to a line a person wrote, and for
`set` when the line is being rewritten anyway (`--title`, `--body`, `--line`, or
several fields at once).

The same reasoning is why `index` stamps `@id` as a text edit rather than a
re-render: an index pass must not turn into a reformat of the user's notes.

## `set` — Modify task line

Two modes: **raw line** (replace entire line) or **field-based** (modify individual fields). They are mutually exclusive.

### Raw line mode

```bash
agenda-core set --id <ID> --line <LINE>
```

```bash
agenda-core set --id "agenda.md:5" --line "- TODO New content @scheduled(2024-01-15)"
```

### Field-based mode

```bash
agenda-core set --id <ID> [--title <TEXT>] [--state <STATE>] [--property <KEY=VALUE>...] [--tag <TAG>...] [--body <BODY>]
```

| Flag | Description |
|------|-------------|
| `--title <TEXT>` | Replace task title |
| `--state <STATE>` | Replace the state word |
| `--property <KEY=VALUE>` | Add/update property (merge with existing) |
| `--tag <TAG>` | Replace all tags |
| `--body <BODY>` | Replace body content (indented lines below the task) |
| `--remove-tags` | Remove all tags from task |
| `--remove-properties` | Remove all properties from task |


```bash
# change title only
agenda-core set --id "agenda.md:5" --title "Updated text"

# change state only
agenda-core set --id "agenda.md:5" --state "DONE"

# add/update properties
agenda-core set --id "agenda.md:5" --property priority=1 --property scheduled=2024-01-15

# replace all tags
agenda-core set --id "agenda.md:5" --tag urgent --tag release

# remove all tags (keep title, state, properties)
agenda-core set --id "agenda.md:5" --remove-tags

# remove all properties
agenda-core set --id "agenda.md:5" --remove-properties

# replace body content
agenda-core set --id "agenda.md:5" --body "Updated notes"

# multi-line body (use $'...' for newlines in bash)
agenda-core set --id "agenda.md:5" --body $'line one\nline two'

# clear body
agenda-core set --id "agenda.md:5" --body ""

# remove both tags and properties
agenda-core set --id "agenda.md:5" --remove-tags --remove-properties

# combine fields
agenda-core set --id "agenda.md:5" --title "Done!" --state "DONE" --tag win --property "finished(2024-01-15)" --body "Completed with new approach"
```

If both `--line` and any field args are provided, returns `{"code": 400, "error": "Cannot use --line with field arguments..."}`.

A `--property` is `key=value` or `key(value)`, the key a word (letters, digits,
`_`) — the same for `capture`. Any other argument is a 400 and nothing is
written; it is never skipped.

### Naming the task by its `@id`

```bash
agenda-core set --uid 7 --body $'- note'   # the task wearing @id(7), wherever it is now
```

`--uid` takes the place of `--id`; giving both is a 400, and a uid no task
wears is a 404 with nothing written. An address is `path:line`, so a line
inserted above a task moves it — a client that keeps a task open while other
writes land in the same file names it by `--uid` when it has one.

### A write to a line that is not a task is refused

`set`, `set --line` and `change` check that the address still holds a task line
before writing, and answer 400 with nothing written when it does not. A stale
address used to write onto whatever line had moved into its place.

## `capture` — Add task to a file, or under a bullet

`--target` is optional. If not provided, defaults to `capture.md`. Can be a
filename (appends to file) or an **address** (adds under the bullet at that
line).

```bash
agenda-core capture --title <TEXT> [--target <TARGET> | --target-uid <UID>] [--state <STATE>] [--property <PROP>...] [--tag <TAG>...]
```

```bash
agenda-core capture --title "New task"                           # to capture.md (default)
agenda-core capture --title "New task" --target "agenda.md"      # append to file
agenda-core capture --title "Bug" --target "agenda.md" --state "TODO" --tag "bug" --property "priority(high)"
agenda-core capture --title "Buy milk" --target "agenda.md:5"    # under the bullet at line 5
agenda-core capture --title "Buy milk" --target-uid 7            # under the bullet wearing @id(7)
```

**The bullet a task is captured under need not be a task.** A client's
destination is a path of plain bullets — a year, a day, an hour — and the task
goes under the last of them, at the indent that bullet's children already use.
A target line that is no bullet at all is refused: there is nothing there for
the task to be under.

Answers `{"code":200,"message":"task captured","taskId":"agenda.md:7","task":{…}}`
— `task` is the captured task read back, its minted `uid` included.

`--target-uid` names that bullet by its `@id` instead of its address, for the
same reason `set --uid` does: a line inserted above a bullet moves it, and a
client holding the old address would write somewhere else. The two flags are
mutually exclusive, and a uid nothing wears is a 400 rather than a capture into
the default file.

## `index` — Give every task a durable id

```bash
agenda-core index                          # {"code":200,"written":12,"reassigned":1,"tasks":40,"files":6}
agenda-core index --task-id "notes.md:12"  # {"code":200,"uid":"7","written":true,"address":"notes.md:12","text":"TODO Buy milk @id(7)"}
agenda-core index --task-id "notes.md:12" --path 0.2   # the third child of the first child of that bullet
agenda-core index --uid 7 --path 1                     # the second child of the bullet wearing @id(7)
agenda-core index --file notes.md --path 3.1           # the second child of the file's fourth top-level bullet
```

`--task-id` gives **that one bullet** an id — a task line or a plain bullet: the
smallest free one, written into that line and no other, leaving every other file
alone. A bullet that already has an id answers with it and writes nothing
(`"written": false`), so asking twice is asking once. This is what a client
wants when it needs one bullet to be identifiable — to record hours against a
task, to embed a bullet from another document — and a whole-vault pass is not an
acceptable price for that.

**`--path`** names a bullet by its place in the outline instead of by its line:
`a.b.c` is child `a` of the root, then child `b` of that, then child `c`. The
root is the bullet at `--task-id`, the bullet wearing `--uid`, or the top level
of `--file` (which needs a path). Children are the bullet lines nested under a
bullet, in order; blank lines, continuation prose and fenced code are not
children. It exists because an outline editor knows where a bullet sits and
cannot know its line number — its document has no blank lines and its own
indentation. The answer carries `address` and `text` (the line without indent
and marker) so the caller can check it reached the bullet it meant **before**
trusting the id.

Writes an `@id(...)` into every task line that has none, and reissues any id two
tasks share — the normal result of copying a task line. Ids are spelled in a
bijective `1`-`9` `a`-`z` alphabet (no zero, so every number has exactly one
spelling and `z` is followed by `11`), handed out from the smallest free one, so
a gap left by a deleted task is filled.

It **rewrites every file in the vault**, so callers treat it as a deliberate act
and never a side effect of reading. Running it twice changes nothing; `written`
and `reassigned` both zero means there was nothing to record — which is what a
client checks before making a commit out of it.

`capture` also writes an id, but only in a vault that already has some:
see [Task IDs](#task-ids).

## `bullet` — One bullet, task or not

```bash
agenda-core bullet --uid 7
agenda-core bullet --address notes.md:12
# {"code":200,"bullet":{"address":"notes.md:12","uid":"7","path":"3.1",
#   "text":"first child @id(7)\ncontinuation line",
#   "body":"- TODO grandchild @id(t1)\n- second",
#   "task":null},
#  "sha256":"…"}                             # --uid only: the hash of notes.md as read
agenda-core bullet --uid nope               # {"code":200,"bullet":null}
```

With `--uid` the answer also carries `sha256`, the hash of the whole file the
bullet was read from, as `file-get` answers it: what `bullet-set
--expect-sha256` takes, from the same read as the words.

| Field | What it is |
|-------|------------|
| `address` | `path:line`, where the bullet is now |
| `uid` | its `@id(...)`, or `null` |
| `path` | its place in the file's outline, `3.1` — what `index --file <f> --path` would take, and what a client narrows onto |
| `text` | its own line without indent and marker, plus any continuation lines under it, dedented and joined with `\n`. The `@id` stays in the text |
| `body` | its subtree, from the first child bullet to the end of its block, dedented so a direct child sits at column 0; `""` when there is none |
| `task` | the task on that line, resolved as `task --task-id` would, or `null` for a plain bullet |

**A `--uid` nothing wears answers `"bullet": null` with code 200.** A source
that no longer exists is an answer — a client draws the thing pointing at it as
removed — and every client turns a `code >= 400` into an error message. An
`--address` that is not a bullet line is a 400.

## `bullet-set` — Write one bullet by its id

```bash
agenda-core bullet-set --uid 7 --text "renamed"                 # the line; the @id is kept
agenda-core bullet-set --uid 7 --body $'- child one\n  - nested'  # the subtree
agenda-core bullet-set --uid 7 --text $'first\nsecond line' --body ""   # both; "" clears the subtree
```

The write behind an embed: the caller has an id, not a line number, because the
line may have moved. `--text` is the bullet's text as `bullet` reports it — its
first line replaces the bullet line (indent and marker kept; the `@id` is put
back if the text dropped it), the rest become continuation lines. `--body` is
the subtree as `bullet` reports it, written under the bullet at the indent the
file already uses for its children, with the body's own nesting kept. A field
not given is left as it was; at least one must be. Answers the bullet re-read
from disk, in `bullet`'s shape, so what comes back is what was kept. Refused
under `--input`.

```bash
agenda-core bullet-set --uid 7 --body "- mine" --expect-sha256 <sha256>   # only over what was read; else 409
```

`--expect-sha256` is `file-set`'s compare-and-swap for a bullet: `<sha256>` is
what `bullet --uid` (or `file-get`) answered for the file the bullet is in.
When that file changed since — anywhere, not only in the bullet — or the id now
lives in another file, or no bullet wears it any more, or the file is gone,
nothing is written and the answer is a 409:
`{"code":409,"error":"notes.md changed since it was read"}` (or `"No bullet
wears id 7 any more"`). Read again, merge, write again. The hash is of the
content, so the same bytes written back meanwhile are no change; a CRLF file or
a byte-order mark is part of what is hashed. Under `--overlay --no-write` the
content compared is the overlay's, and a 409 answers no `files`. Without the
flag `bullet-set` writes over whatever is there, and an id nothing wears is a
400. Like `file-set`, the compare and the write are two steps: a write landing
between them is not seen.

## `bullet-add` — Add one child under a bullet by its id

```bash
agenda-core bullet-add --uid 7 --text '![[id:12]]'                   # last child (the default)
agenda-core bullet-add --uid 7 --text 'call the bank' --position first
agenda-core bullet-add --file journal/2026-09-26.md --text '![[id:12]]'   # a whole file: top level, at the end
# {"code":200,"bullet":{"address":"notes.md:15","uid":null,"path":"3.2",
#   "text":"![[id:12]]","body":"","task":null}}
```

How a portal is sent somewhere: one bullet line, written under the bullet
wearing `--uid`, as its first or last child. `--text` is the new bullet's text,
without indent or marker, and must be one non-empty line. The line takes the
indent the bullet's children already use (the vault's `subtaskIndent` when it
has none) and the bullet's own marker. **Last** means after the whole subtree —
past blank lines inside it and past fenced code, whatever the code looks like —
and before the blank line that ends it; **first** means before the first child
bullet, after any continuation lines. No other line is touched. Answers the new
bullet re-read from disk, in `bullet`'s shape — its `address` and `path` are
where it landed.

`--file` in place of `--uid` is for a place that is a whole file: the line is
written as `- <text>` at the top level, after the file's last line that is not
blank (trailing blank lines stay after it). The file must exist — `file-ensure`
makes one — and `--position first` is refused with it.

An unknown `--uid`, a missing `--file`, both or neither, an empty or multi-line
`--text` and a `--position` other than `first`/`last` are 400s. Refused under
`--input`.

## `search` — Every line containing a text

```bash
agenda-core search --text '![[id:7]]'
# {"code":200,"matches":[{"address":"notes.md:12","text":"- ![[id:7]]"},{"address":"sub/b.md:1","text":"- see ![[id:7]] too"}]}
```

A literal substring search over every line of every file, in vault order. Lines
inside fenced code are skipped. An empty text matches nothing. Core attaches no
meaning to the text: this is the reverse lookup for a client that has the
literal it is looking for — what references this bullet, before it is deleted.

## `search-bullets` — Every bullet holding some words

```bash
agenda-core search-bullets --text "garden bed" [--limit 50]
# {"code":200,"query":"garden bed","tooShort":false,"truncated":false,
#  "matches":[{"address":"notes.md:3","file":"notes.md","path":"0.0.0","uid":"7",
#    "text":"TODO dig the garden bed before @due(2026-10-01)",
#    "trail":[{"text":"# Projects","uid":null},{"text":"the slow **garden** plan","uid":"2"}],
#    "task":{"id":"notes.md:3","state":"TODO"},
#    "hits":[[8,14],[15,18]]}]}
```

What a person typing into a search box means: **every word** of `--text` occurs
in the bullet, in any order, **case-insensitively and with the letters as
written** — `zolw` does not find `żółw`. A `"quoted phrase"` is one word. A bullet
is its line and its continuation lines — what `bullet` answers as its `text`,
blank lines left out — so `text` is both, joined with `\n`, without marker,
indent or `@id(...)`. Fenced code is never matched, nor is the
`@id`, nor anything under a dot-directory (templates). A line outside any bullet
is a match of its own, with `path` `""` and an empty `trail`.

- `path` is `bullet`'s: child indexes from the file's top level, 0-based.
- `trail` is the ancestors, outermost first, each its own line, its `uid` and its `path` — where a client goes when a step is pressed.
- `task` is set when the line is a task.
- `hits` are `[start, end)` ranges into `text` in **UTF-16 units** — what a
  browser counts in — sorted by start: every occurrence of every word.

**Order:** the whole query as a phrase on the bullet's own line; the phrase on a
continuation line; the words apart on the own line; the words apart anywhere —
and within each, vault order. At most `--limit` (default 50) are answered;
`truncated` says more matched.

**Too short is an answer, not an error.** Below the vault's `search.minLength`
(default 3 letters, summed over the words) the answer is `"tooShort":true` with no
matches, and no file is read — so a client can search on every keystroke.

Files are narrowed by the in-process scan (a case-insensitive match of the longest word), then walked in
parallel. Measured on 2 000 files / 200 000 lines: 20–40 ms for a selective query,
~95 ms to walk every file, ~200 ms for a word on every line.

## `date` — Resolve a written date

```bash
agenda-core date --expr "next friday"   # {"code":200,"input":"next friday","date":"2026-08-21"}
agenda-core date --expr "today+3"       # {"code":200,"input":"today+3","date":"2026-08-19"}
agenda-core date --expr "not a date"    # {"code":200,"input":"not a date","date":null}
```

Touches no vault. A date already in the app's format passes through unchanged;
`today` / `today±N` resolve natively; anything else is handed to GNU `date -d`
(as argv, never a shell string). **`date: null` is a normal answer**, not an
error — the expression simply did not resolve.

Core carries no clock dependency, which is why even the offsets go out to `date`.

## `config` — The effective config

```bash
agenda-core config
# {"captureFile":"capture.md","code":200,
#  "defaultState":"TODO","doneStates":[...],"states":[...],
#  "subtaskIndent":2,"tabWidth":4,"vaultDir":"/vault"}
```

The built-in defaults with the vault's own `.agenda/config.json` applied over
them — what this run is using, which is the one question a config file that
appears to do nothing raises. Touches no tasks.

## `states` — The state vocabulary

```bash
agenda-core states
# {"done":["DONE","CANCELLED","ARCHIVED"],
#  "states":["TODO","IN_PROGRESS","DONE","NEXT","WAIT","DELEGATED","LATER","CANCELLED","ARCHIVED"]}
```

`states` is the cycle, in order; `done` is which of them are terminal. Ask this
rather than hardcoding a copy — the list has drifted from every copy of it that
has ever been written down.

## Whole files

Paths are vault-relative (`sub/notes.md`); absolute paths and `..` are refused.

```bash
agenda-core files                                     # {"code":200,"files":["a.md","sub/b.md"]} — sorted, .md only
agenda-core file-get --path notes.md                  # {"code":200,"path":"notes.md","sha256":"…","content":"..."} — verbatim; bytes that are not UTF-8 read as U+FFFD
agenda-core file-ensure --path notes.md               # same, but creates it empty when missing
agenda-core file-set --path notes.md --content "- x"  # replaces the whole file, creating it and its parents
agenda-core file-set --path notes.md                  # no --content: an empty file
agenda-core file-set --path notes.md --content "- x" --expect-sha256 <sha256>   # only over what was read; else 409
agenda-core file-set --path notes.md --content "- x" --expect-absent            # only where no file is; else 409
agenda-core file-delete --path notes.md               # removes it; a directory or a missing file is a 400
agenda-core file-move --from a.md --to b.md           # renames it and rewrites the links to it — see `file-move`
```

Two more are **binary-safe**, for content that cannot travel as an argument:
`file-put --path <p>` writes the raw bytes on stdin, and `file-bytes --path <p>`
writes a file's raw bytes to stdout. Both are how an image reaches and leaves a
vault; every other command answers JSON. Under `--input`, `file-bytes` answers the
handed-in content's bytes.

**Nothing under a dot-directory is content.** Every read of the vault — `get`,
`search`, `files`, `bullet --uid`, `index` — walks past `.agenda`, `.git` and any
other directory whose name starts with a dot. That is what lets a client keep
text there that must never be found as tasks (the web client's templates live in
`.agenda/templates/`); `file-get`/`file-set`/`file-delete` still reach such a
path when it is named.

**A splice of a file you do not hold is compare-and-swap.** `file-get` and
`file-ensure` answer `sha256`, the lowercase hex SHA-256 of `content` as UTF-8.
Hand it back as `file-set --expect-sha256`: when the file changed since — or is
gone — nothing is written and the answer is
`{"code":409,"error":"notes.md changed since it was read"}`. Read again and
splice again. Without the flag `file-set` overwrites whatever is there.

`--expect-absent` is the same guard for a file the client made itself: it writes
only where no file is, and answers `{"code":409,"error":"notes.md already
exists"}` over one made meanwhile. It and `--expect-sha256` exclude each other.

A write answers `{"code":200,"message":"file written","path":"notes.md","sha256":"…"}`
— the `sha256` of the content as it landed (with the trailing newline added), the
one `file-get` would answer next. A client keeps it as the base of its next
`--expect-sha256` without reading the file back.

A file **normalises on write**: LF endings, a trailing newline, and `U+FFFD` for
bytes that are not valid UTF-8. What is guaranteed is what matters — the number
of lines and their order never change, so a line is never lost.

## `links` — How the notes point at each other

Every markdown file with the tags written in it, and every link from one file to
another — what a graph of the vault is drawn from.

```bash
agenda-core links
# {"code":200,
#  "notes":[{"path":"c.md","tags":[]},{"path":"index.md","tags":["project"]},{"path":"notes/b.md","tags":["reading"]}],
#  "links":[{"from":"index.md","to":"Missing Note.md","resolved":false},
#           {"from":"index.md","to":"img/pic.png","resolved":true},
#           {"from":"index.md","to":"notes/b.md","resolved":true}]}
```

- **Both syntaxes, read the way Obsidian reads them.** `[label](path.md)` and
  `![alt](pic.png)` are relative to the file they are in (a leading `/` is the
  vault root; `%20` is decoded). `[[name]]`, `[[name|alias]]`, `[[name#heading]]`
  and `![[name]]` are a path from the vault root, then beside the file, then the
  shortest path in the vault ending in that name. A name with no extension is a
  note (`.md`).
- **`to` is a vault-relative path whether or not anything is there.**
  `resolved: false` is a link to a page not written yet; two notes linking to
  the same missing page name the same `to`. A resolved `to` may be any file — an
  image is an attachment, not a note, and is not in `notes`.
- **Not links:** anything with a scheme (`https:`, `mailto:`, and `id:` — a
  portal names a bullet, not a file), a link out of the vault, a file linking to
  itself, and anything inside a fence or inline code. A pair is listed once
  however many times it is written.
- **A note's `tags` are its `#tags`** — a task's state is a word, not a tag, so it
  is never among them — and a link's `#heading` is an anchor, not a tag.

## `backlinks` — Every bullet linking to a file, or to a bullet

```bash
agenda-core backlinks --path notes/target.md
# {"code":200,"path":"notes/target.md","backlinks":[
#   {"file":"index.md","address":"index.md:10","uid":null,"path":"0.0.0",
#    "text":"TODO see [[target]] soon","body":"- a child\n- another child",
#    "task":{…},"trail":[{"text":"projects","uid":null,"path":"0"},{"text":"reading list","uid":null,"path":"0.0"}]}]}
```

Each answer is a bullet in **another** file whose own text (its line and its
continuation lines) holds a link that `links` would resolve to `--path`, in
`bullet`'s shape plus `file` and `trail` — `search-bullets`' ancestors,
outermost first. **A bullet inside one already answered is not answered again**:
it is in that bullet's `body`. Fenced and inline code never count; a file
linking to itself is not a reference. Vault order. `portal` is always `false`
here.

### `--uid` — every bullet pointing at a bullet

```bash
agenda-core backlinks --uid 7
# {"code":200,"uid":"7","backlinks":[
#   {"file":"notes/other.md","address":"notes/other.md:2","path":"0.0","text":"TODO read [[id:7]] later",
#    …,"trail":[{"text":"projects","uid":null,"path":"0"}],"portal":false},
#   {"file":"notes/other.md","address":"notes/other.md:4","path":"0.1","text":"![[id:7]]",…,"portal":true}]}
```

The same shape, answering every bullet whose own text holds `[[id:7]]` — a
link to the bullet, the older inline `![[id:7]]`, or a **portal**, a bullet
that is exactly `![[id:7]]` (`portal: true`). Any file counts, the source's own
included; only the source's own subtree does not. `[[id:70]]` is another bullet.
A source that no longer exists is still pointed at: its references are
answered all the same. `--path` and `--uid` are exclusive, one required.

## `file-move` — Rename or move a file, and its links with it

```bash
agenda-core file-move --from notes/plan.md --to archive/plan-old.md --dry-run
# {"code":200,"from":"notes/plan.md","to":"archive/plan-old.md","dryRun":true,"edits":[
#   {"file":"index.md","line":7,"from":"[[plan|the plan]]","to":"[[plan-old|the plan]]"},
#   {"file":"index.md","line":8,"from":"[x](notes/plan.md#goals)","to":"[x](archive/plan-old.md#goals)"},
#   {"file":"archive/plan-old.md","line":2,"from":"[a sibling](sibling.md)","to":"[a sibling](../notes/sibling.md)"}]}
```

Moves the file (any file, an image as well as a note), creating the parent
directories, and rewrites **every link in the vault that should still land where
it did** — read with `links`' rule:

- each link that landed on `--from`, in any file, the moved one included;
- the moved file's own relative links, whose base moved with it;
- a `[[name]]` anywhere whose match the new name would take over — moving a file
  to `plan.md` at the root would otherwise make every `[[plan]]` that meant
  `notes/plan.md` mean the moved file.

A link keeps its alias, heading, title, `!` and way of being written: a wikilink
gets the shortest name that still lands there (a path when the name alone would
not), a markdown link a path relative to its file (or to the root, if it was
written with a leading `/`), `.md` left off if it was left off, and spaces and
parentheses percent-encoded outside `<…>`. A link no way of writing can keep —
a `[[name]]` to a page not written yet that another file now answers — is left
as it is. Fenced and inline code are never touched, nor are `id:` references,
which name bullets. Every other byte of every file is kept, line endings
included.

`edits` names the file where the line is **after** the move, lines 1-based,
and `from`/`to` as the whole link. `--dry-run` answers them and writes
nothing — what a client asks before "Rename and update 7 links in 4 files?".

Refused with a 400: a folder (`dir-move` moves one), a missing
`--from`, a `--to` that exists, and a path leaving the vault. The new file is
written before any link points at it and the old one is removed last, so a
failure part-way leaves the content in both places, never in neither.

## `dir-move` — Move or rename a folder, and the links into it

```bash
agenda-core dir-move --from notes --to archive/notes --dry-run
# {"code":200,"from":"notes","to":"archive/notes","dryRun":true,"edits":[
#   {"file":"index.md","line":8,"from":"[plan](notes/plan.md#goals)","to":"[plan](archive/notes/plan.md#goals)"},
#   {"file":"archive/notes/plan.md","line":1,"from":"[index](../index.md)","to":"[index](../../index.md)"}]}
```

`file-move` for every file in the folder at once: every file of every kind and
every folder under it moves, and the links are rewritten by the same rule, as if
each file had been moved to its place under `--to` — links between two files
that moved together are left alone, since they still land. `edits` has the same
shape. The folder is renamed in one step before any link is rewritten, so a
failure part-way leaves links stale, never content lost.

Refused with a 400: a file, a missing `--from`, a `--to` that exists, a `--to`
inside `--from`, and a path leaving the vault.

## `file-references` — What deleting a file would break

```bash
agenda-core file-references --path target.md
# {"code":200,"path":"target.md",
#  "files":[{"file":"index.md","bullets":[{…a backlinks answer…}]}],
#  "portals":[{"uid":"7","text":"the first bullet",
#              "references":[{"address":"index.md:12","text":"  - ![[id:7]]"}]}]}
```

- `files`: every other file with a link landing on `--path` (`links`), and under
  each the bullets in it that link (`backlinks`' shape) — none when the link is
  in prose.
- `portals`: every bullet in `--path` wearing an `@id` that a line elsewhere
  shows — a portal `![[id:7]]` or a reference inside a sentence — with those
  lines (`search`'s shape). A reference inside `--path` itself is not listed:
  it goes with the file.

## `resolve-link` — Where one written link lands

```bash
agenda-core resolve-link --from index.md --link '[[target|alias]]'   # {"code":200,"to":"notes/target.md","resolved":true}
agenda-core resolve-link --from notes/a.md --link '[x](../b.md)'      # {"code":200,"to":"b.md","resolved":true}
agenda-core resolve-link --from index.md --link '[[Not Yet]]'         # {"code":200,"to":"Not Yet.md","resolved":false}
```

The rule `links` reads a vault with, asked of one link: what a client calls when
a link is pressed. `--from` is the file the link is written in. A link that names
no file — a web address, a portal, text that is not a link — is a 400.

## Error handling

All errors are returned as JSON to stdout — nothing is written to stderr and the process never exits with a non-zero code or panic, except `file-bytes` (below). A command line the CLI cannot read — an unknown subcommand or flag, a missing value — is a `400` too; only `--help` and `--version` print text.

Error response format:

```json
{"code": 400, "error": "description of what went wrong"}
```

Every command returns exactly one JSON object (success or error). Clients should check the `code` field:
- `200` — success (additional fields vary by command)
- `400` — refused (the `error` field describes the problem)
- `404` — `change`/`set --uid` naming an id no task wears; nothing written
- `409` — a compare-and-swap that lost (`--expect-sha256`, `--expect-absent`); read again
- `500` — `get` could not read the vault

`search-bullets` with a word too long to search for is a `400`, the input's fault like any other refusal (it was a `500` before 2026-12-13).

A query that cannot be read says where: `query error at position 4: …`, the
0-based character the parser stopped at (the input's length when it ran out).

This applies to every command. The two binary ones are the exception that proves it: `file-put` answers JSON, and `file-bytes` writes the file's bytes and nothing else — when it cannot read the file it writes the reason to stderr and exits 1, the one non-zero exit.

## Output format

Notes on the fields, each of which has caught a client out:

- **`title`** is the text with the state, tags and properties lifted out;
  **`raw`** is the line exactly as it sits in the file.
- **`body`** is the text below the task line, dedented so a direct child sits at
  0. It is filled by `--task-id` or `--include-body`, and is `""` otherwise —
  at every node of an `--include-children`/`--include-ancestors` tree too.
- **`parent`** is set in list output too: the nearest task among the bullet's
  ancestors, plain bullets in between stepped over.
- **One outline rule** decides parent, children, body, a bullet's `path`, `text`
  and `body`, search's `trail`, and where `capture --target` inserts a subtask.
  A bullet's parent is the nearest bullet above it still open, and only a
  bullet closes: one at the same or a smaller indent ends a bullet's subtree.
  Any other line — prose, a heading, a fence, at any indent, even column 0 — is
  the nearest open bullet's text or body (C10), so `- TODO A` / `## B` /
  `  - TODO B` makes `## B` A's text and `B` A's child; lines before the first
  bullet are nobody's. A subtree ends after its last line of content; blank
  lines after it are the file's, and a subtask is inserted before them. A
  bullet's `text` runs to its first child, across blank lines. A file with an
  unbulleted line at column 0 after a bullet is no outline to the clients, which
  draw it as markdown; core still reads it this way.
- **Fenced code blocks are not outline.** Their lines are never tasks, never
  end a body or a subtree whatever their indent;
  blank lines don't end a subtree either. A fence that is never closed is not a
  fence.
- **`uid`** is present only on an indexed task, and is omitted entirely
  otherwise — it is not `null`.
- A **tab counts as two spaces** when indentation is measured.

Task object (in list/filtered output — no children, no body):

```json
{
  "id": "agenda.md:5",
  "title": "Buy groceries",
  "raw": "- TODO Buy groceries @scheduled(2024-01-15) #bug",
  "state": "TODO",
  "tags": ["bug"],
  "properties": {"scheduled": "2024-01-15"},
  "body": "",
  "parent": null,
  "children": []
}
```

Task object (via `--task-id` — with full child tree and body):

```json
{
  "id": "agenda.md:5",
  "title": "Buy groceries",
  "raw": "- TODO Buy groceries @scheduled(2024-01-15) #bug",
  "state": "TODO",
  "tags": ["bug"],
  "properties": {"scheduled": "2024-01-15"},
  "body": "- DONE Subtask\nSome note text",
  "parent": null,
  "children": [
    {
      "id": "agenda.md:6",
      "title": "Subtask",
      "raw": "  - DONE Subtask",
      "state": "DONE",
      "tags": [],
      "properties": {},
      "body": "",
      "parent": "agenda.md:5",
      "children": []
    }
  ]
}
```

Mutations return a `code` field:

- `200` on success, with command-specific fields (e.g., `"message"`, `"task"`, `"taskId"`, `"newLine"`)
- `400` on failure, e.g.: `{"code": 400, "error": "Invalid state: XYZ"}`
- `409` when `file-set --expect-sha256` or `bullet-set --expect-sha256` finds the file changed since it was read (or the bullet gone), or `--expect-absent` finds one there

All errors — I/O failures included — use this JSON format. No panics, no stderr-only messages, no non-zero exit codes.
