cd /home/user/lua-ref/sim; : > final2.out; : > final2.err
for from in 240000 250000 260000 270000; do
  dotnet art-bulk/bin/bulk/release/bulk.dll random $from 10000 2>> final2.err | /home/user/lua-ref/target-sim/release/simcheck 4 >> final2.out 2>&1
done
for from in 13000 14000 15000; do
  dotnet art-bulk/bin/bulk/release/bulk.dll fights $from 1000 2>> final2.err | /home/user/lua-ref/target-sim/release/fightcheck >> final2.out 2>&1
done
dotnet art-bulk/bin/bulk/release/bulk.dll numbers 777 300000 | /home/user/lua-ref/target-sim/release/numcheck >> final2.out 2>&1
dotnet art-bulk/bin/bulk/release/bulk.dll names | /home/user/lua-ref/target-sim/release/namecheck >> final2.out 2>&1
echo finished >> final2.out
