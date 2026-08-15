# Procedures

Named, repeatable workflows an agent can be asked to run by name.

## Commits

**Always, not only during a sprint.** This was previously written under "Task sprint", and
being nested there was read as making it conditional — it is not.

- **One line.** A commit message is an *anchor*: what you read while skimming
  `git log --oneline`, or scanning for where something changed. Nothing below the first line.
- **No body.** What changed is in the diff. *Why* belongs where it will be found again — a
  comment beside the code it explains, or a curated entry in `LOG.md`. A paragraph in a commit
  body is the one place nobody greps, and it rots unnoticed because nothing points at it.
- **No `Co-Authored-By`, no session link.** Tool co-authorship is not information, and a
  session URL rots.
- Follow this subtree's format (`verb: namespace - short description` — see `AGENTS.md`).


## Intake

Turning something the user asked for into filed work. Written out in full at the top of
`web/frontend/.agent/TODO.md` under "Intake", because that is the file it governs and the one the user reads.
In short: ground it in the code, split out what only they can answer into Needs Decision
with a recommendation, check it against decisions already made, say what it breaks, route
by who is blocked, number stably, then do whatever is unblocked in the same pass.

## Task sprint

A batch pass over this vault's backlog.

1. Read `.agent/TODO.md`.
2. Select only items marked `NEXT`.
3. Sort the selected items by `@order`, then by `@priority` as a tiebreaker.
4. Batch similar tasks together (same file/module/theme) and do a batch at a time.
5. Do one task.
6. When it is done: commit, then **delete** the item from `TODO.md` — this vault keeps live work, not finished plans (`LOG.md`, 2026-07-12). Anything worth keeping about *why* goes to `LOG.md` as a rule; an answered question goes to `TODO.md`'s Decisions table.
7. Repeat from step 5 until no `NEXT` items remain.

## Maintenance review

A sweep for defects, mess, and missed opportunity. Run when asked; it is not a
schedule. The output is **written tasks**, not a report in chat — a report is
read once and lost, a filed task survives the session.

### 1. Take the cheap signals first

Tooling before opinion. Anything a tool can tell you is not worth reading for.

- `cargo build` and `cargo clippy --all-targets` — clippy is the highest-signal pass here
- `AGENDA_VAULT_DIR=test-vault cargo test --lib -- --test-threads=1` (from `core/`; the
  single thread is not optional, the scenarios share a vault)
- `cargo fmt --check`
- Grep for the debris that accumulates: `TODO`/`FIXME`/`XXX`, `dbg!`, `unwrap()` /
  `expect()` on a path that can legitimately fail, `#[allow(...)]`, `unsafe`
- Dead code — `pub fn` with no caller inside or outside the crate

### 2. Read for four kinds of finding

- **Correctness** — what breaks, and on what input. A bug with no failing case is a guess.
  This crate is the one place the vault's *meaning* is decided, so a parsing bug here is a
  data bug in every client.
- **Clarity** — duplicated rules, a `const` that should be config, a name that lies.
  Weigh against `AGENTS.md` and the `.agent/` vault, not personal taste.
- **Performance** — only where it is *reachable*: the CLI is spawned once per HTTP request
  by `web/backend`, so whole-vault work on a hot path is paid on every keystroke upstream.
- **Experience** — the user's *and* the developer's. A CLI error that does not say which
  file it choked on, and a test that cannot be run in isolation, are the same defect.

### 3. Confirm before filing

Every finding names the **symbol** — the function, struct or const — and the case that breaks. A
bare line number is a hint that expires: `cli.rs:145` named a `// TODO` that had been gone for
weeks by the time anyone read the entry, and nothing in the file said so. Write
`task.rs::body_end (:203)`, never `:203` alone. Prefer proving it as a
**scenario test** — a folder under `test-vault/` with a `## Test Case` header and one
test fn in `src/integration_tests.rs`, per this crate's TDD convention. A finding that
could not be confirmed is filed as a *suspicion* and says so.

### 4. File by who is blocked

Route each finding to the section that names who has to move next:

| section | meaning |
|---|---|
| **Needs Decision** | a choice only the user can make; nothing starts until answered. Give options and a recommendation. |
| **Needs Review** | built, typechecks, unseen. Say what to look at and what would prove it wrong. |
| **Planned** | agreed and startable. |
| **AI Suggestions → Pending** | proposed, not agreed. **The default for review findings** — a sweep proposes, it does not commit the user. |

Carry `@effort` / `@priority` on everything, per the rules at the top of `TODO.md`.

### 5. Then fix only the obvious

After filing, do the findings that need no decision, carry low risk, and can be
verified here. Leave the rest filed. One commit per fix. Do not batch an obvious fix
together with a speculative one — the speculative one is what gets reverted.
