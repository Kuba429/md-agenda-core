* #TODO parent
  * #TODO child
* #TODO top_level
* plain bullet, not a task
  * #TODO orphan_child

## Test Case: resolve the parent task of a child (`get --parent-of`)
### assumptions
* `--parent-of file.md:2` returns the task at line 1 (parent)
* `--parent-of file.md:3` returns null — top-level task has no parent
* `--parent-of file.md:5` returns null — the enclosing bullet at line 4 is not a task, and non-task bullets never count as parents
