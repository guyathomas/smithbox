#!/bin/bash
# check_set.sh <name>: compares s/<name>/hks with the C#, and what differs once more with the fixed C#; keeps the summary only
. /home/user/lua-ref/hks/env.sh; cd $H; N=$1
./oracle.sh s/$N/hks s/$N/cs.pack --timeout ${TIMEOUT:-3000} $ORACLE_OPTIONS
$T/compare s/$N/hks s/$N/cs.pack -v > s/$N/compare.log
$T/show s/$N/cs.pack > s/$N/show.log
mkdir -p s/$N/diff
grep "^=== " s/$N/compare.log | awk '{print $2}' | while read f; do cp s/$N/hks/$f s/$N/diff/; done
echo "== $N: $(ls s/$N/hks | wc -l) files, $(tail -1 s/$N/show.log)"
grep -vE "^(===|IR|---| *basic|[ A-Za-z].*)" s/$N/compare.log | grep -E "^ *[0-9]+ [A-Z]" ; grep -E "^ +[0-9]+ (T|E|R|X|H|C|F|DIFF|IR D)" s/$N/compare.log | sort -u
if [ "$(ls s/$N/diff)" ]; then
  ./oracle.sh -p s/$N/diff s/$N/diff.pack --timeout 5000 $ORACLE_OPTIONS
  echo "with the C# fixed:"; $T/compare s/$N/diff s/$N/diff.pack
fi
rm -f s/$N/cs.pack
