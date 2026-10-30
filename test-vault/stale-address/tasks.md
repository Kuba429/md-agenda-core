* #TODO first task
    - a plain bullet under it
* #TODO second task @id(s2)
    - its note

# Test Case
## Writing to an address that no longer holds a task
### set on a line that is not a task
* refused, and the file is left exactly as it was — a client holding a stale `path:line` must not write a task body into someone else's bullet
### change on a line that is not a task
* refused the same way
### set by uid
* `set --uid s2` writes the task wearing `@id(s2)`, wherever it is now
### change by uid
* `change --uid s2` edits the task wearing `@id(s2)` in place, the same way
### a change is one write
* `change --uid s2 --state X --property k v` writes both edits or neither — never the state alone
