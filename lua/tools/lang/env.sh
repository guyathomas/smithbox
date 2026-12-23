export CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=/home/user/lua-ref/target-lang AB=/home/user/lua-ref/app/bin/Smithbox.ParityApp/release-linux
gen() { (cd /home/user/wt/lua-lang && dotnet run --project tauri/parity-app/Smithbox.ParityApp.csproj -c Release-linux -p:Only=ScriptLuaLang -p:AppBinaries=$AB --artifacts-path /home/user/lua-ref/lang/art -- ScriptLuaLang 2>&1 | grep -v MSB3246); }
