# Plan: the query module owns the whole read pipeline

Candidate #4 of the architecture review of 2026-12-05
(`core/.agent/reports/architecture-review-2026-12-05.html`). Strong. This is TODO *One `Query`
type owns `get`'s pipeline* (walkthrough #20) plus *The grep pattern and its line check are
chosen in two modules* (#11). **Delete this file when it ships.**

The vault scan (`src/scan.rs`) shipped 2026-12-06: the query asks the scan. Line numbers from
2026-12-05; re-locate by name.

## Why

`get`'s pipeline — parse → analyse (grep strategy) → load → context → sort → filter → trees /
ancestors — is wired by hand:

- `cli.rs:~656-697` `handle_get_filtered_tasks` (falls back to load-all on a strategy miss, sorts
  the superset **before** filtering), and again in `cli.rs:~497` `filter_by_query`;
- **17 more call sites in `integration_tests.rs`**, some of which skip `QueryContext`, so
  `parent:` behaves differently in tests than in the CLI.

The two-phase design GLOSSARY warns about (*Grep strategy*: "a query bug hides in the strategy
layer while parsing and filtering each look right") is spread over three modules with an import
cycle:

- `GrepStrategy` and `strategy_regex` live in `query.rs:~507,642` but call `grep.rs`'s
  `pattern_get_*`; `grep.rs:12` imports query back; `line_check_for` (`grep.rs:~117`) is the other
  half of the same answer — 89abb78 had to change the `rg` pattern and `line::lead_word` in step.
- "A date matches a datetime" is written twice: as a regex (`grep.rs:~87-97`) and in
  `evaluate_in` (`query.rs:~464-473`).
- `QueryContext::collect` (`query.rs:~427-447`) does vault IO from inside the query module.
- `file:` and `parent:` always load the whole vault (`parent:` 255 ms vs 167 for plain `get`; the
  web's per-file view 132 ms vs 15 ms when only that file is read). `filter_tasks_in` clones every
  survivor; `title:` lowercases per task; `sortable_value` allocates per compare (#9).

## What changes

One deep module with a small interface (shape to settle in its first step; a starting point):

```rust
let query = Query::prepare(&config, text)?;   // parse + analyse + compile matchers once
let tasks = query.tasks(Include { children, ancestors, body })?;  // scan, context, filter, sort, trees
```

- Inside, private: the parser (as today), the strategy (**pattern and line check produced
  together**, one type — e.g. `Strategy { prefilter: Regex, check: LineCheck, files: FileSet }`),
  `QueryContext`, filter, sort, tree assembly.
- `GrepStrategy::Files(set)` for `file:`/`parent:` so only those files are read; narrowing must
  never under-return — `Not(file:…)` stays `All`.
- Sort after filter; `sortable_value` computed once per task.
- The cycle breaks: grep.rs (or the scan) knows nothing of queries; it takes a prefilter and a
  line check.
- `cli.rs` `get` / `children` / `filter_by_query` call `Query` and only shape JSON.
- The 17 test call sites call `Query` too.

## Contract

- Every existing scenario on `get` answers the same (the suite is the contract). Add, before any
  move: `parent:` through the CLI vs through the tests (should differ today — pin the CLI's answer
  as correct); `file:` with `Not`; a `Union` strategy; a date property against a datetime value;
  `--include-children`/`--include-ancestors` order (59df8077).
- Error answers for a bad query: same code, same message shape. Walkthrough #12 (error positions
  are token indices, not characters) may be fixed here if the parser is touched; if so, `API.md`
  documents the position and both clients are grepped for where they show it.
- `API.md` (`get` section) unchanged unless an answer changes.

## Speed

Measure `get`, `get` with `parent:`, `get` with `file:` and `--include-children` on the generated
3,000-file vault before and after (release build). Expected: per-file view 132 → ~15 ms.

## Files to read

`src/query.rs` (whole), `src/grep.rs` (whole), `src/cli.rs:~490-700`, `src/repository.rs`,
`src/task.rs` (sort: `sortable_value` ~600; trees: `tasks_resolve_trees`, include-ancestors),
`src/integration_tests.rs` (grep `parse_query(` for the 17 sites). Vault: `.agent/GLOSSARY.md`
(*Query DSL / FilterExpr*, *Grep strategy*, *LineCheck*), `.agent/LOG.md` (search "strategy",
"query"), `API.md` (query DSL, `get`, `children`).

## Done when

- `parse_query` / `analyze_query` are called only inside the query module.
- `grep.rs` (or `scan.rs`) does not import `query`.
- One definition of "date matches datetime".
- Scenario suite green with the new cases; benchmark in `.agent/LOG.md`; GLOSSARY *Grep strategy*
  updated to name where it lives now.
