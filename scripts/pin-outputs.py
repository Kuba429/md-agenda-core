#!/usr/bin/env python3
"""Two agenda-core binaries' answers over test-vault, compared byte for byte.

usage: pin-outputs.py OLD_BIN NEW_BIN

Runs every subcommand in API.md over every scenario and over the whole vault:
every line of every file as an address (reads, and line writes under
`--overlay {} --no-write`), every `@id`, every file, a set of queries, refusals
and the global-flag combinations. Disk writes run on a fresh copy per case, the
copy at the same path for both binaries (paths turn up in answers), and the copy
is compared after. Compares exit code, stdout and stderr; `query-debug`'s
strategy is compared as sets (it is printed from a hash set). Exit 0 when every case
agrees; otherwise prints the first differences and exits 1.
"""
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

CORE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
VAULT = os.path.join(CORE, "test-vault")
QUERIES = [
    "", "tag:x", "state:TODO", "-state:DONE", "state:TODO OR state:DONE",
    "title:a", "property:due", "property:priority=high", "tag:a AND -tag:b",
    "uid:1", "parent:1", "file:notes.md", "((", "state:", "bogus:1",
]
WORDS = ["a", "todo", "the", "garden bed", "-5", "[[", "@id", "zzz"]


def md_files(root):
    found = []
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = sorted(d for d in dirnames if not d.startswith("."))
        for name in sorted(filenames):
            if name.endswith(".md"):
                found.append(os.path.relpath(os.path.join(dirpath, name), root))
    return found


def read_lines(path):
    with open(path, encoding="utf-8", errors="replace") as handle:
        return handle.read().split("\n")


