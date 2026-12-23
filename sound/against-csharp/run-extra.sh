#!/bin/sh
# Runs the tests of src/extra.rs
T=/home/user/check-ed-a/tauri/crates/ed-sound/tests
cat /tmp/check-ed-a/src/base.rs /tmp/check-ed-a/src/random_part.rs /tmp/check-ed-a/src/extra.rs > $T/random.rs
cd /home/user/check-ed-a/tauri && CARGO_TARGET_DIR=/home/user/target-slot-4 RANDOM_OUT=/tmp/check-ed-a/hand cargo test --offline -q -p ed-sound --test random -- --nocapture --skip random_projects --skip vgmstream 2>&1 | grep -E "^error|SECOND|STUCK|panicked|left|right|test result" | cut -c1-600
rm -f $T/random.rs
