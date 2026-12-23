cd /home/user/lua-ref/hks; . ./env.sh; export ORACLE_OPTIONS=--ir TIMEOUT=2000
while pgrep -f batch3.sh > /dev/null; do sleep 2; done
./run_set.sh n5 3000 105
./run_set.sh n6 3000 106 --mild
echo ALLDONE
