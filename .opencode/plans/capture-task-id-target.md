# Plan: Capture command — support task ID as target

## Goal
When `capture --target` receives a task ID (e.g. `agenda.md:5`), add the new task as a child/subtask of that task. When it receives a plain filename (e.g. `agenda.md`), append to file (current behavior).

## Changes

### 1. `src/task.rs` — `task_capture` function (lines 697-763)

Replace the current implementation. The new logic:

1. Build task line string (state, content, properties, tags) — **unchanged**
2. Check if `target` contains `:` → task ID mode
   - Extract filename and line number via `task_filename_get` / `task_line_get`
   - Validate parent exists: check that `parent_line_nr > 0` and `parent_line_nr <= lines.len()`
   - Validate it's a real task: check `has_state(parent_line)` 
   - Determine parent indent level, compute subtask indent (+2 spaces)
   - Find insertion point (same algorithm as `task_add` lines 567-584)
   - Prepend indentation spaces to task line
   - Insert line, write file, return `filename:insert_idx+1` as new task ID
   - Return error if parent not found or not a task
3. If no `:` → file mode (current behavior, unchanged)

### 2. `API.md` — Capture section

Update docs to note that `--target` can be either:
- A filename: appends task to end of file (current)
- A task ID: inserts as subtask under that task (new)

Add example:
```bash
agenda-core capture --content "Buy milk" --target "agenda.md:5"  # as subtask of line 5
```

### 3. Tests

#### Unit test in `src/task.rs`
Add test `test_task_capture_to_file` and `test_task_capture_to_task_id` under `#[cfg(test)]` — verify that the function correctly:
- Appends to file (existing behavior)
- Detects task ID vs filename
- Returns error for invalid task ID

#### Test vault file
Create `test-vault/test-capture-subtask.md` with a parent task to test against.

#### Integration test
Add a test in `src/integration_tests.rs` that:
- Captures to a file target (existing behavior)
- Captures to a task ID target (new behavior)
- Verifies invalid task ID returns error

## Validation
- Parent must exist (line number within file bounds)
- Parent must be a task (has state tag)
- Returns `Err` for invalid task IDs or non-task targets