use sb_lua::luadec_core::{decompile_lua_function, DecompilationOptions, LuaFile};
use sb_lua::luadec_hks::HksDecompiler;
use std::path::Path;

pub mod bytecode;
pub mod rng;

pub struct Entry {
    pub name: String,
    pub kind: char,
    pub text: String,
    pub irs: Vec<(String, String)>,
}

pub fn read_pack(path: &Path) -> Vec<Entry> {
    let data = std::fs::read(path).unwrap();
    let mut at = 0;
    let int = |at: &mut usize| {
        *at += 4;
        u32::from_le_bytes(data[*at - 4..*at].try_into().unwrap()) as usize
    };
    let string = |at: &mut usize| {
        let n = int(at);
        *at += n;
        String::from_utf8(data[*at - n..*at].to_vec()).unwrap()
    };
    let mut entries = Vec::new();
    while at < data.len() {
        let name = string(&mut at);
        let kind = data[at] as char;
        at += 1;
        let text = string(&mut at);
        let n = int(&mut at);
        let irs = (0..n).map(|_| (string(&mut at), string(&mut at))).collect();
        entries.push(Entry { name, kind, text, irs });
    }
    entries
}

/// The same result as the oracle's, for a file. `kind` is the C#'s, which says how it was asked.
pub fn run(data: &[u8], ir: bool, kind: char) -> (char, String, Vec<(String, String)>) {
    let file = match LuaFile::read(data) {
        Ok(file) => file,
        Err(e) => return ('R', e.to_string(), vec![]),
    };
    if kind == 'F' {
        let functions = (0..file.functions().len())
            .map(|id| {
                let result = sb_lua::luadec_hks::decompile_function(&file, id);
                (id.to_string(), result.unwrap_or_else(|e| e.to_string()))
            })
            .collect();
        return ('F', String::new(), functions);
    }
    match decompile_lua_function(DecompilationOptions { dump_ir_passes: ir }, &HksDecompiler, &file) {
        Ok(result) => {
            let irs = result.ir_results.into_iter().map(|r| (r.pass, r.ir)).collect();
            match result.source {
                Ok(text) => ('T', text.replace("\r\n", "\n"), irs),
                Err(e) => ('E', e, irs),
            }
        }
        Err(e) => ('X', e.to_string(), vec![]),
    }
}
