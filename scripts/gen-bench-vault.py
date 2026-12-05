#!/usr/bin/env python3
"""Deterministic benchmark vault: 3,000 files, ~23k tasks.

usage: gen-bench-vault.py [OUT]   (default /tmp/claude-1000/agenda-bench-vault)

Nested folders, tags, properties, dates, @ids, wikilinks, code fences, journal days.
Never write inside the repo. OUT is replaced if it exists.
"""
import os
import random
import shutil
import sys

OUT = sys.argv[1] if len(sys.argv) > 1 else "/tmp/claude-1000/agenda-bench-vault"
FILES, TASKS = 3000, 23000
STATES = ["TODO", "DOING", "DONE", "WAITING", "NEXT", "CANCELLED"]
TAGS = ["x", "work", "home", "bug", "idea", "garden", "read", "call", "plan", "review"]
WORDS = ("alpha beta gamma delta river stone cloud paper engine window garden harbor "
         "violet copper signal market planet ladder button circuit").split()
FOLDERS = ["projects/a", "projects/b", "projects/c/deep", "areas/health", "areas/money",
           "notes/ideas", "notes/reading", "archive/2024", "archive/2025"]

if os.path.exists(OUT):
    shutil.rmtree(OUT)
rng = random.Random(1206)

paths = []
for i in range(FILES):
    if i < 400:
        paths.append(f"journal/2026-{1 + i // 31:02d}-{1 + i % 28:02d}-{i}.md")
    else:
        paths.append(f"{FOLDERS[i % len(FOLDERS)]}/note-{i}.md")

next_id = [1]


def sentence():
    return " ".join(rng.choice(WORDS) for _ in range(rng.randint(2, 6)))


def task(indent):
    parts = [f"{'  ' * indent}* {rng.choice(STATES)} {sentence()}"]
    if rng.random() < 0.5:
        parts.append(" ".join("#" + t for t in rng.sample(TAGS, rng.randint(1, 2))))
    if rng.random() < 0.3:
        parts.append(f"@due(2026-{rng.randint(1, 12):02d}-{rng.randint(1, 28):02d})")
    if rng.random() < 0.2:
        parts.append(f"@effort({rng.randint(1, 8)})")
    if rng.random() < 0.15:
        parts.append(f"@id({next_id[0]})")
        next_id[0] += 1
    if rng.random() < 0.15:
        parts.append(f"[[{rng.choice(paths)[:-3]}]]")
    return " ".join(parts)


per_file = TASKS // FILES
extra = TASKS - per_file * FILES
for i, p in enumerate(paths):
    n = per_file + (1 if i < extra else 0)
    lines = [f"# {sentence()}", "", sentence(), ""]
    depth = 0
    for _ in range(n):
        depth = max(0, min(3, depth + rng.choice([-1, 0, 0, 1])))
        lines.append(task(depth))
        if rng.random() < 0.1:
            lines.append("  " * (depth + 1) + sentence())
        if rng.random() < 0.05:
            lines += ["```", f"* TODO inside fence {sentence()} #x", "```"]
    full = os.path.join(OUT, p)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    with open(full, "w") as f:
        f.write("\n".join(lines) + "\n")

print(f"{FILES} files under {OUT}, {next_id[0] - 1} ids")
