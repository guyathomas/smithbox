#!/bin/sh
# RANDOM_OUT=folder [ONLY=name]
T=/home/user/check-ed-a/tauri/crates/ed-sound/tests
cat /tmp/check-ed-a/src/base.rs /tmp/check-ed-a/src/random_part.rs > $T/random.rs
cd /home/user/check-ed-a/tauri && CARGO_TARGET_DIR=/home/user/target-slot-4 cargo test --offline -q -p ed-sound --test random -- --nocapture 2>&1 | grep -v "^warning\|^ *|\|^ *=" | grep -E "projects,|^SAVED|^error|panicked|test result| --> " | grep -v -- "-->" | tail -${LINES_OUT:-30}
rm -f $T/random.rs
