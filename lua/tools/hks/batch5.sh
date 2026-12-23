cd /home/user/lua-ref/hks; . ./env.sh; export ORACLE_OPTIONS=--ir TIMEOUT=2000
for i in 1 2 3 4; do ./run_set.sh s$i 2700 20$i --mild --scripts; done
echo ALLDONE
