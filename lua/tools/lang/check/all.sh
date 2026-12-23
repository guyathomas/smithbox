#!/bin/bash
cd /home/user/lua-ref/lang/check
(for s in 11 12 13 14; do ./run.sh scripts $s 10000; done; ./run.sh names 21 15000; ./run.sh names 22 15000; ./run.sh references 31 10000; ./run.sh references 32 10000; ./run.sh nested 41 6000; ./run.sh numbers 51 3000; ./run.sh cases 61 200000; ./run.sh bytes 71 200000) > log/a.txt 2>&1 &
(for s in 81 82 83 84; do ./run.sh mutated $s 15000; done; ./run.sh files 91 15000 /home/user/lua-ref/lua-5.0.2/test/*.lua; ./run.sh short 0 3; ./run.sh framed 0 0; ./run.sh chars 0 0) > log/b.txt 2>&1 &
wait
