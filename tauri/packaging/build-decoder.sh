#!/usr/bin/env bash
# Build the r2168 CLI for Apple silicon. A Linux run checks the same source
# recipe. Smithbox uses the official release ZIP on Linux and Windows.
set -euo pipefail
if [[ $# -ne 1 ]]; then
    echo "Usage: bash packaging/build-decoder.sh <new-build-directory>" >&2
    exit 2
fi
manifest=$(cd "$(dirname "$0")" && pwd)/decoder-sources.txt
cache=''
if [[ -n ${SMITHBOX_DECODER_ARCHIVES:-} ]]; then
    cache=$(cd "$SMITHBOX_DECODER_ARCHIVES" && pwd)
fi
mkdir -p "$(dirname "$1")"
output="$(cd "$(dirname "$1")" && pwd -P)/$(basename "$1")"
# FFmpeg refuses to configure an out-of-tree build with spaces in the source path.
if [[ $output == *[[:space:]]* ]]; then
    echo "FFmpeg needs a build directory without whitespace in its full path: $output" >&2
    exit 2
fi
mkdir "$output"
cd "$output"
mkdir downloads sources pkg-empty
while read -r name digest url || [[ -n "$name" ]]; do
    archive="downloads/$name.tar"
    if [[ -n "$cache" ]]; then
        cp "$cache/$name.tar" "$archive"
    else
        curl --proto '=https' --proto-redir '=https' --fail --silent --show-error --location --retry 3 "$url" -o "$archive"
    fi
    printf '%s  %s\n' "$digest" "$archive" | shasum -a 256 -c -
    mkdir "sources/$name"
    tar -x --strip-components=1 -C "sources/$name" -f "$archive"
done < "$manifest"

# A release tarball has no Git metadata. Never pick up the outer checkout's tag.
printf '#define VGMSTREAM_VERSION "r2168"\n' > sources/vgmstream/version_auto.h
# Older CELT releases predate Apple silicon. Use vgmstream's own compatibility files.
for directory in sources/celt-*; do
    cp sources/vgmstream/cmake/autoconf/config.{guess,sub} "$directory/"
done

# r2168 passes -static to FFmpeg's compiler probe even with BUILD_STATIC=OFF.
# macOS supplies no static system runtime. Keep --enable-static and
# --disable-shared for the codec archives, with the host's normal linker.
# FFmpeg's --disable-everything still detects Apple video frameworks. The
# audio-only CLI links the archives without those frameworks.
recipe=sources/vgmstream/cmake/dependencies/ffmpeg.cmake
cp "$recipe" "$recipe.upstream"
sed -e '/^[[:space:]]*--extra-libs=-static[[:space:]]*$/d' \
    -e 's/--disable-everything$/--disable-everything --disable-autodetect/' \
    -e '/^[[:space:]]*--extra-cflags=--static[[:space:]]*$/d' "$recipe.upstream" > "$recipe"
grep -F -- '--disable-autodetect' "$recipe" >/dev/null

# Static codecs with a normal system runtime. BUILD_STATIC also requests
# a static libc on Darwin. An empty pkg-config search avoids Homebrew Opus.
export PKG_CONFIG_LIBDIR="$PWD/pkg-empty" PKG_CONFIG_PATH=''
cmake -S sources/vgmstream -B build -DCMAKE_BUILD_TYPE=Release \
    -DBUILD_CLI=ON -DBUILD_SHARED_LIBS=OFF -DBUILD_STATIC=OFF -DBUILD_AUDACIOUS=OFF -DBUILD_V123=OFF \
    -DFFMPEG_PATH="$PWD/sources/ffmpeg" -DMPEG_PATH="$PWD/sources/mpg123" -DOGG_PATH="$PWD/sources/ogg" \
    -DVORBIS_PATH="$PWD/sources/vorbis" -DSPEEX_PATH="$PWD/sources/speex" \
    -DCELT_0061_PATH="$PWD/sources/celt-0061" -DCELT_0110_PATH="$PWD/sources/celt-0110" \
    2>&1 | tee configure.log
for codec in MPEG Vorbis FFmpeg 'FSB CELT' SPEEX; do
    grep -F "$codec: ON (local path)" configure.log >/dev/null || {
        echo "$codec was not built from the verified source" >&2
        exit 1
    }
done
cmake --build build --parallel "${CMAKE_BUILD_PARALLEL_LEVEL:-2}" --target vgmstream_cli
cli=build/cli/vgmstream-cli
if [[ $(uname -s) == Darwin ]]; then
    # Apple's lipo treats every argument after -verify_arch as an architecture.
    lipo "$cli" -verify_arch arm64
    otool -L "$cli" | tee libraries.txt
    if grep -Ev '^[^[:space:]]|^[[:space:]]+(/usr/lib/|/System/Library/)' libraries.txt; then
        echo 'The decoder requires a non-system shared library.' >&2
        exit 1
    fi
fi
# r2168 routes -V through the same exit path as help, even with valid JSON.
"$cli" -V > version.json || [[ $? -eq 1 ]]
grep -Eq '"version"[[:space:]]*:[[:space:]]*"r2168"' version.json
cp "$cli" vgmstream-cli
echo "Built $PWD/vgmstream-cli"
