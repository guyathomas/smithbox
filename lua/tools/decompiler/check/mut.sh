#!/bin/bash
# mut.sh <name> <in dir> <count> <seed> [max bytes]: mutates, C# with IR, compare
. /home/user/lua-ref/decompiler/check/env.sh; cd $K
D=sets/$1; rm -rf $D; mkdir -p $D
$T/mutate $2 $D/f $3 $4 $5 $6 $7
$O/oracle.sh $OPT $D/f $D/cs.pack --timeout ${TIMEOUT:-1500} ${IR---ir} 2>&1 | grep -v Abort
$T/cmp $D/f $D/cs.pack
du -sh $D/cs.pack; $T/why $D/cs.pack > $D/why.txt
