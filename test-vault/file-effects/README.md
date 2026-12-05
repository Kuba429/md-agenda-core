## Test Case

Every command that touches a vault file keeps its behaviour whichever source it reads:
`--input` refuses every writing command and writes nothing, `--overlay … --no-write` answers
`files` for line edits and refuses moves, deletes and whole-file writes, `file-ensure` never
rewrites a file that exists, `file-put` writes bytes verbatim, `file-bytes` answers the file.
`file_effects_scenario` in `integration_tests.rs` runs each against a copy of this vault.
