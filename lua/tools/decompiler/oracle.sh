#!/bin/bash
# oracle.sh [-p] <in dir> <out pack> [options]: runs the C# decompiler until every file has a result; -p: patched build
D=art-oracle; [ "$1" = "-p" ] && { D=art-patched; shift; }
export DOTNET_GCHeapHardLimit=0x80000000 DOTNET_DbgEnableMiniDump=0
rm -f "$2" "$2.current"
for i in $(seq 1 3000); do
  dotnet /home/user/lua-ref/decompiler/$D/bin/oracle/release/oracle.dll "$@" 2>>"$2.log" >>"$2.log" && exit 0
done
