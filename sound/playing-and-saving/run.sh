#!/bin/sh
# Puts the checks behind a copy of tests/backend.rs, and runs those whose name begins with $1
cd /home/user/check-ed-b/tauri || exit 1
{ sed 's#^//!#//#' crates/ed-sound/tests/backend.rs; cat /tmp/check-ed-b/src/checks*.rs; } > crates/ed-sound/tests/check_b.rs
export CARGO_TARGET_DIR=/home/user/target-slot-5 TMPDIR=/tmp/check-ed-b/tmp
export VGMSTREAM_CLI=/tmp/claude-0/-home-user/2072cb61-d9f5-58a3-94e1-4c44145d1546/scratchpad/vgm/linux/vgmstream-cli
name=$1; shift
cargo test -q -p ed-sound --test check_b "$@" -- --include-ignored --nocapture --test-threads=1 "$name" 2>&1 | grep --line-buffered -v "^warning\|^$"
