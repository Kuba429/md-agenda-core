## Test Case: one way in for "where is this id now"

Expected: `bullet --uid 5` answers the plain bullet here (a.md comes first), while
`task --uid 5` answers the task in b.md. The fenced task wearing 6 and the id 7
quoted in inline code are nobody's: 6 and 7 answer b.md's tasks. 9 answers nothing.

- plain @id(5)
  ```
  - #TODO fenced @id(6)
  ```
- #TODO quoted `@id(7)` in code
