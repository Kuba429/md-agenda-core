## Test Case

`files` lists every markdown file in the vault (this file and `sub/nested.md`),
as sorted vault-relative paths, skipping non-markdown files (`ignore.txt`).
`file-get --path note.md` returns this file's content verbatim.
`file-set` writes a whole file (creating it when missing) and refuses paths
that are absolute or contain `..`.

- files task #TODO
