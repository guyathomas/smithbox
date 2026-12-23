#!/bin/bash
# diff.sh <file>: what both say about a source that differed
m=${1##*.}
dotnet /home/user/lua-ref/lang/check/art/bin/check/release/check.dll show $m $1 > /home/user/lua-ref/lang/check/out/show-cs.txt
/home/user/lua-ref/target-lang/release/check show $m $1 > /home/user/lua-ref/lang/check/out/show-rs.txt
diff /home/user/lua-ref/lang/check/out/show-cs.txt /home/user/lua-ref/lang/check/out/show-rs.txt | cut -c1-600
