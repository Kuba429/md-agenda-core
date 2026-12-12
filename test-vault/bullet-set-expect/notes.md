## Test Case

`bullet-set --expect-sha256 <hash>` writes the bullet wearing `--uid` only while
the file it is in is the file that was read: `<hash>` is the `sha256` `file-get`
(or `bullet --uid`) answered for it. A file that changed since, a bullet that
moved to another file or is gone, answers file-set's 409 and nothing is
written. Without the flag `bullet-set` is unchanged. The expected answers are in
`bullet_set_expect_scenario` in `integration_tests.rs`.

- Source @id(s1)
  - first child
  - second child
- another note
