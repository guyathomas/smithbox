# prints the expected lines of the n-th case
sed -n "${2}p" $1 | dotnet /home/user/lua-ref/sim/art-bulk/bin/bulk/release/bulk.dll show
