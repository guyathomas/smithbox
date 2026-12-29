#!/usr/bin/env bash
# Assemble and test an already-built, native release. No upload or publication.
set -euo pipefail
if [[ $# -ne 2 ]]; then
    echo "Usage: bash packaging/package-native.sh <binary-directory> <new-output-directory>" >&2
    exit 2
fi
binaries=$(cd "$1" && pwd)
mkdir -p "$(dirname "$2")"
mkdir "$2"
output=$(cd "$2" && pwd)
cd "$(dirname "$0")/.."
case "$(uname -s):$(uname -m)" in
    Darwin:arm64)
        target=macos-aarch64
        bash packaging/build-decoder.sh "$output/audio"
        decoder="$output/audio/vgmstream-cli"
        # Keep the unmodified source archives and the build instructions with this build.
        COPYFILE_DISABLE=1 tar -cf "$output/Smithbox-Tauri-decoder-sources.tar" \
            -C "$output/audio" downloads -C "$PWD/packaging" build-decoder.sh decoder-sources.txt README.md
        ;;
    Linux:x86_64) target=linux-x86_64; download=vgmstream-linux.zip ;;
    MINGW*:x86_64|MSYS*:x86_64) target=windows-x86_64; download=vgmstream-win64.zip ;;
    *) echo "No portable build for this host." >&2; exit 1 ;;
esac
if [[ $target != macos-aarch64 ]]; then
    decoder="$output/$download"
    curl --proto '=https' --proto-redir '=https' --fail --silent --show-error --location --retry 3 \
        "https://github.com/vgmstream/vgmstream/releases/download/r2168/$download" -o "$decoder"
fi
"$binaries/smithbox-package" "$binaries" "$decoder" "$output"
bash packaging/verify-native.sh "$output/Smithbox-Tauri-$target.sbpackage" "$output/test"
