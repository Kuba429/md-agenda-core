# Backlink Generator — Context

## Goal
Generate Logseq-style backlinks for a Markdown vault. Scans notes, detects `[[links]]`, and injects contextual backlinks into target files.

## Input/Output
- **Input**: vault path + single target filename (without `.md`)
- **Output**: modifies only the target file (adds backlink section)
- **No caching or indexing** — full scan each run

## Key Concepts

### Link
```md
[[target-note]] → maps to target-note.md
```

### Block
A bullet line (`-` or `*`) + all following lines until next bullet at same indentation.

### Backlink
A block from a source file containing a link to the target file.

## Managed Section Format
```md
<!-- BACKLINKS:START -->

## Backlinks

<!-- generated content -->

<!-- BACKLINKS:END -->
```
- Always at **end of file**
- Fully replaced on each run
- Created if missing, overwritten if present

## Output Format
```md
- [[source-file]]
  - block line 1
    continuation
    - nested
```

## Core Flow
1. Scan all `.md` files in vault (skip content inside `<!-- BACKLINKS:START/END -->`)
2. Extract blocks from each file
3. Find `[[links]]` inside blocks
4. Collect blocks linking to target file
5. Rewrite target's backlink section

## Parsing Rules
- Block regex: `^(\s*)[-*] `
- Link regex: `\[\[([^\]]+)\]\]`
- Multi-link blocks contribute to all targets
- Preserve original formatting and indentation

## Idempotency
- Running multiple times produces identical output
- No duplication
- No mutation outside managed block

## Edge Cases
- **No backlinks found**: create section with header only
- **Self-links**: include if block references own file
- **Broken links**: no existence check, treat as valid
- **Non-bullet links**: ignored

## CLI Contract
```bash
backlinks /path/to/vault target-file
```

## Failure Modes
- Invalid vault path → exit error
- Missing target file → exit error
- Malformed markers → overwrite safely

## Non-Goals
No caching, incremental updates, graph viz, UI integration, tag support, AST parsing.

---

*This context is based on `new_feature.md` and should be updated if the spec changes.*
