## Test Case: a blank line inside a bullet's text is kept (D123)

Expected: `note`'s body is `first line\n\nlater prose`; writing it back with
`set --body` keeps the blank line, with the text around it indented.

- TODO note
  first line

  later prose
- TODO next
