## Test Case: a flush heading under a bullet is that bullet's text (C10, D122)

Expected: `## B` is `A`'s text, so `B` is `A`'s child (path `0.0`) and `A`'s body is
`## B\n  - TODO B` (a flush line keeps the rest indented). A subtask captured under `A` lands after `B`.

- TODO A
## B
  - TODO B
