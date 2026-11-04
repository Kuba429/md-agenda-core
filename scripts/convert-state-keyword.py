#!/usr/bin/env python3
r"""Convert a vault from `* #TODO title` to `* TODO title`.

Never edits the source vault: it is copied to OUT and only the copy is
rewritten. Then three checks must pass, or OUT is left for inspection and the
exit status is non-zero:

  1. The installed (old-format) agenda-core's `get` on SRC finds exactly the
     tasks this script reads in SRC — the script reads the old format as core does.
  2. Every old task reads back from OUT, under the new format, with the same
     line, state, tags, properties and title — no task lost or changed.
  3. Every line of OUT that is not a converted task is byte-identical to SRC,
     and no line of OUT is a task the old vault did not have.

Decided 2026-11-03: a task that is not a bullet (a heading, a prose line)
becomes one, `## #TODO Heading` as `- TODO Heading`; a plain bullet already
opening with a state word is escaped, `* \TODO list`, so it stays prose; a
second state hashtag stays an ordinary tag. What still needs a person — a task
in a table row or a blockquote, which a bullet would break — is reported.

    convert-state-keyword.py SRC OUT [--states TODO,DONE,...] [--no-core-check]
"""

import argparse
import json
import re
import shutil
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

TAG_RE = re.compile(r"#(\w|-)+")
PROP_RE = re.compile(r"@(\w+)\(([^)]*)\)")
INLINE_CODE_RE = re.compile(r"`[^`]*`")
HEADING_RE = re.compile(r"^[ \t]*#{1,6}[ \t]")
BULLET_RE = re.compile(r"^(\s*)([-*+]) ")
CLOSING_PUNCTUATION = ".,;:!?)]"


def prose(line):
    return INLINE_CODE_RE.sub(lambda m: " " * len(m.group()), line)


def tag_ranges(text):
    ranges = []
    for found in TAG_RE.finditer(text):
        start, end = found.span()
        opens = start == 0 or text[start - 1].isspace()
        closes = end == len(text) or text[end].isspace() or text[end] in CLOSING_PUNCTUATION
        if opens and closes:
            ranges.append((start, end))
    return ranges


def tags(line):
    return [(start, end, line[start + 1 : end]) for start, end in tag_ranges(prose(line))]


def properties(line):
    return [(m.start(), m.end(), m.group(1), m.group(2)) for m in PROP_RE.finditer(prose(line))]


def strip_list_marker(line):
    bullet = BULLET_RE.match(line)
    if bullet:
        return line[bullet.end() :]
    ordered = re.match(r"^\d+[.)] ", line)
    return line[ordered.end() :] if ordered else None


def code_lines(lines):
    """core/src/code_block.rs: content and closing fence are code, the opening fence is not."""
    inside = [False] * len(lines)
    i = 0
    while i < len(lines):
        rest = lines[i].lstrip()
        while (item := strip_list_marker(rest)) is not None:
            rest = item.lstrip()
        marker = rest[:1]
        length = len(rest) - len(rest.lstrip(marker)) if marker in ("`", "~") else 0
        if length < 3 or (marker == "`" and "`" in rest[length:]):
            i += 1
            continue
        close = next(
            (
                j
                for j in range(i + 1, len(lines))
                if (t := lines[j].strip())
                and len(t) - len(t.lstrip(marker)) >= length
                and t == marker * len(t)
            ),
            None,
        )
        if close is None:
            i += 1
            continue
        for j in range(i + 1, close + 1):
            inside[j] = True
        i = close + 1
    return inside


def without_tokens(line, spans):
    """core/src/line.rs `without_tokens`: each token goes with one space beside it."""
    kept, start_from = "", 0
    for start, end in spans:
        before = line[start_from:start]
        if before.endswith(" "):
            start -= 1
        elif ((before or kept) == "" or (before or kept)[-1].isspace()) and line[end:].startswith(" "):
            end += 1
        kept += line[start_from:start]
        start_from = end
    return kept + line[start_from:]


