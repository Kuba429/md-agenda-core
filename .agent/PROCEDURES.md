# Procedures

Named, repeatable workflows an agent can be asked to run by name.

## Task sprint

A batch pass over this vault's backlog.

1. Read `.agent/TODO.md`.
2. Select only items marked `NEXT`.
3. Sort the selected items by `@order`, then by `@priority` as a tiebreaker.
4. Batch similar tasks together (same file/module/theme) and do a batch at a time.
5. Do one task.
6. When it is done: commit, then mark that task done in `TODO.md` (remove it or move it to a done section, per this vault's convention).
7. Repeat from step 5 until no `NEXT` items remain.

### Commit rules for the sprint

- One commit per finished task (follow this subtree's commit format in `AGENTS.md`).
- Keep messages very short.
- Do **not** add a `Co-Authored-By` trailer.
- Do **not** add a session link.
