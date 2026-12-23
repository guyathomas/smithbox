cd /home/user/lua-ref/sim; : > big.out; : > big.err
for from in 10000 20000 30000 40000 50000 60000; do
  dotnet bulk-run/bulk.dll random $from 10000 2>> big.err | ./simcheck-run 4 >> big.out 2>&1
done
echo finished >> big.out
