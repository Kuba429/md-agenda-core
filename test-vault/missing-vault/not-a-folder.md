- TODO a task no vault reads

## Test Case

A vault directory that does not exist, or is a file, is refused when the config
loads: every command answers `{"code":400,…}` naming the path, instead of `get`
answering `[]` — an empty agenda that looks like a vault with nothing to do.

### assumptions
* `--vault-dir test-vault/missing-vault/absent get` answers code 400
* `--vault-dir test-vault/missing-vault/not-a-folder.md states` answers code 400
* `--vault-dir test-vault/missing-vault get` (the folder itself) answers a list
