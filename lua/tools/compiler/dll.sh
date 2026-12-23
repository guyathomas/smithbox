#!/bin/bash
# dll.sh <in.pack> <out.pack>: compiles a pack with the real DLL, under Wine
set -e
mkdir -p -m 700 /run/user/0
in=$(realpath $1) out=$(realpath -m $2)
cd /home/user/lua-ref/compiler/hostout
timeout -k 5 ${T:-600} env WINEPREFIX=/home/user/lua-ref/wine2 WINEDEBUG=-all wine ./host.exe "Z:$in" "Z:$out" 2>&1 | head -5