def collapse(text):
    """Spacing only: a token taken out before punctuation leaves `bill , then` in the old title."""
    return re.sub(r" (?=[.,;:!?)\]])", "", " ".join(text.split()))


@dataclass
class Task:
    state: str
    tags: list = field(default_factory=list)
    properties: list = field(default_factory=list)
    title: str = ""

    def comparable(self):
        return (self.state, tuple(self.tags), tuple(self.properties), collapse(self.title))


def bullet_text(line):
    bullet = BULLET_RE.match(line)
    return line[bullet.end() :] if bullet else line.lstrip()


def annotations_removed(line, extra=()):
    spans = sorted([(s, e) for s, e, _ in tags(line)] + [(s, e) for s, e, _, _ in properties(line)] + list(extra))
    cleaned, start_from = "", 0
    for start, end in spans:
        cleaned += line[start_from:start]
        start_from = end
    return cleaned + line[start_from:]


def old_task(line, states):
    """core/src/task.rs `Task::from_string`: the first tag the vocabulary knows is the state."""
    line = re.sub(r"^[ \t]*#{1,6}[ \t]+", "", line) if HEADING_RE.match(line) else line
    found = [name for _, _, name in tags(line)]
    state = next((name for name in found if name in states), None)
    if state is None:
        return None
    rest_tags = list(found)
    rest_tags.remove(state)
    props = [(key, value) for _, _, key, value in properties(line) if key != "id"]
    return Task(state, rest_tags, props, bullet_text(annotations_removed(line)).strip())


def new_task(line, states):
    """The new format: a bullet whose first word, right after the marker, is a state."""
    bullet = BULLET_RE.match(line)
    if not bullet:
        return None
    rest = line[bullet.end() :]
    word = rest.split(" ", 1)[0]
    if word not in states:
        return None
    keyword_end = bullet.end() + len(word)
    found = [name for _, _, name in tags(line)]
    props = [(key, value) for _, _, key, value in properties(line) if key != "id"]
    return Task(word, found, props, annotations_removed(line[keyword_end:]).strip())


def bulletized(line):
    """A heading or prose line as a bullet at its own indent: the heading marker goes."""
    indent = line[: len(line) - len(line.lstrip())]
    text = re.sub(r"^#{1,6}[ \t]+", "", line.lstrip()) if HEADING_RE.match(line) else line.lstrip()
    return f"{indent}- {text}"


def converted(line, states):
    line = line if BULLET_RE.match(line) else bulletized(line)
    bullet = BULLET_RE.match(line)
    state_tag = next(((s, e, name) for s, e, name in tags(line) if name in states))
    without = without_tokens(line, [state_tag[:2]])
    lead, rest = without[: bullet.end()], without[bullet.end() :].lstrip(" ")
    return f"{lead}{state_tag[2]} {rest}" if rest else f"{lead}{state_tag[2]}"


def escaped(line):
    bullet = BULLET_RE.match(line)
    return f"{line[: bullet.end()]}\\{line[bullet.end() :]}"


def markdown_files(root):
    return sorted(p for p in root.rglob("*.md") if ".git" not in p.relative_to(root).parts)


def core_tasks(vault):
    out = subprocess.run(
        ["agenda-core", "--vault-dir", str(vault), "get"], capture_output=True, text=True, check=True
    ).stdout
    ids = set()

    def walk(tasks):
        for task in tasks:
            if not task.get("_ancestor"):
                ids.add(task["id"])
            walk(task.get("children", []))

    walk(json.loads(out))
    return ids


def state_in_code_span(src, failure, states):
    if "core sees a task" not in failure:
        return False
    rel, line_nr = failure.split(": ")[-1].rsplit(":", 1)
    line = (src / rel).read_text(encoding="utf-8").split("\n")[int(line_nr) - 1]
    return any(name in states for _, _, name in tags(line.replace("`", " ")))


