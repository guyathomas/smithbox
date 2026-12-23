#!/bin/bash
# fixtures.sh: runs the generator of the repository
cd /home/user/wt/lua-hks && dotnet run --project tauri/parity-app/Smithbox.ParityApp.csproj -c Release-linux -p:Only=ScriptLuadecHks -p:AppBinaries=/home/user/lua-ref/app/bin/Smithbox.ParityApp/release-linux --artifacts-path /home/user/lua-ref/hks/art -- ScriptLuadecHks
