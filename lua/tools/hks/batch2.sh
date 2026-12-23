cd /home/user/lua-ref/hks; . ./env.sh; export TIMEOUT=1500
ORACLE_OPTIONS=--ir; export ORACLE_OPTIONS
$T/damage dbase s/d1/hks 6000 71 5000
./check_set.sh d1
$T/ops s/o2/hks 6000 2
./check_set.sh o2
ORACLE_OPTIONS=
$T/damage dbase s/d2/hks 9000 72 5000
./check_set.sh d2
$T/damage dbase s/d3/hks 9000 73 12000
./check_set.sh d3
