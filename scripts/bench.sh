#!/usr/bin/env bash
# usage: bench.sh <vault> [agenda-core binary]   release build, best of 5, seconds.
# `index` runs on a copy. Nothing else should be running.
set -eu
VAULT=$(realpath "$1")
BIN=${2:-$(dirname "$0")/../target/release/agenda-core}
BIN=$(realpath "$BIN")
COPY=$(mktemp -d)
trap 'rm -rf "$COPY"' EXIT

best() { # label, vault, args...
  local label=$1 vault=$2; shift 2
  local b=999999 s e t
  for _ in 1 2 3 4 5; do
    s=$(date +%s%N)
    AGENDA_VAULT_DIR=$vault "$BIN" "$@" >/dev/null
    e=$(date +%s%N)
    t=$(( (e - s) / 1000000 ))
    [ "$t" -lt "$b" ] && b=$t
  done
  printf '%-34s %6d ms\n' "$label" "$b"
}

FILE=$(AGENDA_VAULT_DIR=$VAULT "$BIN" files | python3 -c 'import json,sys; print(sorted(json.load(sys.stdin)["files"])[1500])')
UID_=$(AGENDA_VAULT_DIR=$VAULT "$BIN" get --query 'uid:5' | python3 -c 'import json,sys; print(json.load(sys.stdin)[0]["uid"])')  # may have no children: times the query path

best "get"                         "$VAULT" get
best "get tag:x"                   "$VAULT" get --query 'tag:x'
best "get parent:$UID_"            "$VAULT" get --query "parent:$UID_"
best "get file: --include-children" "$VAULT" get --query "file:$FILE" --include-children
best "search alpha"                "$VAULT" search --text alpha
best "search-bullets alpha"        "$VAULT" search-bullets --text alpha
best "backlinks --path"            "$VAULT" backlinks --path "$FILE"
best "links"                       "$VAULT" links
best "backlinks --uid (no hits)"   "$VAULT" backlinks --uid zzzzzz
best "file-references"             "$VAULT" file-references --path "$FILE"
best "file-move --dry-run"         "$VAULT" file-move --from "$FILE" --to "moved/$(basename "$FILE")" --dry-run
b=999999
for _ in 1 2 3 4 5; do
  rm -rf "$COPY"; mkdir "$COPY"; cp -r "$VAULT/." "$COPY"
  s=$(date +%s%N)
  AGENDA_VAULT_DIR=$COPY "$BIN" index >/dev/null
  e=$(date +%s%N)
  t=$(( (e - s) / 1000000 ))
  [ "$t" -lt "$b" ] && b=$t
done
printf '%-34s %6d ms\n' "index (fresh copy each run)" "$b"
