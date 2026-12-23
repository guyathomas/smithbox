#!/bin/sh
# FROM TO STEP: chunks of seeds, each in a process of its own (each open project keeps ~80 MB)
B=/tmp/check-ed-a/gen-build/bin/Smithbox.ParityApp/release-linux/Smithbox.ParityApp.dll
cd /home/user/check-ed-a/tauri/parity-app
s=$1
while [ $s -lt $2 ]; do e=$((s+$3)); [ $e -gt $2 ] && e=$2
  SEEDS=$s-$e timeout 400 dotnet $B SoundRandom > /tmp/check-ed-a/chunk$1.txt 2>&1; echo "$s-$e exit $?"
  grep SEED /tmp/check-ed-a/chunk$1.txt | cut -c1-200
  s=$e; done
echo finished
