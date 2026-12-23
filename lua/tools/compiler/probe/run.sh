#!/bin/bash
# run.sh <list>: compile each line with the DLL and print the result
set -e
mkdir -p -m 700 /run/user/0
D=/home/user/lua-ref/compiler
$D/probe/pack pack $1.pack < $1
cd $D/hostout && timeout -k 5 60 env WINEPREFIX=/home/user/lua-ref/wine2 WINEDEBUG=-all wine ./host.exe Z:$1.pack Z:$1.out
$D/probe/pack show $1.out < $1
