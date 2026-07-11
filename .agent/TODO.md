# TODO

## In Progress

- _(none yet)_

## Planned

- Reimplement the parsing logic neutered in `cli.rs:145` during the parsing refactor, using `resolve_task_tree` — currently marked `// TODO: Temporarily neutered during parsing refactor. Needs reimplementation using resolve_task_tree.`
- Migrate the remaining `#[allow(deprecated)]` call site in `cli.rs` off `MarkdownTaskRepository::load_tasks_with_filter` onto `load_tasks_for_query` (see `LOG.md`), then delete the deprecated method.
- Make tab width configurable — `task.rs` hardcodes indent += 2 with a `// TODO: make tab width configurable` even though `AgendaConfig.tab_width` already exists as a field.
- Update `README.md`'s task-state list to include `ARCHIVED` (currently only lists 6 of the 7 states in `grep::TASK_STATES`).
- Remove `src/integration_tests_DEP.rs` and `test-vault-DEP/` if they're confirmed superseded by `integration_tests.rs`/`test-vault` (currently unclear whether they're dead weight or a reference kept intentionally — confirm with the user before deleting).

## Ideas

- _(none yet)_

## AI Suggestions

- _(none yet)_
