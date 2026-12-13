# Procedures

Named workflows. `AGENTS.md` is the mechanical rule set and outranks this file.

## Commits

After every change, unasked. One change, one commit. **One line only** — no body, no
`Co-Authored-By`, no session link. Format `verb: namespace - short description` (`AGENTS.md`).
*Why* goes in a comment beside the code, or in `LOG.md`.

## Intake

Written once in `web/frontend/.agent/TODO.md`; applies here unchanged.

## Task sprint

Read `TODO.md`, take only `NEXT` items, sort by `@order` then `@priority`, batch by
file/module. Do one, commit, **delete it from `TODO.md`**. Anything worth keeping about *why*
goes to `LOG.md`; an answered question goes to `TODO.md`'s Decisions table.

## Maintenance review

A sweep for defects on request, not a schedule. Output is **filed tasks**, not a chat report.

1. **Cheap signals first.** `cargo build`; `cargo clippy --all-targets` (highest signal);
   `AGENDA_VAULT_DIR=test-vault cargo test --lib -- --test-threads=1` from `core/` (single
   thread is not optional — scenarios share a vault); `cargo fmt --check`. Grep for
   `TODO`/`FIXME`/`XXX`, `dbg!`, `unwrap()`/`expect()` on a fallible path, `#[allow]`, `unsafe`,
   and `pub fn` with no caller.
2. **Read for four things.** Correctness (a bug with no failing case is a guess; a parsing bug
   here is a data bug in every client) · clarity (duplicated rules, a `const` that should be
   config, a name that lies — judged against `AGENTS.md` and this vault) · performance only
   where reachable (the CLI is spawned per HTTP request, so whole-vault work is paid per
   keystroke upstream) · experience, developer's included.
3. **Confirm before filing.** Name the **symbol**, never a bare line number — `task.rs::body_end`,
   not `:203`. Prefer proving it as a scenario test under `test-vault/`. An unconfirmed finding
   is filed as a *suspicion* and says so.
4. **File by who is blocked.** Needs Decision (only the user can answer; give options and a
   recommendation) · Needs Review (built, unproven; say what would disprove it) · Planned
   (agreed, startable) · AI Suggestions → Pending (**the default** — a sweep proposes).
   Carry `@effort` / `@priority`.
5. **Then fix only the obvious** — no decision needed, low risk, verifiable here. One commit
   per fix; never batch an obvious fix with a speculative one.

## Measuring

Before and after a change meant to be faster, never one without the other.
`scripts/gen-bench-vault.py <out>` (outside the repo) makes the standard vault;
build release into a scratch `CARGO_TARGET_DIR`, copy the binary aside as `before`, change,
build `after`, then `scripts/bench.sh <vault> <binary>` for each. Also `cmp` both binaries'
answers on the commands touched — a speed-up that changes a byte is a behaviour change. Never
`cargo install` to measure: clients and other agents' suites run the installed binary. Numbers
go to LOG *What has been measured*.

## Pinning a refactor

A change meant to change no answer is proven, not argued. Build the commit before it into a
scratch target (`git archive HEAD | tar -x -C <dir>`, then `cargo build --release
--target-dir <scratch>` there), copy that binary aside, build the change, and run
`scripts/pin-outputs.py <before> <after>`: every subcommand in `API.md` over every scenario and
the whole `test-vault` — every line as an address, every `@id`, every file, refusals, `--help`,
`--overlay`/`--no-write`/`--input`/`--args-stdin` — disk writes on a fresh copy each, comparing
exit code, stdout, stderr and the vault after. ~60k cases, about four minutes. It must say
`0 differ`; run it with the same binary on both sides first when you change the script, since
anything nondeterministic shows up as a difference (the id hint in `$TMPDIR` and
`query-debug`'s state set are already handled). A new subcommand is a new case there.
