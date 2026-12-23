cd /home/user/wt/lua-decompiler/; P=src/DSLuaDecompiler/LuaDecompilerCore/Passes; R=tauri/crates/sb-lua/src/luadec_passes
while [ $# -gt 0 ]; do echo "######## $1"; cat $P/$1.cs; echo; echo "-------- $2"; cat $R/$2.rs; shift 2; done
