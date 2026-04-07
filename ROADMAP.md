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
- [x] Implement `scan_vault(vault_path)` to collect all `.md` files
- [x] Implement `skip_backlink_section(content)` to strip `<!-- BACKLINKS:START/END -->` blocks

## Phase 4: Block Extraction
- [x] Implement `extract_blocks(content)` using regex `^(\s*)[-*] `
- [x] Handle block boundaries by indentation level
- [x] Preserve original formatting and line structure

## Phase 5: Link Extraction
- [x] Implement `extract_links(block)` using regex `\[\[([^\]]+)\]\]`
- [x] Return list of link targets per block
- [x] Support multiple links per block

## Phase 6: Backlink Collection
- [x] Implement `collect_backlinks(files, target_name)` 
- [x] Group blocks by source file
- [x] Filter only blocks linking to target

## Phase 7: File Rewriting
- [x] Implement `read_file(path)` and `write_file(path, content)`
- [x] Implement `remove_existing_section(content)` for idempotent replacement
- [x] Implement `build_backlink_section(backlinks)` with proper formatting
- [x] Ensure proper newline handling (leading newline, trailing newline)


## Phase 8: Tests
- [x] establish next step in the roadmap in order to make the code more reusable and stable
- [x] establish parts of the logic that should be tested - make failing tests for every function imagining their desired interfaces
- [x] create tests for all those established steps

## Phase LATER: Bug fixing
- [ ] Each page has only 1 backlink
- [x] If the bullet with the link is just the link, dont include it - start with the first line that isn't the header

## Phase LATER: Integration
- [ ] Wire CLI command to core logic
- [ ] Handle error cases (invalid vault, missing target)
- [ ] Exit with appropriate error codes

## Phase LATER: Testing
- [ ] Unit tests for block extraction
- [ ] Unit tests for link extraction
- [ ] Unit tests for idempotency
- [ ] Integration tests with sample vault

## Phase LATER: Polish
- [ ] Add module to `lib.rs`
- [ ] Update `Cargo.toml` if new dependencies needed
- [ ] Verify no conflicts with existing codebase
