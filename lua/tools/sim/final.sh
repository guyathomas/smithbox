cd /home/user/lua-ref/sim; : > final.out; : > final.err
for from in 200000 210000 220000 230000; do
  dotnet bulk-run/bulk.dll random $from 10000 2>> final.err | ./simcheck-run 4 >> final.out 2>&1
done
for from in 10000 11000 12000; do
  dotnet bulk-run/bulk.dll fights $from 1000 2>> final.err | ./fightcheck-run >> final.out 2>&1
done
echo finished >> final.out
