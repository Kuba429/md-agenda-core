- #TODO a task
    - a plain bullet under it
- a plain bullet

```
- #TODO inside a code block
```

# Test Case
## Asking for a task by an address that holds none
### get --task-id on a task
* answers the task
### get --task-id on a plain bullet
* answers `{"task": null}` — a bullet is not a task, and a task with state `""` is a lie a client cannot detect
### get --task-id on a line inside a code block
* answers `{"task": null}`
### get --task-id on a file that does not exist, or a line past its end
* answers `{"task": null}`
### task --uid for an id nothing wears
* answers `{"task": null}`, as `bullet --uid` does — a read of something gone is drawn, not an error
### task with both --task-id and --uid, or neither
* refused with a 400
