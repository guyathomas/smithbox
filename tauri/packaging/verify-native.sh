#!/usr/bin/env bash
# Only for an archive just built in this checkout. Runs its audio decoder.
set -euo pipefail
if [[ $# -ne 2 ]]; then
    echo "Usage: bash packaging/verify-native.sh <package> <new-directory>" >&2
    exit 2
fi
case "$(uname -s):$(uname -m)" in
    Darwin:arm64) target=macos-aarch64; cli=vgmstream-cli ;;
    Linux:x86_64) target=linux-x86_64; cli=vgmstream-cli ;;
    MINGW*:x86_64|MSYS*:x86_64) target=windows-x86_64; cli=vgmstream-cli.exe ;;
    *) echo "No portable decoder for this host." >&2; exit 1 ;;
esac
if [[ $(basename "$1") != "Smithbox-Tauri-$target.sbpackage" ]]; then
    echo "Expected the package for $target." >&2
    exit 1
fi

# Use a path visible to native Cargo processes even from Git Bash.
native_path() {
    if [[ $target == windows-x86_64 ]]; then cygpath -am "$1"; else printf '%s\n' "$1"; fi
}
# Resolve parents separately. A successful basename in the same assignment
# would hide a failed cd and turn the requested path into /<basename>.
package_parent=$(cd "$(dirname "$1")" && pwd)
output_parent=$(cd "$(dirname "$2")" && pwd)
output="$output_parent/$(basename "$2")"
if [[ ! -f $1 || -e $output || -L $output ]]; then
    echo "Expected an existing package and a new verification directory." >&2
    exit 1
fi
SMITHBOX_PACKAGE=$(native_path "$package_parent/$(basename "$1")")
SMITHBOX_VERIFY_OUTPUT=$(native_path "$output")
export SMITHBOX_PACKAGE SMITHBOX_VERIFY_OUTPUT
cd "$(dirname "$0")/.."

# libtest exits successfully when an exact filter selects zero tests.
verify_one() {
    local name=$1 report
    shift
    if ! report=$(cargo test --release --locked "$@" -- --ignored --exact --color never "$name"); then
        printf '%s\n' "$report" >&2
        return 1
    fi
    printf '%s\n' "$report"
    if ! grep -Eq '^test result: ok\. 1 passed; 0 failed;' <<< "$report"; then
        echo "Expected one passing verification test for $name." >&2
        return 1
    fi
}

verify_one pack::tests::installs_packaged_release -p sb-release --lib
executables=("$output"/Smithbox-Tauri-*/vgmstream/"$cli")
[[ ${#executables[@]} -eq 1 && -f ${executables[0]} ]]
VGMSTREAM_CLI=$(native_path "${executables[0]}")
export VGMSTREAM_CLI
verify_one the_real_vgmstream -p ed-sound --test backend
