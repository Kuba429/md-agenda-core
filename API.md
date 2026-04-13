# External API (CLI)

The `md-agenda-core` CLI provides a command-line interface for managing tasks. All commands output JSON.

## Environment Variables

| Variable | Description | Required |
|----------|-------------|----------|
| `AGENDA_VAULT_DIR` | Path to the vault directory containing markdown files | Yes |
| `AGENDA_DEFAULT_FILE` | Default file for new tasks (optional, defaults to `agenda.md`) | No |

## Usage

```bash
agenda-core [COMMAND] [FLAGS]
```

## Commands

### `get`

Get tasks, groups, or task information.

```bash
agenda-core get [FLAGS]
```

**Flags:**
- `--group <PROPERTY>` - Group tasks by any property
  - `scheduled` - Group by scheduled date (alias for date)
  - `priority` - Group by priority
  - `tag` - Group by tags
  - Any custom property name (e.g., `due`, `project`, etc.)
- `--task-id <ID>` - Get specific task by ID (format: `filename:line`)
- `--next-state <STATE>` - Get the next state after current state
- `--previous-state <STATE>` - Get the previous state before current state
- `--parent-of <ID>` - Get parent task of given task ID
- `--tag <TAG>` - Filter tasks by tag (e.g., `bug`, `feature`)
- `--property <KEY>=<VALUE>` - Filter tasks by property with specific value
  - Use format `key=value` (e.g., `scheduled=2024-01-15`, `priority=high`)
- `--exclude-state <STATE> [<STATE>...]` - Exclude tasks with specified state(s)
- `--state <STATE> [<STATE>...]` - Filter tasks to only include specified state(s)
- `--sort <CRITERIA> [<CRITERIA>...]` - Sort tasks by criteria (in order of priority)
  - `state` - Sort by task state
  - Property names (e.g., `scheduled`, `priority`, `due`)
  - Multiple criteria: if first is equal, compare using second, etc.
- `--ancestors` - Replace each task with its root ancestor
  - Each task is replaced with the root task of its ancestry tree
  - The root task includes all children in the tree
- `--include-children` - Include all children of matched tasks in the tree
  - Children are collected AFTER tasks are filtered by any given filter
  - All children are included regardless of their state
  - Builds complete children tree for each task

**Examples:**

```bash
# Get all tasks (sorted by scheduled date, then priority)
agenda-core get

# Get tasks grouped by scheduled date
agenda-core get --group scheduled

# Get tasks grouped by priority
agenda-core get --group priority

# Get tasks grouped by custom property
agenda-core get --group project

# Get specific task
agenda-core get --task-id "agenda.md:5"

# Get next state after TODO
agenda-core get --next-state "TODO"

# Get previous state before DONE
agenda-core get --previous-state "DONE"

# Get parent of task
agenda-core get --parent-of "agenda.md:10"

# Filter tasks by tag
agenda-core get --tag "bug"

# Filter tasks by property with specific value
agenda-core get --property "scheduled=2024-01-15"
agenda-core get --property "priority=high"

# Exclude tasks with specific state(s)
agenda-core get --exclude-state DONE
agenda-core get --exclude-state DONE CANCELLED

# Filter tasks by specific state(s)
agenda-core get --state IN_PROGRESS
agenda-core get --state TODO IN_PROGRESS

# Combine multiple filters
agenda-core get --tag "bug" --property "priority"
agenda-core get --exclude-state DONE --tag "feature"
agenda-core get --exclude-state DONE CANCELLED --tag "bug" --property "scheduled"

# Sort tasks
agenda-core get --sort state
agenda-core get --sort priority
agenda-core get --sort scheduled
agenda-core get --sort priority state
agenda-core get --sort state scheduled

# Get task with ancestry tree
agenda-core get --task-id "nested.md:5" --ancestors

# Get tasks with ancestry tree for all tasks matching filter
agenda-core get --tag "bug" --ancestors
```

---

### `add`

Add a new task.

```bash
agenda-core add --content <CONTENT> [--task-id <PARENT_ID>]
```

**Flags:**
- `--content <TEXT>` (required) - Task content text
- `--task-id <ID>` (optional) - Parent task ID for subtask

**Examples:**

```bash
# Add top-level task
agenda-core add --content "Buy groceries"

# Add subtask
agenda-core add --content "Buy milk" --task-id "agenda.md:5"
```

---

### `change`

Change task state or properties.

```bash
agenda-core change --task-id <ID> [--state <STATE>] [--property <KEY> [VALUE]]
```

**Flags:**
- `--task-id <ID>` (required) - Task ID to modify
- `--state <STATE>` (optional) - New state (TODO, IN_PROGRESS, DONE, NEXT, WAIT, LATER)
- `--property <KEY> [VALUE]` (optional) - Property key with optional value
  - If VALUE is provided: set/update property
  - If VALUE is omitted: remove property