def vault_cases(root):
    """(argv, stdin, writes_disk) for one vault directory."""
    cases = []

    def read(*argv, stdin=None):
        cases.append((list(argv), stdin, False))

    def overlay(*argv):
        cases.append((["--overlay", "{}", "--no-write", *argv], None, False))

    def disk(*argv, stdin=None):
        cases.append((list(argv), stdin, True))

    for flags in ([], ["--include-children"], ["--include-ancestors"], ["--include-body"],
                  ["--include-children", "--include-ancestors", "--include-body"],
                  ["--sort", "priority"], ["--sort", "tag:x", "scheduled"]):
        read("get", *flags)
        for query in QUERIES:
            read("get", "--query", query, *flags)
    for query in QUERIES:
        read("query-debug", "--query", query)
    read("query-debug")
    for argv in ([], ["get"], ["set"], ["file-bytes"], ["index"], ["bullet-add"]):
        read(*argv, "--help")
    for argv in (["files"], ["links"], ["config"], ["states"], ["task"], ["children"],
                 ["parent"], ["bullet"], ["backlinks"], ["set"], ["change"],
                 ["task", "--task-id", "a.md:1", "--uid", "1"], ["get", "--bogus"], []):
        read(*argv)
    for word in WORDS:
        read("search", "--text", word)
        read("search-bullets", "--text", word)
        read("search-bullets", "--text", word, "--limit", "1")
    for expr in ("today", "tomorrow", "next friday", "today+3", "-1 day", "bogus"):
        read("date", "--expr", expr)

    files = md_files(root)
    uids = set()
    for name in files:
        lines = read_lines(os.path.join(root, name))
        uids.update(re.findall(r"@id\(([^)]*)\)", "\n".join(lines)))
        read("file-get", "--path", name)
        read("file-bytes", "--path", name)
        read("backlinks", "--path", name)
        read("file-references", "--path", name)
        for link in sorted(set(re.findall(r"\[\[[^\]]*\]\]|\[[^\]]*\]\([^)]*\)", "\n".join(lines)))):
            read("resolve-link", "--from", name, "--link", link)
        overlay("bullet-add", "--file", name, "--text", "- added")
        overlay("index", "--file", name)
        overlay("index", "--file", name, "--path", "0.0")
        overlay("capture", "--title", "caught", "--target", name)
        for number in range(0, len(lines) + 2):
            address = f"{name}:{number}"
            read("task", "--task-id", address)
            read("children", "--task-id", address)
            read("children", "--task-id", address, "--query", "state:TODO")
            read("parent", "--task-id", address)
            read("bullet", "--address", address)
            overlay("change", "--task-id", address, "--state", "DONE")
            overlay("change", "--task-id", address, "--add-tag", "x", "--remove-tag", "a",
                    "--property", "due", "2026-01-01")
            overlay("change", "--task-id", address, "--property", "due")
            overlay("set", "--id", address, "--title", "new title")
            overlay("set", "--id", address, "--line", "- TODO line")
            overlay("set", "--id", address, "--body", "- b\n  - c")
            overlay("set", "--id", address, "--state", "WAIT", "--tag", "t", "--property",
                    "due:2026-01-01")
            overlay("set", "--id", address, "--remove-tags", "--remove-properties")
            overlay("capture", "--title", "caught", "--target", address, "--tag", "t")
            overlay("index", "--task-id", address)
    for uid in sorted(uids) + ["no-such-id"]:
        read("task", "--uid", uid)
        read("bullet", "--uid", uid)
        read("backlinks", "--uid", uid)
        read("get", "--query", f"uid:{uid}")
        read("get", "--query", f"parent:{uid}", "--include-children")
        overlay("change", "--uid", uid, "--state", "DONE")
        overlay("set", "--uid", uid, "--title", "renamed")
        overlay("bullet-set", "--uid", uid, "--text", "- new text")
        overlay("bullet-set", "--uid", uid, "--body", "- one\n- two")
        overlay("bullet-set", "--uid", uid, "--text", "t", "--expect-sha256", "0")
        overlay("bullet-add", "--uid", uid, "--text", "- child")
        overlay("bullet-add", "--uid", uid, "--text", "- first", "--position", "first")
        overlay("bullet-add", "--uid", uid, "--text", "x", "--position", "middle")
        overlay("capture", "--title", "under", "--target-uid", uid)
        overlay("index", "--uid", uid, "--path", "0")

    first = files[0] if files else "a.md"
    for argv in (["capture", "--title", "plain"], ["capture", "--title", "s", "--state", "WAIT",
                 "--property", "due:2026-01-01", "priority:high"], ["index"],
                 ["file-set", "--path", first, "--content", "- TODO x\n"],
                 ["file-set", "--path", "new/n.md", "--content", "- a", "--expect-absent"],
                 ["file-set", "--path", first, "--content", "y", "--expect-sha256", "0"],
                 ["file-set", "--path", first, "--expect-sha256", "0", "--expect-absent"],
                 ["file-set", "--path", "../out.md", "--content", "z"],
                 ["file-ensure", "--path", "made.md"], ["file-ensure", "--path", first],
                 ["file-delete", "--path", first], ["file-delete", "--path", "missing.md"],
                 ["file-move", "--from", first, "--to", "moved/m.md"],
                 ["file-move", "--from", first, "--to", "moved/m.md", "--dry-run"],
                 ["dir-move", "--from", os.path.dirname(first) or ".", "--to", "elsewhere"],
                 ["change", "--task-id", f"{first}:1", "--state", "DONE"],
                 ["set", "--id", f"{first}:1", "--title", "on disk"],
                 ["bullet-add", "--file", first, "--text", "- on disk"]):
        disk(*argv)
    disk("file-put", "--path", "put.bin", stdin=b"\x00\x01binary\xff")
    for argv in (["--overlay", "{}", "change", "--task-id", f"{first}:1", "--state", "DONE"],
                 ["--overlay", "{}", "--no-write", "file-set", "--path", first],
                 ["--overlay", "{}", "--no-write", "index"],
                 ["--no-write", "get"], ["--overlay", "not json", "get"],
                 ["--overlay", json.dumps({first: "- TODO overlaid #x\n  - TODO kid\n"}), "get",
                  "--include-children"],
                 ["--overlay", json.dumps({"only.md": "- TODO only\n"}), "files"],
                 ["--input", json.dumps({"a.md": "- TODO in @id(1)\n"}), "get"],
                 ["--input", json.dumps({"a.md": "- TODO in\n"}), "change", "--task-id", "a.md:1",
                  "--state", "DONE"],
                 ["--input", "{}", "--overlay", "{}", "get"], ["--input", "[]", "get"]):
        disk(*argv)
    for stdin in (json.dumps(["get", "--query", "state:TODO"]), json.dumps(["file-put", "--path", "x"]),
                  "not json", json.dumps(["get", 3])):
        disk("--args-stdin", stdin=stdin.encode())
    return cases


