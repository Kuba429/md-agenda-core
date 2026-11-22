## Test Case: a fence at column 0 under a bullet is that bullet's text (C10, D122)

Expected: the fence and the bullet-looking line inside it are `A`'s body, `B`'s line indented as written; `B` is
`A`'s child (path `0.0`), and the code's `- TODO not a task` is no task.

- TODO A
```
- TODO not a task
```
  - TODO B
