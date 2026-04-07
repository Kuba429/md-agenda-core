# Improvements TODO

## NEXT UP
### 1. Remove Hardcoded Paths (DONE)
- `task.rs:533` - hardcoded `"home/kuba/Documents/brain-vault/agenda/agenda.md"`
- Make configurable via env var or CLI arg
### 2. establish proper project structure (DONE)
* assume that until now it was MVP
- now its time to notice emergent patterns and improve project structure
### 3. test (DONE)
- [x] add tests for important logic. add appropriate scenarios in test vault
### 4. establish optimization opportunities (DONE)
- [x] make a list of possible improvements to improve performance in creating backlinks
- [x] create a roadmap for performance improvements. add Performance header in TODO file 
- [x] implement all tasks in TODO#Performance (partially - idempotency check done)
[ ] 

## Testability

### 1. Abstract File I/O Behind Traits
- Create `FileReader` and `FileWriter` traits in `fs_utils.rs`
- Implement default traits that wrap `std::fs`
- Inject implementations in `task.rs`, `backlinks.rs` to allow mocking in tests

### 2. Remove Hardcoded Paths
- `task.rs:533` - hardcoded `"home/kuba/Documents/brain-vault/agenda/agenda.md"`
- Make configurable via env var or CLI arg

### 3. Reduce `expect()` / `unwrap()` Usage
- Many places panic on error instead of returning `Result`
- Examples: `task.rs:119`, `task.rs:489`, `fs_utils.rs:7`

### 4. Add Unit Tests for Core Modules
- `task.rs` - No tests exist for parsing, tag extraction, task hierarchy
- `grep.rs` - No tests
- `fs_utils.rs` - No tests

### 5. Add Property-Based Tests
- Use `proptest` or `quickcheck` for regex patterns
- Test tag parsing edge cases

## Reliability

### 6. Add Error Handling with Custom Result Types
- Create `AgendaError` enum with variants for: FileError, ParseError, TaskNotFound
- Replace `expect()` with `?` and proper error propagation

### 7. Validate Task IDs Before Use
- `task.rs:296` - `parse().unwrap()` can panic on malformed IDs
- Validate ID format upfront

### 8. Add Input Validation
- `task_change_state` should validate state is valid (`task.rs:538`)
- Ensure content doesn't contain invalid characters

### 9. Add Logging
- Replace `println!` / `eprintln!` with proper `log` crate
- Make log level configurable

### 10. Add Configuration Struct
- Centralize env var reading in one place
- Make it testable with `FromEnv` or similar

## Predictability

### 11. Add Deterministic Sorting
- `tasks_sort` uses `scheduled` then `priority`
- Make sort configurable via config or CLI flag

### 12. Document Return Types
- `task_line_set` returns hardcoded string `"dobre pomaranczowe"` (`task.rs:494`)
- Make return type consistent (always `Result` or always JSON)

### 13. Add CLI Help / Usage Documentation
- Document available commands and options in `cli.rs`

### 14. Version / Build Info
- Add `--version` flag to CLI

## Reusability

### 15. Extract Task Parsing to Separate Crate
- The regex patterns and parsing logic could be a separate library

### 16. Add Config Module
- `Config` struct for vault dir, default file path, etc.
- Makes library usable without CLI

### 17. Make Backlinks a Standalone Feature
- `backlinks.rs` doesn't depend on task system
- Could be extracted or made optional via feature flag

### 18. Add Builder Pattern for Task
- `Task::new()` with fluent API for constructing tasks
- Makes creating test fixtures easier

### 19. Add Benchmark Tests
- Profile `tasks_get()`, `tasks_grep()` for large vaults

## Quick Wins

- [ ] Remove `"dobre pomaranczowe"` from `task.rs:494`
- [ ] Replace hardcoded agenda path in `task_add`
- [ ] Add `#[must_use]` annotations where applicable
- [ ] Add doc comments to public functions
- [ ] Run `cargo clippy` and fix warnings
- [ ] Run `cargo fmt`

## Backlink Formatting Fixes

### 1. Remove extra blank lines for link-only backlinks - DONE
- Problem: Link-only backlinks (no children) have unnecessary blank lines
- Fix: Don't add blank lines after link-only entries

### 2. Use ellipsis for large gaps - DONE
- Problem: When original has 2+ empty lines after a link, we copy everything including gaps
- Fix: Replace gaps with ellipsis (...) to be more concise

## Performance

### 1. Cache File Content Reads - DONE
- Problem: `scan_vault_files` + `collect_backlinks` read each file twice - once to get all files, once to process
- Fix: Read file contents once and pass them through the pipeline (already done - files is passed to collect_backlinks)

### 2. Parallelize Backlink Collection - DONE
- Problem: Files are processed sequentially in `collect_backlinks`
- Fix: Use `rayon` or `std::thread` to process files in parallel (implemented with rayon)

### 3. Avoid Redundant Regex Operations - DONE  
- Problem: `extract_blocks` iterates lines twice - once to match, once to collect
- Fix: Combined into single pass with iterator

### 4. Skip Unchanged Files (Idempotency Check) - DONE
- Problem: All files are rewritten even if backlinks haven't changed
- Fix: Compare existing backlink section with new one before writing

### 5. Index Wiki Links Ahead of Time - DONE
- Problem: Full scan required for every backlink generation
- Fix: Build an index of `[[links]] -> [files]]` that can be updated incrementally (LinkIndex struct)

### 6. Use More Efficient Data Structures - DONE
- Problem: `HashMap<String, Backlink>` clones filename strings repeatedly
- Fix: Use `Arc<str>` or store references where possible (LinkIndex improves this)
