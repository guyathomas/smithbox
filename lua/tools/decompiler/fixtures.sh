#!/bin/bash
# fixtures.sh: runs the generator ScriptLuadecPasses, which writes the crate's fixtures
cd /home/user/wt/lua-decompiler; AB=/home/user/lua-ref/app/bin/Smithbox.ParityApp/release-linux
timeout ${1:-100} dotnet run --project tauri/parity-app/Smithbox.ParityApp.csproj -c Release-linux -p:Only=ScriptLuadecPasses -p:AppBinaries=$AB --artifacts-path /home/user/lua-ref/decompiler/art -- ScriptLuadecPasses 2>&1 | grep -v MSB3246 | tail -30
find tauri/crates/sb-lua/tests/fixtures/luadec* -type f | xargs ls -la
