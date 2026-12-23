#!/bin/bash
# build_hksc.sh [generator file]
cd /home/user/lua-ref/hks/hksc && dotnet build -c Release hksc.csproj --artifacts-path /home/user/lua-ref/hks/art-hksc ${1:+-p:Generator=$1} -v q -nologo 2>&1 | grep -E "error|Warn|Elapsed" | sort -u | head -${2:-20}
