## Test Case

`backlinks --uid 7` answers every bullet outside bullet 7's own subtree whose
own text holds `[[id:7]]` — a link, an old inline `![[id:7]]`, or a portal (a
line that is exactly `![[id:7]]`, marked `portal: true`). `[[id:70]]` is another
bullet, code does not count, and a bullet under one already answered is in its
body. The expected answer is in `bullet_backlinks_scenario` in
`integration_tests.rs`.

- the source @id(7)
  - a child pointing back at [[id:7]] is inside the source
- a sibling linking [[id:7]] here
