#!/bin/bash
# run.sh <name> <count> <seed> [budget]: generate, compile, strip a third, C# with IR, compare
. /home/user/lua-ref/decompiler/check/env.sh; cd $K
D=sets/$1; rm -rf $D; mkdir -p $D
$T/gen $D/lua $2 $3 $4
$O/compile.sh $D/lua $D/luac | head -c 300
echo "compile errors: $(ls $D/luac | grep -c err$)"; mkdir $D/err; find $D/luac -name '*.err' -exec mv -t $D/err {} +
$T/strip_some $D/luac 3
$O/oracle.sh $OPT $D/luac $D/cs.pack --timeout ${TIMEOUT:-2000} ${IR---ir} 2>&1 | grep -v Abort
$T/cmp $D/luac $D/cs.pack
du -sh $D/cs.pack
