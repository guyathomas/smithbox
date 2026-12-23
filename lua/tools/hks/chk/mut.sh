#!/bin/bash
# mut.sh [names]: one change after the other in a copy of the crate, and whether the tests notice
cd /home/user/lua-ref/hks/chk/mut/tauri
export CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=/home/user/lua-ref/target-hks/mut
S=crates/sb-lua/src/luadec_hks
while IFS='|' read -r name file expr; do
  :
done < /dev/null
grep -v '^#' ../../${LIST:-muts.txt} | while read -r line; do
  name=${line%%|*}; rest=${line#*|}; file=$S/${rest%%|*}.rs; expr=${rest#*|}
  [ -n "$1" ] && [[ " $* " != *" $name "* ]] && continue
  cp $file /home/user/lua-ref/hks/chk/mut.orig
  perl -0pi -e "$expr" $file
  if cmp -s $file /home/user/lua-ref/hks/chk/mut.orig; then echo "$name: NOT APPLIED"; continue; fi
  out=$(cargo test -p sb-lua --locked --offline --test luadec_hks --no-fail-fast 2>&1)
  if echo "$out" | grep -q "^error.*could not compile"; then echo "$name: does not compile"; echo "$out" | grep -A6 "^error" | head -8
  elif echo "$out" | grep -q "test result: FAILED"; then echo "$name: noticed by $(echo "$out" | grep -E '^test .*FAILED' | awk '{print $2}' | sort | tr '\n' ' ')"
  else echo "$name: NOT NOTICED"; fi
  cp /home/user/lua-ref/hks/chk/mut.orig $file
done
echo ALLDONE
