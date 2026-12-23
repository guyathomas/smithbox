#!/bin/bash
# stress.sh <files>: time and peak memory of the release build for each
. /home/user/lua-ref/decompiler/env.sh
for f in "$@"; do echo "$(basename $f): $( (ulimit -v 12000000; timeout ${LIMIT:-20} $CARGO_TARGET_DIR/release/time $f 1 2>&1; [ $? = 124 ] && echo TIMEOUT) | cut -c1-230 | tr '\n' ' ')"; done
