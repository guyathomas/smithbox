#!/bin/bash
# mut.sh first last
cd /tmp/claude-0/-home-user/b8620b50-f220-5bb0-805e-1723b0c0505f/scratchpad/nav-stitch/tauri
export RUSTUP_TOOLCHAIN=1.100.0 CARGO_TARGET_DIR=/home/user/target-stitch RUSTFLAGS=
D=crates/sb-navmesh/src/nav_stitch; W=/tmp/claude-0/-home-user/b8620b50-f220-5bb0-805e-1723b0c0505f/scratchpad/tmp-stitch
rm -rf $W/orig; cp -r $D $W/orig
for i in $(seq $1 $2); do
  line=$(sed -n "${i}p" $W/muts.txt); [ -z "$line" ] && break
  file=${line%%@@*}
  LINE="$line" perl -0777 -i -pe 'BEGIN { ($f,$s,$r) = split /@@/, $ENV{LINE}, 3; s/\\n/\n/g for $s,$r; } $n = index($_, $s); if ($n < 0) { print STDERR "NOTFOUND\n" } else { substr($_, $n, length $s) = $r }' $D/$file 2> $W/err
  if grep -q NOTFOUND $W/err; then echo "$i NOTFOUND $line"; continue; fi
  out=$(timeout 200 nice -n 5 cargo test -p sb-navmesh --locked -j 2 --test nav_stitch 2>&1)
  if echo "$out" | grep -q "^error.*could not compile"; then r=NOCOMPILE; elif echo "$out" | grep -q "test result: ok"; then r="*** SURVIVED"; else r="caught by $(echo "$out" | grep -E '^test .*FAILED' | awk '{print $2}' | tr '\n' ' ')"; fi
  echo "$i $r | $line"
  cp $W/orig/$file $D/$file; touch $D/$file
done
echo finished $1 $2
