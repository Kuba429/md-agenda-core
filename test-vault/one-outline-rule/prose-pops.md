## Test Case: a non-bullet line pops every ancestor at its indent or deeper

Expected: the flush-left prose ends `A`'s subtree: `B` has no parent and `A` no
children. The indented prose under `C` pops only `C1`, so `C2` is `C`'s child,
not `C1`'s.

- A #TODO
flush prose
  - B #TODO
- C #TODO
  - C1 #TODO
  between the children
    - C2 #TODO
