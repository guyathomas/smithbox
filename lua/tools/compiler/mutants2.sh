#!/bin/bash
# Deliberate mistakes in the port, one at a time: the tests must notice
. /home/user/lua-ref/compiler/env.sh
D=$W/crates/sb-lua/src/lua50_compiler
cd $W
m() { # file, perl substitution
  perl -0pi -e "$2" $D/$1
  if git diff --quiet -- $D; then echo "NO CHANGE  $1  $2"; return; fi
  if out=$(timeout 300 cargo test -p sb-lua --locked 2>&1); then echo "SURVIVED   $1  $2"; else
    if echo "$out" | grep -q "^error\(\[\|: could not compile\)" && ! echo "$out" | grep -q "test result: FAILED"; then echo "NO BUILD   $1  $2"; else echo "caught     $1  $2"; fi; fi
  git checkout -q -- $D
}