def snapshot(root):
    digest = hashlib.sha256()
    for dirpath, dirnames, filenames in sorted(os.walk(root)):
        dirnames.sort()
        for name in sorted(filenames):
            path = os.path.join(dirpath, name)
            digest.update(os.path.relpath(path, root).encode() + b"\0")
            with open(path, "rb") as handle:
                digest.update(handle.read())
    return digest.hexdigest()


def sorted_strategy(value):
    """`query-debug`'s strategy lists states out of a hash set, in no fixed order."""
    if isinstance(value, dict):
        return {key: sorted_strategy(inner) for key, inner in value.items()}
    if isinstance(value, list) and all(isinstance(inner, str) for inner in value):
        return sorted(value)
    return value


def run(binary, vault, argv, stdin):
    # A fresh temp dir per run: the id sequence hint lives there.
    with tempfile.TemporaryDirectory(prefix="pin-tmp-") as tmp:
        env = dict(os.environ, AGENDA_VAULT_DIR=vault, TMPDIR=tmp)
        # Named alike, since help and usage print the binary's name.
        done = subprocess.run(["agenda-core", *argv], executable=binary, input=stdin or b"",
                              capture_output=True, env=env, timeout=60)
    stdout = done.stdout
    if "query-debug" in argv and done.returncode == 0:
        answer = json.loads(stdout)
        answer["strategy"] = sorted_strategy(answer.get("strategy"))
        stdout = json.dumps(answer, sort_keys=True).encode()
    return done.returncode, stdout, done.stderr


def compare(old, new, source, work, index, case):
    argv, stdin, writes_disk = case
    if not writes_disk:
        return run(old, source, argv, stdin) == run(new, source, argv, stdin), argv
    copy = os.path.join(work, f"w{index}")
    answers = []
    for binary in (old, new):
        shutil.rmtree(copy, ignore_errors=True)
        shutil.copytree(source, copy, symlinks=True)
        answers.append((run(binary, copy, argv, stdin), snapshot(copy)))
    shutil.rmtree(copy, ignore_errors=True)
    return answers[0] == answers[1], argv


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    old, new = (os.path.abspath(path) for path in sys.argv[1:])
    work = tempfile.mkdtemp(prefix="pin-outputs-")
    try:
        reads = os.path.join(work, "vault")
        shutil.copytree(VAULT, reads, symlinks=True)
        before = snapshot(reads)
        roots = [reads] + [os.path.join(reads, d) for d in sorted(os.listdir(reads))
                           if os.path.isdir(os.path.join(reads, d))]
        jobs = [(root, case) for root in roots for case in vault_cases(root)]
        with ThreadPoolExecutor(max_workers=os.cpu_count() or 4) as pool:
            results = list(pool.map(
                lambda job: compare(old, new, job[1][0], work, job[0], job[1][1]),
                [(i, job) for i, job in enumerate(jobs)]))
        if snapshot(reads) != before:
            print("a read or --no-write case wrote to the vault")
            return 1
        differ = [(jobs[i][0], argv) for i, (same, argv) in enumerate(results) if not same]
        print(f"{len(jobs)} cases, {len(differ)} differ")
        for root, argv in differ[:20]:
            print(f"  {os.path.relpath(root, reads) or '.'}: {argv}")
        return 1 if differ else 0
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
