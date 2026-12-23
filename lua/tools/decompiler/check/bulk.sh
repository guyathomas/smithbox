#!/bin/bash
cd /home/user/lua-ref/decompiler/check
for i in 1 2 3 4 5 6 7 8 9 10; do
  s=$((2 + i % 4)); max=2500; [ $((i % 3)) = 0 ] && max=9000; [ $((i % 5)) = 0 ] && max=700
  echo "== b$i from p$s max $max"; ./mut.sh b$i sets/p$s/luac 4000 $((100 + i)) $max; rm -f sets/b$i/cs.pack
done
