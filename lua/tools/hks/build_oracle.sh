#!/bin/bash
cd /home/user/lua-ref/hks/oracle
dotnet build -c Release oracle.csproj --artifacts-path /home/user/lua-ref/hks/art-oracle -v q -nologo 2>&1 | grep -E "error|Elapsed" | sort -u | head
dotnet build -c Release oracle.csproj -p:Patched=true --artifacts-path /home/user/lua-ref/hks/art-patched -v q -nologo 2>&1 | grep -E "error|Elapsed" | sort -u | head
