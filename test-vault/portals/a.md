- Project @id(p1)
  - first child @id(c1)
    continuation line
    - grandchild #TODO @id(t1)
  - second child
- ![[id:c1]]

# Test Case: a bullet resolves by uid, with its text and subtree
### assumptions
* `bullet --uid c1` answers address `a.md:2`, path `0.0`, text `first child @id(c1)` + newline + `continuation line`, body `- grandchild #TODO @id(t1)`
* `bullet --uid p1` answers path `0`, text `Project @id(p1)`, body with the two children and the grandchild nested under the first, dedented so `- first child @id(c1)` is at column 0
* `bullet --uid t1` carries a `task` (it is a task line); `c1` carries `task: null`
* `bullet --uid zz` answers `bullet: null` — a source that does not exist is an answer, not an error
* `search --text` with the reference to c1 (bang, double brackets, id:c1) finds `a.md:6` only; the one to p1 finds `sub/b.md:1`; a reference inside a fenced block is not found
