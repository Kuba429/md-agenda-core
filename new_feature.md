# AGENTS.md — Backlink Generator

## Purpose

Generate **Logseq-style backlinks** for a Markdown vault while preserving a plain-text, Vim-first workflow.

The system scans all notes, detects `[[links]]`, and injects contextual backlinks into target files.

---

## Scope

* Input: vault path + single target file
* Output: modifies only the target file
* No caching, no indexing (full scan each run)

---

## Definitions

### Link

```md
[[target-note]]
```

* `target-note` maps to `target-note.md`
* matching is based on filename (no extension)

---

### Block

A block is defined as:

> A bullet line (`-` or `*`) and all following lines until the next bullet at the same indentation level.

Example:

```md
- Parent block [[target]]
  continues
  - nested (included)

- Next block (not included)
```

---

### Backlink

A backlink is a block from a source file that contains a link to the target file.

---

## File Contract

Each file must contain a managed section:

```md
<!-- BACKLINKS:START -->

## Backlinks

<!-- generated content -->

<!-- BACKLINKS:END -->
```

### Rules

* Section is always at the **end of the file**
* Content inside is **fully replaced on each run**
* If missing, it must be created
* If present, it must be overwritten

---

## Core Behavior

### High-level flow

1. Scan all `.md` files in vault
2. Ignore backlink sections during scan
3. Extract blocks
4. Detect `[[links]]` inside blocks
5. Collect blocks linking to target file
6. Rewrite target file’s backlink section

---

## Parsing Rules

### Ignore generated content

* Any content between:

  * `<!-- BACKLINKS:START -->`
  * `<!-- BACKLINKS:END -->`
* Must not be scanned for links

---

### Block extraction

* Detect bullet start:

  * regex: `^(\s*)[-*] `
* Capture:

  * until next bullet with same indentation
* Preserve original formatting

---

### Link extraction

* regex: `\[\[([^\]]+)\]\]`
* A block may contain multiple links
* If multiple links → block contributes to each target

---

## Output Format

Generated section:

```md
<!-- BACKLINKS:START -->

## Backlinks

- [[source-file]]
  - block line 1
    continuation
    - nested

<!-- BACKLINKS:END -->
```

### Rules

* Group by source file
* Each source file is a top-level bullet
* Each block is nested under its source
* Preserve block structure and indentation
* Do not deduplicate unless explicitly added later

---

## Idempotency

The program must be idempotent:

* Running multiple times produces identical output
* No duplication of backlinks
* No mutation outside managed block

---

## File Handling

### Target file rewrite

1. Read file
2. Remove existing backlink section (if any)
3. Append new section at end
4. Ensure:

   * exactly one newline before section
   * file ends with newline

---

### Other files

* Must never be modified

---

## Edge Cases

### Missing target

* If no backlinks found:

  * still create section with header only

---

### Self-links

* Allowed
* Include if block references its own file

---

### Duplicate filenames

* Undefined behavior
* Assumption: filenames are unique

---

### Non-bullet links

* Ignored
* Only links inside defined blocks are considered

---

### Broken links

* Treated as valid targets
* No existence check required

---

## Performance Expectations

* Full vault scan per execution
* Expected complexity: O(total lines in vault)
* Acceptable for small/medium vaults
* No guarantees for very large vaults

---

## Non-Goals

* No caching
* No incremental updates
* No graph visualization
* No UI integration
* No tag support (`#tags`)
* No AST parsing

---

## Invariants

* Backlink section is always reconstructible from source files
* Generated content never influences parsing
* Output is deterministic given vault state

---

## Future Extensions (optional)

* Incremental indexing
* Tag backlinks (`#tag`)
* Paragraph-based blocks (non-bullet)
* Deduplication
* Sorting (alphabetical / mtime)
* Telescope integration

---

## Minimal CLI Contract

Example:

```bash
backlinks /path/to/vault target-file
```

* `target-file` without `.md`
* modifies `/path/to/vault/target-file.md`

---

## Failure Modes

* Invalid vault path → exit with error
* Missing target file → exit with error
* Malformed backlink markers → overwrite safely

