# Plan: VaultSource owns every file effect

Candidate #1 of the architecture review of 2026-12-05
(`core/.agent/reports/architecture-review-2026-12-05.html`). Strong. **Delete this file when it
ships** (plan docs are entry points, not records; what was learned goes to `core/.agent/LOG.md`).

## Why

`VaultSource` (`src/source.rs`) is documented, in its module doc and in `.agent/GLOSSARY.md`
(*VaultSource*), as "the one loader every read goes through, and the one door every write of a
file's text goes through". It is the one door for **text** writes only. Everything else that
touches a vault file goes straight to `std::fs`:

| Where | What bypasses the source |
|---|---|
| `files.rs:36-43` `file_content_ensure` | `full.exists()` + `fs::read_to_string` on disk; only the create goes through `write_file` |
| `files.rs:48-58` `file_content_put_bytes` | `fs::create_dir_all` + `write_atomic` |
| `files.rs:62-65` `file_content_read_bytes` | `fs::read` — **live bug**: under `--input` the config's `vault_dir` is `"."` (`config.rs:55`), so `file-bytes` reads the process's cwd, not the handed-in content |
| `files.rs:70-76` `file_content_delete` | `fs::remove_file` |
| `file_move.rs:79-94` (file move) | `fs::read`, `write_new`, `write_atomic` per linking file, `fs::remove_file` |
| `file_move.rs:137-150` (dir move) | `fs::create_dir_all`, `fs::rename`, `fs::read` + `write_atomic` per linking file |
| `file_move.rs:156` | `fs::read_dir` (its own walk) |
| `index.rs:35-59` | the id-sequence hint cache in the temp dir — written even when the command runs into an overlay under `--no-write` (`capture`, `index --task-id … --no-write`) |

The CLI makes up for it with two hand-kept allowlists — `command_writes` (`cli.rs:357`) and
`command_writes_lines` (`cli.rs:378`) — consulted in `build_config` (`cli.rs:392-436`) before any
handler runs, and again at `cli.rs:1282` to decide whether a `--no-write` answer carries `files`.
Five domain functions check `config.source.is_writable()` themselves (`bullet.rs:167,290`,
`index.rs:231,283,366`). A new writing command must be added to both lists by hand, or it writes
through `--input`/`--overlay` unchecked.

## What changes

`VaultSource` grows the missing effects, and each adapter (`Dir`, `Memory`, `Overlay`) answers
for itself what it permits:

- `read_bytes(relative) -> Result<Vec<u8>, ReadError>` — `Dir` reads the file; `Memory` answers the
  handed-in content's bytes; `Overlay` the held content, else disk. (Also gives `file-get` a
  reason for a failed read instead of `None` — walkthrough #25, take it here if cheap.)
- `write_bytes(relative, bytes)` — verbatim, no newline munging (what `file-put` promises).
- `remove(relative)` — refuses a directory, errors on a missing file (today's `file_content_delete`
  contract).
- `rename(from, to)` — file or folder; refuses an existing target the way `write_new` does today.
- `exists(relative)` if `contains` does not already cover it (it does for files — check).
- A scratch-state hook for the id-sequence hint (`index.rs`), so `Overlay`/`Memory` never touch the
  temp dir: simplest is `fn may_remember(&self) -> bool` (true only for `Dir`), checked in
  `index.rs` before `write_last_id`/`forget_last_id`.

