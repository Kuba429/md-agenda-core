## Test Case

An overlay is the vault directory with some files' content handed in instead
(`--overlay`), and `--no-write` runs a write command into it.

The overlay used by the tests holds `notes.md` as:

```
- kept on disk #TODO @id(k1)
- typed in the browser #TODO @id(t1)
- a portal source, edited @id(p1)
  - its child
```

and a file that exists only in the overlay, `fresh.md`:

```
- born in memory #TODO
```

### reads
* `get --query state:TODO` finds `kept on disk`, `typed in the browser` and
  `born in memory`, and not `dropped by the overlay`, which is only on disk
* `search-bullets --text dropped` finds nothing; `--text typed` finds the
  overlay's line
* `bullet --uid p1` answers the overlay's text
* `files` lists `fresh.md` beside `notes.md` and this file

### no-write
* `set --uid k1 --state DONE --no-write` leaves this folder byte for byte as it
  was and answers `files["notes.md"]` with `before` equal to this file's disk
  content and `after` holding the DONE state
* `change --uid t1 --state DONE --no-write` answers a `before` equal to the
  overlay's content
* `capture --no-write` into a missing file answers `before: null`
* `capture --no-write` answers the captured task, read back in the same command
* `index --task-id` twice, the second with the first's `after` overlaid, hands
  out two different ids
* `--no-write` with `file-move`, `file-set` or a whole-vault `index` is refused,
  and nothing is written
* `--overlay` with `--input` is refused
