#!/bin/sh
cd /home/user/check-ed-a/tauri/parity-app && dotnet run --project . -c Release-linux -p:Only=ScriptSoundBackend -p:AppBinaries=/home/user/parity-app-build/bin/Smithbox.ParityApp/release-linux --artifacts-path /tmp/check-ed-a/gen-build -- ScriptSoundBackend 2>&1 | grep -v "warning" | tail -40
