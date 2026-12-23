#!/bin/bash
# fixtures.sh: publishes the generator for Windows and writes the fixtures with it under Wine
set -e
W=/home/user/wt/lua-compiler S=/home/user/lua-ref/compiler
AB=/home/user/lua-ref/app/bin/Smithbox.ParityApp/release-linux
mkdir -p -m 700 /run/user/0
cd $W
dotnet publish tauri/parity-app/Smithbox.ParityApp.csproj -c Release-win -r win-x64 --self-contained true \
  -p:Only=ScriptLua50Compiler -p:AppBinaries=$AB --artifacts-path $S/art -o $S/genout 2>&1 | grep -E "error|warn CS" || true
cp src/DSLuaDecompiler/LuaCompiler/LuaNative/lua502.dll $S/genout/
WINEPREFIX=/home/user/lua-ref/wine2 WINEDEBUG=-all timeout -k 5 120 wine $S/genout/Smithbox.ParityApp.exe ScriptLua50Compiler 2>&1 | head -20
