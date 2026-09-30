## Test Case

`file-references --path target.md` answers what deleting `target.md` would
break: every file linking to it, with the bullets that do, and every portal or
inline reference elsewhere to a bullet it holds. `file_references_scenario` in
`integration_tests.rs` holds the answer.

A paragraph linking [[target]] outside any bullet.

- a bullet linking [the target](target.md)
- a portal to its first bullet:
  - ![[id:7]]
