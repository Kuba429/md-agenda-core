## Test Case: a heading indented under a bullet is its text (D120)

Expected: `## Plan` is no row of its own: `step` is `A`'s first child (path `0.0`),
and `A`'s body is `## Plan\n- TODO step`.

- TODO A
  ## Plan
  - TODO step
