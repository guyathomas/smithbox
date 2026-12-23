#!/bin/bash
# run_set.sh <name> <count> <seed> [generate options]: generates, compiles, strips a third, decompiles with C# and compares
. /home/user/lua-ref/decompiler/env.sh; cd /home/user/lua-ref/decompiler
IR=""; [ "$ORACLE_OPTIONS" ] && IR="$ORACLE_OPTIONS"
N=$1; C=$2; S=$3; shift 3
rm -rf "sets/$N"; mkdir -p "sets/$N"
$T/generate sets/$N/lua $C $S "$@"
./compile.sh sets/$N/lua sets/$N/luac | head -3
find sets/$N/luac -name '*.err' | wc -l
find sets/$N/luac -name '*.err' -exec mv -t sets/$N {} +
$T/strip sets/$N/luac sets/$N/stripped 3
find sets/$N/stripped -name 's_*' -exec mv -t sets/$N/luac {} +
./oracle.sh sets/$N/luac sets/$N/cs.pack --timeout ${TIMEOUT:-2000} $IR 2>&1 | grep -v Abort
$T/compare sets/$N/luac sets/$N/cs.pack
