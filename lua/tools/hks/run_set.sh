#!/bin/bash
# run_set.sh <name> <count> <seed> [generate options]: generates, compiles, decompiles with C# and compares
. /home/user/lua-ref/hks/env.sh; cd $H
N=$1; C=$2; S=$3; shift 3
mkdir -p "s/$N"
$T/generate s/$N/lua $C $S "$@"
hksc s/$N/lua s/$N/hks $S
./check_set.sh $N
