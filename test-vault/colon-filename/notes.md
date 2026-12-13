## Test Case

A task address is `path:line`, split on the **last** `:` — a file named
`2026-10-17 10:00.md` (a time in its name) is a file like any other.

### assumptions
* `get` answers both tasks of `2026-10-17 10:00.md`, ids `2026-10-17 10:00.md:1` and `:2`
* `task --task-id "2026-10-17 10:00.md:1"` answers the task with its child
* `change --task-id "2026-10-17 10:00.md:2" --state DONE` writes `- DONE write the notes`
* `backlinks --path "2026-10-17 10:00.md"` finds the bullet below
* `task --task-id "2026-10-17 10:00.md"` (no line) answers 400

- see [[2026-10-17 10:00]]
