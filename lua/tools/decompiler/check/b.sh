#!/bin/bash
. /home/user/lua-ref/decompiler/check/env.sh; cd $K/tools; cargo build --profile checked 2>&1 | grep -E "^(error|warning: unused)|^ +-->|Finished"
