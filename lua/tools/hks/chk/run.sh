#!/bin/bash
# run.sh <name> [oracle options]
. /home/user/lua-ref/hks/env.sh; cd $H/chk; N=$1; shift
$H/oracle.sh s/$N s/$N.pack "$@"
$T/compare s/$N s/$N.pack -v > s/$N.compare
$T/show s/$N.pack > s/$N.show
echo "== $N $(date +%T)"; grep -E "^ +[0-9]+ (T|E|R|X|H|C|F|DIFF|IR D)" s/$N.compare; tail -1 s/$N.show
rm -f s/$N.pack
