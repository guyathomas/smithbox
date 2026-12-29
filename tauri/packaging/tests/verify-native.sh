#!/usr/bin/env bash
# Exercise the release script with a disposable test runner. No native binaries run.
set -euo pipefail
work="$1/path with spaces"
mkdir "$work"
export PATH="$work:$PATH"
cat > "$work/uname" <<'SH'
#!/usr/bin/env bash
if [[ $1 == -s ]]; then echo "$system"; else echo "$arch"; fi
SH
cat > "$work/cygpath" <<'SH'
#!/usr/bin/env bash
[[ $1 == -am ]] && printf 'C:%s\n' "$2"
SH
cat > "$work/cargo" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
test_name=${!#}
echo "$test_name" >> "$log"
[[ $SMITHBOX_PACKAGE == "$native$package" && $SMITHBOX_VERIFY_OUTPUT == "$native$destination" ]]
case "$test_name" in
    pack::tests::installs_packaged_release)
        mkdir -p "$(dirname "$decoder")"
        : > "$decoder" ;;
    the_real_vgmstream) [[ $VGMSTREAM_CLI == "$native$decoder" ]] ;;
    *) exit 1 ;;
esac
if [[ $test_name == "$skip" ]]; then
    echo "test result: ok. 0 passed; 0 failed; 0 ignored"
else
    echo "test result: ok. 1 passed; 0 failed; 0 ignored"
fi
SH
chmod +x "$work"/{uname,cygpath,cargo}
export system arch native package destination decoder skip log
for system in Linux Darwin MINGW64_NT; do
    native=''
    case $system in
        Linux) arch=x86_64; target=linux-x86_64 ;;
        Darwin) arch=arm64; target=macos-aarch64 ;;
        MINGW*) arch=x86_64; target=windows-x86_64; native=C: ;;
    esac
    package="$work/Smithbox-Tauri-$target.sbpackage"
    log="$work/$system.log"
    : > "$package"
    if bash verify-native.sh "$package" "$work/missing/output" 2>/dev/null; then exit 1; fi
    if bash verify-native.sh "$work/missing/${package##*/}" "$work/output" 2>/dev/null; then exit 1; fi
    [[ ! -e $log ]]
    for skip in pack::tests::installs_packaged_release the_real_vgmstream none; do
        destination="$work/$system-$skip"
        decoder="$destination/Smithbox-Tauri-3.0.0/vgmstream/vgmstream-cli"
        if [[ -n $native ]]; then decoder+=.exe; fi
        if [[ $skip == none ]]; then
            bash verify-native.sh "$package" "$destination"
            [[ $(tail -1 "$log") == the_real_vgmstream ]]
        elif bash verify-native.sh "$package" "$destination" 2>/dev/null; then
            echo "Verification accepted zero matching tests for $skip" >&2
            exit 1
        fi
    done
done
