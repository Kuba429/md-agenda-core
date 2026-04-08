# TODO

## Performance Improvements

### 1. Optimize `tasks_grep` in `src/grep.rs`
- **Problem**: Each matched line triggers a separate file read to check for BACKLINKS section (line 73)
- **Improvement**: 
  - Group matched lines by file first
  - Read each file once, cache the BACKLINKS start line position
  - Filter all lines from that file against the cached position

### 2. Optimize `tasks_ids_get` in `src/task.rs`
- **Problem**: Calls `tasks_grep` which has the above file-read inefficiency
- **Improvement**: Same as #1 - batch file reads by file before processing

### 3. Optimize `tasks_get` in `src/task.rs`
- **Problem**: 
  - Calls `file_lines_get(&filename)` for each task individually (line 404)
  - Calls `task_get_from_lines` which rebuilds the same data structure
- **Improvement**:
  - Already grouping by filename - reuse the lines for all tasks in the same file
  - Consider returning tasks with their children in a single pass

### 4. Parallelize independent file operations
- **Problem**: Files are processed sequentially
- **Improvement**: Use rayon or std::thread for parallel file reads when processing multiple files

### 5. Optimize `tasks_group_date` and `tasks_group_tag` in `src/task.rs`
- **Problem**: Both functions traverse the entire task tree separately
- **Improvement**: Combine into single pass if both grouping methods are needed together

### 6. Consider caching for repeated operations
- **Problem**: `tasks_ids_get` is called multiple times during a session
- **Improvement**: Add memoization with invalidation for task ID lookups