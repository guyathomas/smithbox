cd /home/user/lua-ref/sim/bulk && dotnet build -c Release --artifacts-path /home/user/lua-ref/sim/art-bulk 2>&1 | grep -E "error|Elapsed" | sort -u | head -40
