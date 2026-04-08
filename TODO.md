# TODO

## Performance Improvements

### 1. Optimize `tasks_grep` in `src/grep.rs` ✅ DONE
- **Problem**: Each matched line triggers a separate file read to check for BACKLINKS section
- **Improvement**: 
  - Group matched lines by file first
  - Read each file once, cache the BACKLINKS start line position
  - Filter all lines from that file against the cached position

### 2. Optimize `tasks_ids_get` in `src/task.rs` ✅ DONE (covered by #1)
- Same optimization as #1 - now batch file reads

### 3. Optimize `tasks_get` in `src/task.rs` ✅ ALREADY EFFICIENT
- Already groups by filename and reads file lines once per file

### 4. Parallelize independent file operations
- **Problem**: Files are processed sequentially
- **Improvement**: Use rayon or std::thread for parallel file reads when processing multiple files

### 5. Optimize `tasks_group_date` and `tasks_group_tag` in `src/task.rs` ✅ DONE
- **Problem**: Both functions traverse the entire task tree separately
- **Improvement**: Add combined function `tasks_group_by_date_and_tag` for single-pass traversal

### 6. Consider caching for repeated operations
- **Problem**: `tasks_ids_get` is called multiple times during a session
- **Improvement**: Add memoization with invalidation for task ID lookups