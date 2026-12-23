#!/bin/sh
# SEEDS=from-to RANDOM_OUT=folder
cp /tmp/check-ed-a/src/SoundRandom.cs /home/user/check-ed-a/tauri/parity-app/Generators/SoundRandom.cs
cd /home/user/check-ed-a/tauri/parity-app && dotnet run --project . -c Release-linux -p:Only=SoundRandom -p:AppBinaries=/home/user/parity-app-build/bin/Smithbox.ParityApp/release-linux --artifacts-path /tmp/check-ed-a/gen-build -- SoundRandom 2>&1 | grep -v "warning" | tail -${LINES_OUT:-60}
rm -f /home/user/check-ed-a/tauri/parity-app/Generators/SoundRandom.cs
