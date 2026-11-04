- TODO Plan the trip @scheduled(2026-10-12) @priority(A)
- TODO Pack the #work bag #home @id(c2)
- TODO Water plants #garden #daily #garden
- TODO Fix the #work-life balance

## Test Case

`change --add-tag` / `--remove-tag` edit one tag on the line and leave every
other byte where it was — the menu act R15 asks for, where `set` would
re-render the line.

### assumptions
* `--add-tag travel` on line 1 appends ` #travel` after the properties, which stay where they were
* `--remove-tag work` on line 2 takes `#work` out of the middle with the space before it
* `--remove-tag garden` on line 3 removes both `#garden` tokens
* `--add-tag home` on line 2, which already carries it, leaves the line as it is and answers the task
* `--remove-tag work` on line 4 leaves `#work-life`: a tag is matched whole
* `--remove-tag absent` is a no-op
* `--add-tag TODO` (a state), `--add-tag "a b"` (not a tag name) and the same tag added and removed are refused, and nothing is written
