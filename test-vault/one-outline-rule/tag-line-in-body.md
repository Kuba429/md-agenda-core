## Test Case: a line opening with a tag is no heading

Expected: `#later follow up` is part of `A`'s body, `A1` is still `A`'s child, and a
subtask captured under `A` lands after `A1`, at the end of `A`'s subtree.

- A #TODO
  #later follow up
  - A1 #TODO
- Z #TODO
