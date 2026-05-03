# Refactor: Task Parsing & API Field Overhaul

## Design Decisions

1. **Single parser** replaces both `task_get_from_lines` and `get_task_children`. Bulk lists get `children: []`. Only `--task-id` resolves full recursive subtree.
2. **Body boundaries**: strictly indentation-based. Greater indent than task bullet = in body. Equal or less = boundary. Headings terminate naturally via indent rule.
3. **Tab = 2 spaces**, configurable later via `AgendaConfig`.
4. **Only state-tagged bullets become Task children**. Non-bullet lines are body text only.
5. **Fields**: remove `content`, `nest_level`. Add `title` (cleaned text), `raw` (original line), `body` (multiline text below, original indentation preserved).
6. **`--content` → `--title`** everywhere (CLI flags, API docs, internal code). TODO for future `--body` filter.
7. **`--include-children`, `--include-ancestors`, `--parent-of`**: neutered temporarily, return empty/null, with TODO comments explaining why and that they need reimplementation.
8. **Remove `--group`** and all grouping code/tests. Keep `tasks_group_by_filename` (internal).
9. **Remove `group_by`, `group_by_multi`, `TaskIndex`** from utils.
10. **Pipeline**: grep → partial parse (id, title, raw, state, tags, properties, parent) → filter → full parse (body, children) only for `--task-id`.
11. **`parent`**: computed cheaply in bulk lists (scan backward for less-indented task bullet).
12. **Mutations**: return `{"code": 200, "message": "..."}`. Clients re-query.
13. **`add`, `capture`, `set`**: rename `--content` → `--title`.

---

## Task Units (Sequential)

### Task 1: Update `Task` struct & `Task::from_string`

- Remove `content` field, remove `nest_level` field
- Add `title` field (same as old `content` value — cleaned task text)
- Add `raw` field (original bullet line verbatim)
- Change `body` field: currently stores raw single line → temporarily keep as raw single line, will be updated in Task 5
- Update `Task::from_string` to populate `title` and `raw`
- Update tag/property extraction to work with `raw` instead of `body`
- Update all tests that reference `content` or `nest_level`

### Task 2: Remove grouping system

- Remove `--group` flag from `Get` struct in `cli.rs`
- Remove `handle_get_grouped` function
- Remove grouping dispatch in `handle_get`
- Remove from `task.rs`: `tasks_group_date`, `tasks_group_tag`, `tasks_group_by_date_and_tag`, `tasks_group_by_property`, and all their tests
- Remove from `utils.rs`: `group_by`, `group_by_multi`, `filter_tasks` if unused
- Remove `TaskIndex` from `utils.rs` (dead code, references `children`)
- Keep `tasks_group_by_filename` in `task.rs` (used internally by `repository.rs`)
- Update `API.md`: remove `--group` documentation

### Task 3: Rename `--content` → `--title` across CLI & API

- `Get` struct: `content` field → `title`
- `add`, `capture`, `set` commands: `--content` flag → `--title`
- `handle_get_filtered_tasks`: rename `content` param → `title`, rename `tasks_filter_by_content` → `tasks_filter_by_title`
- Update `tasks_filter_by_content` in `task.rs` → `tasks_filter_by_title`, search `title` field instead of `content`
- Update all tests referencing `--content` or `content` filter
- Update `API.md`: `--content` → `--title`
- Add TODO comment where `--body` filter should be added in the future

### Task 4: Remove dead utils

- Remove `group_by`, `group_by_multi` from `utils.rs` (only used by deleted grouping)
- Remove `TaskIndex` from `utils.rs` (dead code)
- Remove unused imports from `task.rs` and `utils.rs`
- Verify build compiles

### Task 5: Implement body parsing (new parser core)

- New function: `parse_task_body(task_id, file_lines) -> String`
  - Starting from the task line, scan forward
  - Collect all lines with indent > task line indent (tabs = 2 spaces, configurable)
  - Stop when indent <= task indent, or end of file
  - Return joined string as `body`
- In partial parse flow (`Task::from_string` / bulk list): set `body` to empty string `""`
- In full parse flow (`--task-id`): call `parse_task_body` and populate `body`

### Task 6: Implement new child resolution (full parse)

- New function: `resolve_task_tree(config, task_id) -> Task`
  - Read file lines
  - Parse task line → partial Task (id, title, raw, state, tags, properties)
  - Call `parse_task_body` → set `body`
  - Within body, find child task lines: deeper-indented bullets with state tags
  - For each child: recursively call `resolve_task_tree`
  - Set `parent` on each child
  - Set `children` on parent
  - Return full Task with populated `body`, `children`, `parent`
- Tab handling: count tab as 2 spaces (configurable later)
- Only state-tagged bullet lines become children

### Task 7: Replace old parsing pipeline

- `repository.rs`: partial parse flow returns Task with `body: ""`, `children: []`, `parent` computed cheaply (backward scan)
- `cli.rs`: `--task-id` calls `resolve_task_tree` → full Task with body, children, parent
- Remove `task_get_from_lines` function (replaced by partial parse + `resolve_task_tree`)
- Remove `get_task_children` function (replaced by `resolve_task_tree`)
- Remove `get_task_ancestors` function (neutered, TODO)
- Wire up `--parent-of` to return null with TODO

### Task 8: Compute `parent` cheaply in bulk lists

- New function: `compute_parent(task_id, file_lines) -> Option<String>`
  - Starting from task line, scan backward
  - Find nearest less-indented bullet line with a state tag
  - Return its id as parent, or None
- Call during partial parse in `repository.rs`

### Task 9: Neuter `--include-children`, `--include-ancestors`, `--parent-of`

- `--include-children`: leave `children: []`, add TODO comment
- `--include-ancestors`: leave `parent: null`, no ancestor wrapping, add TODO comment
- `--parent-of`: return null, add TODO comment
- Each TODO should explain: "Temporarily neutered during parsing refactor. Needs reimplementation using new body-based parser."

### Task 10: Update mutation commands to use new fields

- `task_add`: rename `content` param → `title` in internal handling
- `task_change_state`: operates on single line, verify it works with `raw` field
- `task_change_property`: same
- `set --line`: updates `raw` field
- `set --title`: replaces title portion in `raw`, updates `title`
- `change` command: return `{"code": 200, "message": "..."}` format instead of returning Task object (or keep returning Task — decide per command)

### Task 11: Update `API.md`

- Add "Recent Changes" section documenting all field changes
- Update Task JSON example: `content` → `title`, add `raw`, `body` now multiline, remove `nest_level`
- Remove `--group` documentation
- Rename `--content` → `--title` everywhere
- Document current status of `--include-children`, `--include-ancestors`, `--parent-of` (temporarily returning empty)

### Task 12: Clean up tests

- Remove all grouping-related tests
- Update `content` → `title` in remaining tests
- Remove `nest_level` assertions
- Add tests for new body parsing
- Add tests for new child resolution (`resolve_task_tree`)
- Add test for `compute_parent`
- Verify all integration tests pass