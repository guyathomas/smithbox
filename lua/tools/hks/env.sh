export CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=/home/user/lua-ref/target-hks
T=$CARGO_TARGET_DIR/checked
H=/home/user/lua-ref/hks
hksc() { dotnet $H/art-hksc/bin/hksc/release/hksc.dll "$@"; }