Which adapter allows what (keep today's observable behaviour):

| | Dir | Memory (`--input`) | Overlay (`--overlay … --no-write`) |
|---|---|---|---|
| text write | disk | refuse "the vault cannot be written to" | held, `before` recorded |
| bytes write / remove / rename | disk | refuse | refuse "this command cannot run into an overlay; nothing was written" |
| read bytes | disk | handed-in content | held, else disk |

Then:

1. `files.rs` and `file_move.rs` call only the source. `file_move`'s own `fs::read_dir` walk uses
   `list_files` or a source method for "files under a folder".
2. The five `is_writable()` checks in `bullet.rs`/`index.rs` go: the first write refuses.
   **Check before deleting each** that the check does not stop work *before* a partial write of
   several files — a multi-file write against a refusing source must fail on the first write, so
   nothing half-done is possible with `Memory` (it writes nothing) or `Overlay` (it holds, nothing
   on disk). If a function does real work before its first write (e.g. minting), keep the early
   refusal as a source call (`source.refuses_writes()`), not a CLI list.
3. `command_writes` / `command_writes_lines` shrink or go. What they still decide today:
   - refuse `--input` + a writing command *before* running (`cli.rs:406`). After: the handler
     runs, the source refuses, the answer is the handler's `{"code":400,…}`. Same code, maybe a
     different `error` text.
   - refuse `--overlay` without `--no-write` for a writing command (`cli.rs:427`). This one is
     about the *flag combination*, not the source; it can stay as one small rule if no cleaner
     shape appears (e.g. the overlay is only ever built with `--no-write`; `--overlay` alone means
     "read with these files" and a write then refuses at the source). Decide in the contract step
     by what both clients send — grep them (below).
   - attach `files` under `--no-write` (`cli.rs:1282`): attach whenever the source is an
     `Overlay` (its `changes()` is empty for a read — check the answer shape of a read under
     `--overlay --no-write` stays as today).

## Contract — what must not change

Pin each as a scenario test **before** moving code (scenario TDD: a `test-vault/<case>/` folder
with a `## Test Case` header, one function in `src/integration_tests.rs`; see `core/AGENTS.md`):

- every writing command under `--input` answers `{"code":400,…}` and writes nothing on disk;
- `file-put`, `file-delete`, `file-move`, `dir-move`, `file-ensure`, full `index` under
  `--overlay --no-write` refuse and write nothing; `set`/`change`/`capture`/`bullet-set`/
  `bullet-add`/`index --task-id|--uid|--file` answer `files` with `before`/`after`;
- `file-ensure` on an existing file never rewrites it (byte-identical after);
- `file-put` writes bytes verbatim (a file without a trailing newline stays without one; binary
  stays binary);
- `file-delete` on a folder refuses; on a missing file errors;
- `file-move` keeps today's link rewrites byte-exact (`file_move::applied` is a byte-range
  rewrite, **not** the lossy line model — keep it byte-based; C1's normalisation applies only to
  line writes);
- `capture … --overlay {} --no-write` leaves the temp-dir id hint untouched (new: pin it red, then
  green);
- `file-bytes` under `--input` answers the handed-in content (new: red today).

The exact error strings: grep both clients before changing any —
`web/frontend/src` (`grep -rn "cannot be written\|cannot run into an overlay\|read-only" web/frontend/src`)
and `nvim/lua`. If a client matches a string, keep that string.

## Tests that become possible

With every effect behind the source, `Memory` is a usable test adapter for reads of bytes and
`Overlay` over an empty temp dir is one for every line write: new unit tests in `source.rs`
for each adapter × effect (table above), and `files.rs` gets its first unit tests.

## Files to read

`src/source.rs` (whole), `src/files.rs` (whole), `src/file_move.rs` (whole), `src/index.rs:25-60`
and the three `is_writable` sites, `src/bullet.rs:160-175,285-295`, `src/cli.rs:350-440, 980-1000,
1080-1100, 1270-1290`, `src/fs_utils.rs` (`write_atomic`, module doc on C1), `src/config.rs:40-70`
(`from_content`, `load_with_overlay`). Vault: `core/AGENTS.md`, `.agent/LOG.md` (search "overlay",
"write"), `.agent/GLOSSARY.md` (*VaultSource*), `API.md` (`--input`, `--overlay`, `--no-write`,
`file-*` sections — update them if any answer changes).

## Done when

- `grep -n "fs::\|write_atomic\|write_new" src/files.rs src/file_move.rs src/index.rs` shows no
  file effect outside the source (the id hint aside, behind `may_remember`).
- `command_writes_lines` is gone; `command_writes` is gone or is one flag-combination rule.
- No `is_writable()` call outside `source.rs`.
- Contract tests green, `cargo test` green (`AGENDA_VAULT_DIR=test-vault cargo test --lib -- --test-threads=1`
  from `core/`), `cargo clippy` clean on touched files.
- GLOSSARY *VaultSource* says "every file effect", LOG gets the rule "a file effect is a source
  method; never `std::fs` in a domain module", `API.md` updated where an answer changed.
- Commits per `core/AGENTS.md`: one per change, `verb: namespace - description`, one line.
