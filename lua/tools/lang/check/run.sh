#!/bin/bash
# run.sh <kind> <seed> <count> [files]
f=/home/user/lua-ref/lang/check/out/$1-$2.bin
dotnet /home/user/lua-ref/lang/check/art/bin/check/release/check.dll $1 $f ${@:2} && /home/user/lua-ref/target-lang/release/check $f
rm -f $f
