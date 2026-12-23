#!/bin/sh
# Stands in for a C compiler and archiver when checking for a system whose headers aren't here (macOS from Linux).
# "cargo check" compiles only the Rust; it runs build scripts, but never uses the C objects they build. So this
# writes empty ones.
output=
while [ $# -gt 0 ]; do
  case "$1" in
    -o) output=$2; shift ;;
    *.a) output=$1 ;;
  esac
  shift
done
if [ -n "$output" ]; then : > "$output"; fi
