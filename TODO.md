# Query DSL Implementation Plan

## Syntax

```
tag:foo                    # has tag foo
-tag:foo                   # does NOT have tag foo
property:bar               # has property bar
property:bar=baz           # property bar equals "baz"
-property:bar=baz          # property bar does NOT equal "baz"
content:"meeting"          # contains "meeting" (quoted string)
content:meeting            # contains "meeting" (unquoted ident)
state:TODO                 # state is TODO

# Composability
tag:foo AND property:bar=baz
tag:foo OR tag:bug
(tag:foo OR tag:bug) AND property:priority=high
-tag:foo_bar AND property:bar=baz
```

## Backwards Compatibility

- Add new `--query` flag to `Get` command
- Keep all existing flags (`--tag`, `--property`, `--content`, `--state`, `--exclude-state`)
- Existing flags combine with AND logic (same as current)
- `--query` and existing flags combine with AND logic
- If backward-incompatible changes are needed, copy the function/struct and rename the old one with `_dep` suffix - never modify old logic

## Grep Optimization

When `--query` is used, the system analyzes the query AST to determine the best ripgrep pattern, reducing the number of tasks loaded and parsed.

| Query shape | Strategy | rg pattern |
|---|---|---|
| `tag:X` | `Tag { tag }` | `tasks_grep_tag(config, tag, None)` |
| `tag:X OR tag:Y` | `MultiTag { tags }` | `tasks_grep_multi_tag` |
| `state:X` | `IncludeState { states }` | `tasks_grep_include` |
| `state:X OR state:Y` | `IncludeState { states }` | `tasks_grep_include` |
| `-state:X` | `ExcludeState { exclude }` | `tasks_grep` with exclude |
| `property:X` / `property:X=Y` | `Property { property }` | `tasks_grep_property` |
| `tag:X AND <rest>` | Best leaf from AND → use that for rg, filter `<rest>` in memory |
| Everything else | `All` | `load_all_tasks()` + filter in memory |

## Implementation (~DONE)

- [x] `src/query.rs` - Tokenizer, AST, Parser, Evaluator
- [x] `src/query.rs` - `GrepStrategy` enum and `analyze_query()`
- [x] `src/grep.rs` - `tasks_grep_multi_tag()`
- [x] `src/repository.rs` - `load_tasks_for_query()` dispatch
- [x] `src/cli.rs` - `--query` flag with strategy dispatch
- [x] Unit tests (46 in query.rs)
- [x] Integration tests (16 query_dsl + 8 query_grep_strategy)