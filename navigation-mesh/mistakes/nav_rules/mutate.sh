#!/bin/bash
# usage: mutate.sh list log
export RUSTUP_TOOLCHAIN=1.100.0 CARGO_TARGET_DIR=/home/user/target-rules
cd /tmp/claude-0/-home-user/b8620b50-f220-5bb0-805e-1723b0c0505f/scratchpad/nav-rules/tauri
T=/tmp/claude-0/-home-user/b8620b50-f220-5bb0-805e-1723b0c0505f/scratchpad/tmp-rules
S=crates/sb-navmesh/src/nav_rules
: > $2
while IFS= read -r line; do
  [ -z "$line" ] && continue
  f=${line%% ### *}; rest=${line#* ### }
  cp $S/$f $T/mut.orig
  if ! LINE="$rest" perl -0777 -e '
      my ($a, $b) = split(/ ### ?/, $ENV{LINE}, 2); $b =~ s/\\&/&/g;
      open(my $h, "<", $ARGV[0]); my $t = <$h>; close $h;
      my $i = index($t, $a); exit 3 if $i < 0; substr($t, $i, length $a) = $b;
      open($h, ">", $ARGV[0]); print $h $t;' $S/$f; then echo "NOTFOUND  $line" >> $2; cp $T/mut.orig $S/$f; continue; fi
  if nice -n 10 cargo test -j 2 -p sb-navmesh --locked --test nav_rules --no-run > $T/mut.log 2>&1; then
    timeout 100 nice -n 10 cargo test -j 2 -p sb-navmesh --locked --test nav_rules > $T/mut.log 2>&1; r=$?
    if [ $r = 0 ]; then echo "SURVIVED  $line" >> $2; else echo "caught($r) $line [$(grep -o '^test .*FAILED' $T/mut.log | awk '{print $2}' | tr '\n' ' ')]" >> $2; fi
  else echo "NOCOMPILE $line :: $(grep -m1 '^error' $T/mut.log)" >> $2; fi
  cp $T/mut.orig $S/$f
done < $1
echo END >> $2
