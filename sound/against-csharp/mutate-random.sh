#!/bin/bash
# As mutate.sh, with the random projects of $RANDOM_OUT in place of the shipped tests. Says how many differences there are.
cd /home/user/check-ed-a/tauri || exit 1
D=crates/ed-sound/src/backend
while IFS=$'\t' read -r file from to; do
  [ -z "$file" ] && continue
  git checkout -q -- $D
  if [ "$file" != none ]; then
  FROM="$from" TO="$to" perl -0pi -e 'BEGIN{$f=$ENV{FROM};$t=$ENV{TO};$f=~s/\\n/\n/g} $n=()=/\Q$f\E/g; if($n!=1){warn "NOT ONCE ($n): $f\n"} s/\Q$f\E/$t/' $D/$file
  fi
  r=$(REPORT=/tmp/check-ed-a/report-mut.txt /tmp/check-ed-a/run-random.sh | grep -E "projects,|^error" | head -2 | tr '\n' ' ')
  echo "$r	$file	${from:0:90} -> ${to:0:90}"
done < "$1"
git checkout -q -- $D
echo finished
