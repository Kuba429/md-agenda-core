## Test Case

A tree node's `body` follows `--include-body` like a listed task's: `""`
without it, at every node — the root, a child, an ancestor.

### assumptions
* `get --query tag:pick --include-ancestors`: the ancestor `parent` and the child carry `body` `""`
* `get --query state:TODO --include-children`: `parent` and its child carry `""`
* the same two with `--include-body`: `parent` carries `parent prose` and its child line, the child `child prose`

- TODO parent
    parent prose
    - NEXT child #pick
        child prose
