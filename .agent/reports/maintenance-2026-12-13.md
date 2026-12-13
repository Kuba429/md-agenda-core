# Core maintenance review — 2026-12-13

The user asked for a full maintenance review with the remaining tasks done. This follows
`PROCEDURES.md` *Maintenance review*, on branch `maint-2026-12-13` (commits e2ca5162..HEAD,
`core/` only).

## Signals

- At the start, build, clippy `--all-targets` and `fmt --check` were clean, with 687 tests
  passing and 1 ignored.
- At the end, `scripts/check.sh` exits 0, with 687 passing and 1 ignored. Three tests were
  deleted with the dead `state_next`/`default_file_relative`, and three new ones pin query
  positions, an unclosed fence and `file-get`'s reason.
- Every module except `cli` is now `pub(crate)`, which surfaced 18 dead items. They were
  deleted, or made `#[cfg(test)]` when only tests call them.

## Done: no visible change, measured

The numbers below come from `scripts/bench.sh` on `gen-bench-vault.py` (ms, before → after).
`cmp` showed the answers byte-identical before and after every change.

| change | effect |
|---|---|
| `Lookup` uses hash sets and a name → paths map | links 142 → 115 (on a link-dense vault: 4.7 s → 0.6 s) |
| `backlinks` tests `own_text` and resolves only the hits | backlinks --path 455 → 57, --uid 326 → 50 |
| `file-references` makes one pass | 468 → 70 |
| `file-move` describes its edits while planning, in a parallel scan | 104 → 55 |
| `code_lines` remembers unclosed fences | no longer quadratic |
| `MarkdownTaskRepository` borrows the config, `holds` stops copying overlay files, `sortable_value` uses a `Cow` | fewer copies |

## Done: fixes

- Query error positions now count characters instead of tokens. Only the number in the message
  changes, and no client reads it.
- `file-get` now says why a file cannot be read.
- In `API.md`, the error-handling section was missing 404, 409, 500 and `file-bytes`' exit 1.

## Docs

- README's library section described a public API that no longer existed. It is now a module map.
- LOG lost the batch C history and two duplicate entries.
- GLOSSARY's drift was fixed.
- PROCEDURES gained a *Measuring* section.

## Filed for the user (TODO *Needs Decision*)

1. `change --state BOGUS` makes the task vanish.
2. A missing vault answers `[]`.
3. `set --property bogus` answers 200 having changed nothing.
4. Tree nodes carry `body` without the flag.
5. `tabWidth`.
6. `defaultFile`.
7. Direct serialisation would reorder `properties`.

Items 1–3 were re-confirmed with a release build.
