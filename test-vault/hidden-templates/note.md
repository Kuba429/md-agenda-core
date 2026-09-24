## Test Case

A template lives in `.agenda/templates/`, and the app's content is only what is
outside `.agenda`. Nothing in `meeting.md` — its task, its bullet wearing an id, the
unique word it uses — may be found by `get`, `search`, `files`, `bullet --uid` or
`index`. The only task in the vault is the one below.

- visible task #TODO
