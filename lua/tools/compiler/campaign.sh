#!/bin/bash
# campaign.sh <mode> <count> <seed...>: random programs through the DLL and the port
. /home/user/lua-ref/compiler/env.sh
m=$1 n=$2; shift 2
for s in $@; do p=$S/run.$m.$s; $C $m $s $n $p.pack; $S/dll.sh $p.pack $p.out > /dev/null; echo "$m $s: $($C check $p.pack $p.out 2)"; rm -f $p.pack $p.out; done
