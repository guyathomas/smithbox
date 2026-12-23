#!/bin/sh
# wincheck.sh <worktree> <target dir>: runs sb-lua's tests as Windows programs under Wine
cd "$1/tauri" || exit 1
mkdir -p -m 700 /run/user/0
export CARGO_TARGET_DIR="$2" CARGO_BUILD_JOBS=2 WINEPREFIX=/home/user/lua-ref/wine2 WINEDEBUG=-all
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
cargo test -p sb-lua --locked --target x86_64-pc-windows-gnu 2>&1 | grep -E '^(test result|error|failures|test .*FAILED|     Running)'
