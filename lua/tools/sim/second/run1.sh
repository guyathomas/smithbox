G=/home/user/lua-ref/sim/second/art/bin/gen2/release/gen2.dll
for f in 1000 21000 41000; do dotnet $G run $f 20000 2>>gen.err | /home/user/lua-ref/sim/second/second-old 6; done
