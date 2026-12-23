#!/bin/sh
# Fails when two files in ui/src differ only in case, or only in `.ts`: `Shell.svelte` and `shell.svelte.ts` are both
# `./shell.svelte` to an import, and Windows then takes the wrong one.
cd "$(dirname "$0")/.." || exit 1
same=$(git ls-files ui/src | sed 's/\.ts$//' | tr '[:upper:]' '[:lower:]' | sort | uniq -d)
[ -z "$same" ] || { echo "These names are the same on Windows:"; echo "$same"; exit 1; }
