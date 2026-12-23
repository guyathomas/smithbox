G=/home/user/lua-ref/sim/second/art3/bin/gen2/release/gen2.dll
for f in 100000 120000 140000; do dotnet $G run $f 20000 2>>gen.err | ./second 6; done
