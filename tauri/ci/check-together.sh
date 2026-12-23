#!/bin/sh
# Merges the given branches onto main in the local branch check/together and runs all checks on the result:
#   sh tauri/ci/check-together.sh <branch>...
# Merge the pull requests of these branches only at the commits it names, and in the same order. It needs a clean worktree of its own.
set -e
cd "$(git rev-parse --show-toplevel)"
[ -z "$(git status --porcelain)" ] || { echo "The worktree has uncommitted changes." >&2; exit 1; }
git fetch -q origin main
git checkout -q -B check/together origin/main
for branch in "$@"; do
  git fetch -q origin "$branch"
  echo "$branch $(git rev-parse FETCH_HEAD)"
  git merge --no-edit -q FETCH_HEAD || { git merge --abort; echo "$branch conflicts with main or with a branch before it." >&2; exit 1; }
done
(cd tauri/ui && pnpm install --frozen-lockfile)
sh tauri/ci/check.sh
