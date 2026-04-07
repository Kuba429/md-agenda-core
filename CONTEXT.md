# md-agenda-core Codebase Context

## Overview

A Rust CLI tool for managing tasks in markdown files. Provides task tracking, state management, and backlink generation for a personal knowledge management system.

## Project Structure

```
src/
├── main.rs       # Entry point, calls get_output() and prints JSON
├── lib.rs        # Module exports
├── cli.rs        # CLI argument parsing and command dispatch
├── task.rs       # Task model, parsing, state management, CRUD operations
├── grep.rs       # Wrapper around ripgrep for finding tasks in vault
├── fs_utils.rs   # File system utilities (read/write lines)
└── backlinks.rs  # Wiki-style [[link]] backlink generation (has tests)
```

## Key Concepts

### Task Model (`task.rs`)
- **ID format**: `"filename:line_number"` (e.g., `"agenda.md:42"`)
- **States**: `#TODO`, `#IN_PROGRESS`, `#DONE`, `#NEXT`, `#WAIT`, `#LATER`
- **Properties**: `@key(value)` syntax (e.g., `@priority(1)`, `@scheduled(2024-01-15)`)
- **Tags**: `#tag` syntax (uppercase = state, lowercase = tag)
- **Hierarchy**: Tasks can have children based on indentation

### Backlinks (`backlinks.rs`)
- Scans vault for `[[wiki-style-links]]`
- Generates backlink sections in target markdown files
- Uses HTML comment markers: `<!-- BACKLINKS:START -->` / `<!-- BACKLINKS:END -->`

### Vault
- Driven by `AGENDA_VAULT_DIR` environment variable
- Tasks are markdown files containing bullet items with tags

## Dependencies
- `clap` - CLI parsing
- `regex` - Pattern matching for tags/properties/links
- `serde` / `serde_json` - JSON serialization
- `indexmap` - Ordered map for properties
- `once_cell` - Global static regex compilation

## Key Functions

| Module | Function | Purpose |
|--------|----------|---------|
| `task` | `tasks_get()` | Load all tasks from vault |
| `task` | `task_get_by_id(id)` | Load single task by ID |
| `task` | `task_change_state(id, state)` | Update task state |
| `task` | `task_change_property(id, key, value)` | Add/update/remove property |
| `task` | `task_add(content, parent)` | Create new task |
| `task` | `tasks_sort(tasks)` | Sort by scheduled date, then priority |
| `grep` | `tasks_grep(excluded)` | Find task lines using ripgrep |
| `backlinks` | `run(target)` | Generate backlinks for vault or target file |
| `fs_utils` | `file_lines_get(path)` | Read file as vector of lines |

## Known Patterns

- **Regex compilation**: Uses `Lazy`/`LazyLock` for compile-once patterns
- **ID parsing**: `task_filename_get()` and `task_line_get()` split `"file:line"` 
- **File I/O**: Mixed with business logic (hard to test in isolation)
- **Error style**: Uses `expect()` / `unwrap()` in many places (panics on error)
- **No abstractions**: Direct `std::fs` calls, no traits for mocking