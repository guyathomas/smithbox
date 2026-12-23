#!/bin/bash
# usage: mutate.sh <list>; each line: file<TAB>from<TAB>to (plain text, must occur once). In src/backend of my worktree.
cd /home/user/check-ed-a/tauri || exit 1
export CARGO_TARGET_DIR=/home/user/target-slot-4 CARGO_BUILD_JOBS=3
D=crates/ed-sound/src/backend
while IFS=$'\t' read -r file from to; do
  [ -z "$file" ] && continue
  git checkout -q -- $D
  FROM="$from" TO="$to" perl -0pi -e 'BEGIN{$f=$ENV{FROM};$t=$ENV{TO};$f=~s/\\n/\n/g} $n=()=/\Q$f\E/g; if($n!=1){warn "NOT ONCE ($n): $f\n"} s/\Q$f\E/$t/' $D/$file
  out=$(timeout 200 cargo test --offline -q -p ed-sound --test backend 2>&1); code=$?
  if echo "$out" | grep -q "^error\(\[\|: could not\)" ; then r="NO COMPILE"; elif [ $code = 0 ]; then r="SURVIVED"; else r="caught $(echo "$out" | grep -E '^    [a-z_:]+$' | sort -u | tr -d ' ' | tr '\n' ',' | cut -c1-90)"; fi
  echo "$r	$file	${from:0:90} -> ${to:0:90}"
done < "$1"
git checkout -q -- $D
echo finished
