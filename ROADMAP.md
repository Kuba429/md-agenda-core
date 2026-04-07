# Backlink Generator — Roadmap

## Phase 1: CLI Integration
- [x] Add `backlinks` subcommand to `cli.rs`
- [x] Parse vault path and target filename arguments
- [x] Validate vault directory exists
- [x] Validate target file exists

## Phase 2: Core Data Structures
- [x] Create `src/backlinks.rs` module
- [x] Define `Link` struct (target name)
- [x] Define `Block` struct (source file, content, indentation)
- [x] Define `Backlink` struct (source file + blocks)

## Phase 3: File Scanning
- [ ] Implement `scan_vault(vault_path)` to collect all `.md` files
- [ ] Implement `skip_backlink_section(content)` to strip `<!-- BACKLINKS:START/END -->` blocks

## Phase 4: Block Extraction
- [ ] Implement `extract_blocks(content)` using regex `^(\s*)[-*] `
- [ ] Handle block boundaries by indentation level
- [ ] Preserve original formatting and line structure

## Phase 5: Link Extraction
- [ ] Implement `extract_links(block)` using regex `\[\[([^\]]+)\]\]`
- [ ] Return list of link targets per block
- [ ] Support multiple links per block

## Phase 6: Backlink Collection
- [ ] Implement `collect_backlinks(files, target_name)` 
- [ ] Group blocks by source file
- [ ] Filter only blocks linking to target

## Phase 7: File Rewriting
- [ ] Implement `read_file(path)` and `write_file(path, content)`
- [ ] Implement `remove_existing_section(content)` for idempotent replacement
- [ ] Implement `build_backlink_section(backlinks)` with proper formatting
- [ ] Ensure proper newline handling (leading newline, trailing newline)

## Phase 8: Integration
- [ ] Wire CLI command to core logic
- [ ] Handle error cases (invalid vault, missing target)
- [ ] Exit with appropriate error codes

## Phase 9: Testing
- [ ] Unit tests for block extraction
- [ ] Unit tests for link extraction
- [ ] Unit tests for idempotency
- [ ] Integration tests with sample vault

## Phase 10: Polish
- [ ] Add module to `lib.rs`
- [ ] Update `Cargo.toml` if new dependencies needed
- [ ] Verify no conflicts with existing codebase
