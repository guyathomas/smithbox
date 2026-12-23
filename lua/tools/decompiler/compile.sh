#!/bin/bash
# compile.sh <in dir with .lua> <out dir>: the real lua502.dll under Wine
mkdir -p -m 700 /run/user/0; mkdir -p "$2"
IN=$(realpath "$1"); OUT=$(realpath "$2")
cd /home/user/lua-ref/dllhost && WINEPREFIX=/home/user/lua-ref/wine2 WINEDEBUG=-all wine out/dllhost.exe "$IN" "$OUT" 2>&1 | head -20