**Examples:**

```bash
# Change task state
agenda-core change --task-id "agenda.md:5" --state "DONE"

# Set property
agenda-core change --task-id "agenda.md:5" --property "scheduled" "2024-01-15"

# Remove property
agenda-core change --task-id "agenda.md:5" --property "priority"

# Change state and set property
agenda-core change --task-id "agenda.md:5" --state "IN_PROGRESS" --property "scheduled" "2024-01-20"
```

---

### `set`

Set a task line directly (raw replacement).

```bash
agenda-core set --id <ID> --line <LINE>
```

**Flags:**
- `--id <ID>` (required) - Task ID
- `--line <LINE>` (required) - New line content

**Examples:**

```bash
# Replace task line entirely
agenda-core set --id "agenda.md:5" --line "- New task content #TODO @scheduled(2024-01-15)"
```

---

### `backlinks`

Generate backlinks for all tasks.

```bash
agenda-core backlinks [TARGET]
```

**Arguments:**
- `target` (optional) - Generate backlinks only for specific target file

**Examples:**

```bash
# Generate backlinks for all files
agenda-core backlinks

# Generate backlinks for specific target
agenda-core backlinks "target.md"
```

---

### `capture`

Append a new task to a target markdown file.

```bash
agenda-core capture --content <TEXT> --target <TARGET> [--state <STATE>] [--property <PROPERTY>...] [--tag <TAG>...]
```

**Flags:**
- `--content <TEXT>` (required) - Task content text
- `--target <TARGET>` (required) - Target file path (format: `file.md` or `file.md::bullet::path`)
- `--state <STATE>` (optional) - Task state (TODO, IN_PROGRESS, DONE, NEXT, WAIT, LATER)
- `--property <PROPERTY>` (optional) - Property in `key=value` or `key(value)` format
  - Multiple properties can be provided
- `--tag <TAG>` (optional) - Tag to add to the task
  - Multiple tags can be provided

**Output Format:**
Task is formatted as: `* #STATE CONTENT @prop(key) #TAG`

**Examples:**

```bash
# Add task to file (appended at end)
agenda-core capture --content "New task" --target "agenda.md"

# Add task with state
agenda-core capture --content "Important task" --target "agenda.md" --state "IN_PROGRESS"

# Add task with tags
agenda-core capture --content "Feature task" --target "agenda.md" --tag "feature"

# Add task with multiple tags
agenda-core capture --content "Bug fix" --target "agenda.md" --tag "bug" --tag "urgent"

# Add task with properties
agenda-core capture --content "Task with due date" --target "agenda.md" --property "scheduled(2024-01-15)"

# Add task with state, tags, and properties
agenda-core capture --content "Project task" --target "agenda.md" --state "IN_PROGRESS" --tag "feature" --property "priority(high)"
```

---

## Output Format

All commands return JSON. Successful responses include `"code": 200`:

```json
{"code":200,"message":"task added"}
```

Task data is returned as:

```json
{
  "task": {
    "content": "Buy groceries",
    "state": "TODO",
    "nest_level": 0,
    "tags": ["bug"],
    "body": "- Buy groceries #TODO @scheduled(2024-01-15) #bug",
    "id": "agenda.md:3",
    "parent": null,
    "children": [],
    "properties": {"scheduled": "2024-01-15"}
  }
}
```

Grouped tasks:

```json
{
  "2024-01-15": [
    {"id": "agenda.md:3", "content": "Task 1", ...},
    {"id": "agenda.md:5", "content": "Task 2", ...}
  ]
}
```

Tasks with ancestry:

```json
{
  "tasks": [
    {"id": "nested.md:3", "content": "Root task", "children": [...], ...},
    {"id": "nested.md:4", "content": "Child task", "children": [...], ...},
    {"id": "nested.md:5", "content": "Grandchild task", "children": [...], ...}
  ]
}
```

With `--ancestors` flag, child tasks are replaced with their root:

```json
{
  "tasks": [
    {"id": "nested.md:3", "content": "Root task", "children": [{"id": "nested.md:4", "content": "Child task", ...}], ...}
  ]
}
```

## Error Handling

Errors return non-200 code or error messages:

```json
{"code":400,"error":"Invalid line number"}
```

## Task IDs

Task IDs use format `<filename>:<line>`:
- `agenda.md:5` - Line 5 in agenda.md
- `notes.md:10` - Line 10 in notes.md

## State Values

Valid states (cycle order): TODO → IN_PROGRESS → DONE → NEXT → WAIT → LATER → TODO