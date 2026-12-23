cd /home/user/lua-ref/hks; . ./env.sh; export ORACLE_OPTIONS=--ir TIMEOUT=2000
./run_set.sh n1 3000 101 --mild
./run_set.sh n2 3000 102 --mild
./run_set.sh n3 3000 103 --mild
./run_set.sh n4 3000 104 --mild
./run_set.sh n5 3000 105
$T/damage dbase s/d4/hks 6000 74 5000
TIMEOUT=1500 ./check_set.sh d4
echo ALLDONE
