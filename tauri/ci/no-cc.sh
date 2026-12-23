#!/bin/sh
# Stands in for a C compiler and archiver when checking for a system whose headers aren't here (macOS and Windows from
# Linux). "cargo check" and clippy compile only the Rust; they run build scripts, but never use the C objects those build.
# So this writes empty ones.
output=
while [ $# -gt 0 ]; do
  case "$1" in
    -o) output=$2; shift ;;
    -Fo*) output=${1#-Fo} ;;
    -out:* | -OUT:*) output=${1#*:} ;;
    *.a) output=$1 ;;
  esac
  shift
done
if [ -n "$output" ]; then : > "$output"; fi
