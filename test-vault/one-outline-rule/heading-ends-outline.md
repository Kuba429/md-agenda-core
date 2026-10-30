## Test Case: a heading ends the outline, whatever its level

Expected: `## B` ends the subtree of `A`, so `A` has no children and no body, `B`
has no parent, `B` is the file's second top-level bullet (path `1`), and a subtask
captured under `A` lands right below it, above the heading.

- A #TODO
## B
  - B #TODO
