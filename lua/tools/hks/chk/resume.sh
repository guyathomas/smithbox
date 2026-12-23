#!/bin/bash
# resume.sh <name> [oracle options]: goes on with a pack, then compares
. /home/user/lua-ref/hks/env.sh; cd $H/chk; N=$1; shift
export DOTNET_GCHeapHardLimit=0x80000000 DOTNET_DbgEnableMiniDump=0
rm -f s/$N.pack.current
for i in $(seq 1 2000); do
  [ $(df --output=avail /home | tail -1) -lt 1500000 ] && { echo "$N: stopped, the disk is nearly full"; break; }
  dotnet $H/art-oracle/bin/oracle/release/oracle.dll s/$N s/$N.pack "$@" 2>>s/$N.pack.log >>s/$N.pack.log && break
done
$T/compare s/$N s/$N.pack -v > s/$N.compare
$T/show s/$N.pack > s/$N.show
echo "== $N $(date +%T)"; grep -E "^ +[0-9]+ (T|E|R|X|H|C|F|DIFF|IR D)" s/$N.compare; tail -1 s/$N.show
[ -n "$KEEP" ] || rm -f s/$N.pack
