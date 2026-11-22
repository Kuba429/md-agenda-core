## Test Case: a non-bullet line closes nothing, whatever its indent (C10, D121, D122)

Expected: the flush-left prose is `A`'s text, so `B` is `A`'s child. The prose under
`C1` indented less than `C1`'s text is still `C1`'s, so `C2` is `C1`'s child.

- TODO A
flush prose
  - TODO B
- TODO C
  - TODO C1
  between the children
    - TODO C2
