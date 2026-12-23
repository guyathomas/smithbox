#!/bin/sh
# As run.sh, with the real cpal on an ALSA device that is only a clock
cd /home/user/check-ed-b/tauri || exit 1
sed -i 's/^pub use output::{AudioFormat,/pub use output::{default_output, AudioFormat,/' crates/ed-sound/src/backend/mod.rs
export ALSA_CONFIG_PATH=/usr/share/alsa/alsa.conf:/tmp/check-ed-b/asound.conf
/tmp/check-ed-b/run.sh "$1" --features audio
git -C /home/user/check-ed-b checkout -q -- tauri/crates/ed-sound/src/backend/mod.rs
