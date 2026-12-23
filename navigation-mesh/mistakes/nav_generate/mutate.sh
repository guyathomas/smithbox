#!/bin/bash
# mutate.sh list: tries each mistake and says whether the tests notice
T=/tmp/claude-0/-home-user/b8620b50-f220-5bb0-805e-1723b0c0505f/scratchpad/tmp-generate
export RUSTUP_TOOLCHAIN=1.100.0 CARGO_TARGET_DIR=/home/user/target-generate-mut
cd /tmp/claude-0/-home-user/b8620b50-f220-5bb0-805e-1723b0c0505f/scratchpad/tmp-generate/mut/tauri
S=crates/sb-navmesh/src/nav_generate
rm -rf $T/orig; cp -r $S $T/orig
while IFS=$'\t' read -r name file sub; do
  [ -z "$name" ] && continue
  perl -0777 -pe "$sub" < $T/orig/$file.rs > $S/$file.rs
  if cmp -s $T/orig/$file.rs $S/$file.rs; then echo "$name: NOT APPLIED"; continue; fi
  if ! nice -n 10 timeout 300 cargo test -p sb-navmesh --locked -j 2 --test nav_generate > $T/m.txt 2>&1 < /dev/null; then
    if grep -q "could not compile" $T/m.txt; then echo "$name: DOES NOT COMPILE"; else echo "$name: noticed ($(grep -o '[0-9]* of [0-9]* cases differ' $T/m.txt | tr '\n' ' ')$(grep -c 'panicked' $T/m.txt) panics)"; fi
  else echo "$name: UNNOTICED"; fi
  cp $T/orig/$file.rs $S/$file.rs
done < $1
cp $T/orig/* $S/
echo finished
