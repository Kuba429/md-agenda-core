## Test Case

`file-move` moves a file and rewrites every link that landed on it, keeping each
link's alias, heading and way of being written. `file_move_scenario` in
`integration_tests.rs` moves this vault's plan two ways and reads the files back.
`dir-move` moves the `notes` folder the same way, as one move of each file in it.

- see [[plan]], [[plan|the plan]] and [[notes/plan#goals]]
- embedded ![[plan]] and [plan](notes/plan.md#goals) and [bare](notes/plan)
- `[[plan]]` in code stays, [[topic]] is a topic, ![[id:3]] is a portal

```
[[plan]]
```
