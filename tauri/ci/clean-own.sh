#!/bin/sh
# Removes our own crates from the build folder and keeps the third-party ones. Run it when a build folder
# (CARGO_TARGET_DIR) was used by another worktree before.
cd "$(dirname "$0")/.." || exit 1
cargo metadata --no-deps --offline --format-version 1 | grep -o '"name":"[^"]*","version":"[^"]*","id":"path' |
  cut -d'"' -f4 | sed 's/^/-p /' | xargs cargo clean --offline