def read_states(vault, given):
    if given:
        return set(given.split(","))
    out = subprocess.run(
        ["agenda-core", "--vault-dir", str(vault), "states"], capture_output=True, text=True, check=True
    ).stdout
    return set(json.loads(out)["states"])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("src", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--states", help="comma-separated vocabulary; default: `agenda-core states` on SRC")
    parser.add_argument("--no-core-check", action="store_true", help="skip check 1 (no old agenda-core at hand)")
    args = parser.parse_args()

    src, out = args.src.resolve(), args.out.resolve()
    if out.exists():
        sys.exit(f"{out} exists — give a fresh directory, nothing is overwritten")
    if out == src or src in out.parents or out in src.parents:
        sys.exit("OUT must be outside SRC and SRC outside OUT")

    states = read_states(src, args.states)
    shutil.copytree(src, out, symlinks=True)

    old_tasks, problems, notes, changed, escapes, bulletizations = {}, [], [], 0, set(), []
    for path in markdown_files(src):
        rel = path.relative_to(src).as_posix()
        text = path.read_text(encoding="utf-8")
        lines = text.split("\n")
        code = code_lines(lines)
        new_lines = list(lines)
        for i, line in enumerate(lines):
            address = f"{rel}:{i + 1}"
            if code[i]:
                continue
            task = old_task(line, states)
            if task is None:
                if new_task(line, states):
                    new_lines[i] = escaped(line)
                    escapes.add(address)
                    changed += 1
                continue
            old_tasks[address] = task
            if not BULLET_RE.match(line):
                if line.lstrip()[:1] in ("|", ">"):
                    problems.append(f"{address}: task in a table or blockquote, a bullet would break it: {line.strip()}")
                    continue
                bulletizations.append(f"{address}: {line.strip()}")
            new_lines[i] = converted(line, states)
            changed += new_lines[i] != line
        if new_lines != lines:
            (out / rel).write_text("\n".join(new_lines), encoding="utf-8")

    failures = []

    if not args.no_core_check:
        visible = {a for a in old_tasks if not a.startswith(".agenda/")}
        from_core = core_tasks(src)
        for address in sorted(from_core - visible):
            failures.append(f"check 1: core sees a task the script does not: {address}")
        failures, code_span = (
            [f for f in failures if not state_in_code_span(src, f, states)],
            [f for f in failures if state_in_code_span(src, f, states)],
        )
        for found in code_span:
            notes.append(f"{found.split(': ')[-1]}: old core misreads a state inside `inline code` as a task; it is prose")
        for address in sorted(visible - from_core):
            failures.append(f"check 1: the script sees a task core does not: {address}")

    for path in markdown_files(src):
        rel = path.relative_to(src).as_posix()
        before = path.read_text(encoding="utf-8").split("\n")
        after = (out / rel).read_text(encoding="utf-8").split("\n")
        if len(before) != len(after):
            failures.append(f"check 3: {rel} changed its line count")
            continue
        code = code_lines(after)
        for i, (was, now) in enumerate(zip(before, after)):
            address = f"{rel}:{i + 1}"
            old = old_tasks.get(address)
            new = None if code[i] else new_task(now, states)
            if address in escapes:
                if new is not None:
                    failures.append(f"check 3: escaped bullet still reads as a task: {address}")
                continue
            if old is None:
                if was != now:
                    failures.append(f"check 3: non-task line changed: {address}")
                elif new is not None and not any(address in p for p in problems):
                    failures.append(f"check 3: new task appeared: {address}")
                continue
            if was == now and not BULLET_RE.match(was):
                continue
            if new is None:
                failures.append(f"check 2: task lost: {address}: {was.strip()!r} -> {now.strip()!r}")
            elif new.comparable() != old.comparable():
                failures.append(f"check 2: task changed: {address}: {old.comparable()} -> {new.comparable()}")

    print(f"{len(old_tasks)} tasks, {changed} lines rewritten, into {out}")
    for line in sorted(escapes):
        print(f"escaped: {line}")
    for line in bulletizations:
        print(f"bulletized: {line}")
    for line in notes:
        print(f"note: {line}")
    for line in problems:
        print(f"decide: {line}")
    for line in failures:
        print(f"FAIL {line}")
    if failures or problems:
        sys.exit(1)
    print("all checks passed")


if __name__ == "__main__":
    main()
