//! The Havok Script decompiler against the C#'s results (parity-app/Generators/ScriptLuadecHks.cs). The bytecode comes from
//! the generator's own compiler, since there is no other.

use sb_lua::luadec_core::{decompile_lua_function, DecompilationOptions, LuaFile, LuaVersion};
use sb_lua::luadec_hks::{decompile, decompile_function, is_incomplete, HksDecompiler};
use serde_json::Value;
use std::collections::BTreeSet;

mod luadec_common;
use luadec_common::{base64, fixture, hash, programs};

/// Where the main function starts in a file
const START: usize = 0xEE;

/// The fixtures leave out the zeros between a file's header and the main function.
fn bytecode(value: &Value) -> Vec<u8> {
    let mut data = base64(value["Bytecode"].as_str().unwrap());
    data.splice(12..12, vec![0; START - 12]);
    data
}

fn list(name: &str) -> Vec<Value> {
    fixture(name).as_array().unwrap().clone()
}

/// The text or error message, or "print" for an exception that the C# doesn't catch, and the IR after each pass
fn run(data: &[u8], dump_ir_passes: bool) -> (String, Vec<String>) {
    let Ok(file) = LuaFile::read(data) else { return ("read".to_string(), Vec::new()) };
    match decompile_lua_function(DecompilationOptions { dump_ir_passes }, &HksDecompiler, &file) {
        Err(_) => ("print".to_string(), Vec::new()),
        Ok(result) => {
            let text = match result.source {
                Ok(text) => format!("text {}", hash(text.replace("\r\n", "\n").as_bytes())),
                Err(error) => format!("error {}", hash(error.as_bytes())),
            };
            (text, result.ir_results.iter().map(|ir| format!("{}\n{}", ir.pass, ir.ir)).collect())
        }
    }
}

#[test]
fn text_and_ir_are_those_of_the_csharp() {
    let full_ir = fixture("luadec_hks/ir.json");
    let (mut texts, mut errors, mut ir_count) = (0, 0, 0);
    for script in list("luadec_hks/scripts.json") {
        let name = script["Name"].as_str().unwrap();
        let data = bytecode(&script);
        let (_, ir_results) = run(&data, true);
        for (pass, expected) in full_ir[name].as_object().into_iter().flatten() {
            let ir = ir_results.iter().find_map(|ir| ir.strip_prefix(&format!("{pass}\n"))).unwrap();
            assert_eq!(ir, expected, "{name} after {pass}");
        }
        let hashes = script["IrHashes"].as_str().unwrap().split_whitespace();
        let ir_hashes: Vec<_> = ir_results.iter().map(|ir| hash(ir.as_bytes())).collect();
        for (i, expected) in hashes.enumerate() {
            assert_eq!(ir_hashes[i], expected, "{name}, pass {i}\n{}", ir_results[i]);
            ir_count += 1;
        }

        let file = LuaFile::read(&data).unwrap();
        assert_eq!(file.version(), LuaVersion::Lua51Hks);
        if let Some(text) = script["Text"].as_str() {
            assert_eq!(decompile(&file).unwrap(), text, "{name}");
            texts += 1;
        } else {
            assert_eq!(decompile(&file).unwrap_err().to_string(), script["Error"].as_str().unwrap(), "{name}");
            errors += 1;
        }
    }
    assert_eq!((texts, errors, ir_count), (69, 14, 2499));
}

#[test]
fn functions_on_their_own() {
    let functions = fixture("luadec_hks/functions.json");
    let mut count = 0;
    for script in list("luadec_hks/scripts.json") {
        let name = script["Name"].as_str().unwrap();
        let Some(expected) = functions[name].as_array() else { continue };
        let file = LuaFile::read(&bytecode(&script)).unwrap();
        assert_eq!(file.functions().len(), expected.len(), "{name}");
        for (id, expected) in expected.iter().enumerate() {
            let text = decompile_function(&file, id).unwrap_or_else(|error| error.to_string());
            assert_eq!(&text, expected, "{name}, function {id}");
            count += 1;
        }
        assert!(decompile_function(&file, expected.len()).is_err());
    }
    assert_eq!(count, 64);
}

#[test]
fn random_instructions_give_what_the_csharp_gives() {
    for (i, file) in list("luadec_hks/random.json").iter().enumerate() {
        let (result, ir_results) = run(&bytecode(file), true);
        assert_eq!(result, file["Result"].as_str().unwrap(), "{i}");
        let ir = ir_results.join("\n") + if ir_results.is_empty() { "" } else { "\n" };
        assert_eq!(hash(ir.as_bytes()), file["IrHash"].as_str().unwrap(), "{i}");
    }
}

/// The fixtures reach each case of `generate`, with each kind of operand that it distinguishes.
#[test]
fn the_fixtures_have_every_instruction() {
    let mut found = BTreeSet::new();
    for file in list("luadec_hks/scripts.json").iter().chain(&list("luadec_hks/random.json")) {
        for function in LuaFile::read(&bytecode(file)).unwrap().functions() {
            for &bytes in function.bytecode.as_chunks().0 {
                let instruction = u32::from_be_bytes(bytes);
                let (b, c) = (instruction >> 17 & 0xFF, instruction >> 8 & 0x1FF);
                let operands = match instruction >> 25 {
                    // The jump depends on A or C
                    1 | 71 => c.to_string(),
                    4 | 56..=59 => format!("{} {}", instruction & 1, operand(c)),
                    2 | 30 | 69 => format!("{} {}", b == 0, c == 0),
                    8 | 10 | 12 | 15..=17 | 20 | 40 | 42 | 44 | 46 | 48 | 50 | 74 => operand(c).to_string(),
                    9 | 22 | 67 | 68 => (b == 0).to_string(),
                    13 => format!("{b} {}", c > 0),
                    14 => (c == 0).to_string(),
                    64 => format!("{} {}", b == 0, c == 1),
                    _ => String::new(),
                };
                found.insert((instruction >> 25, operands));
            }
        }
    }
    let mut expected = BTreeSet::new();
    let mut add = |opcodes: &[u32], operands: &[&str]| {
        for &opcode in opcodes {
            expected.extend(operands.iter().map(|&operands| (opcode, operands.to_string())));
        }
    };
    add(
        &[0, 6, 7, 25, 26, 27, 28, 38, 39, 41, 43, 45, 47, 49, 51, 52, 53, 54, 55, 60, 62, 63, 66, 70, 73, 76, 91],
        &[""],
    );
    add(&[1, 71], &["0", "1"]);
    add(&[4, 56, 58], &["0 register", "0 constant", "1 register", "1 constant"]);
    add(&[57, 59], &["0 register", "1 register"]);
    add(&[2, 30, 69], &["false false", "false true", "true false"]);
    add(&[8, 10, 12, 15, 16, 17, 20, 40, 42, 44, 46, 48, 50, 74], &["register", "constant"]);
    add(&[9, 22, 67, 68], &["false", "true"]);
    add(&[13], &["0 false", "1 false", "0 true"]);
    add(&[14], &["false", "true"]);
    add(&[64], &["false true", "false false", "true true"]);
    // Those that the C# doesn't know, as examples
    add(&[5, 21, 61, 65, 72], &[""]);
    let missing: Vec<_> = expected.difference(&found).collect();
    assert!(missing.is_empty(), "{missing:?}");
}

fn operand(c: u32) -> &'static str {
    if c < 0x100 {
        "register"
    } else {
        "constant"
    }
}

/// The generator's random numbers
struct Lcg(u32);

impl Lcg {
    fn below(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        ((u64::from(self.0) * count as u64) >> 32) as usize
    }
}

#[test]
fn damaged_files_give_what_the_csharp_gives() {
    let expected = list("luadec_hks/damaged.json");
    let scripts: Vec<_> = list("luadec_hks/scripts.json").iter().map(bytecode).collect();
    let mut random = Lcg(1);
    for (i, expected) in expected.iter().enumerate() {
        let mut data = scripts[random.below(scripts.len())].clone();
        if random.below(40) == 0 {
            data.truncate(random.below(data.len()));
        }
        for _ in 0..random.below(3) + 1 {
            if data.len() <= START {
                break;
            }
            let at = START + random.below(data.len() - START);
            data[at] =
                if random.below(3) == 0 { random.below(256) as u8 } else { data[at] ^ 1 << random.below(8) as u8 };
        }
        let (result, _) = run(&data, false);
        if expected == "memory" {
            // The C# reserves memory for each of the parameters that the file counts, before it finds that there are too
            // many
            assert!(result.starts_with("error"), "{i}: {result}");
        } else {
            assert_eq!(&result, expected, "{i}");
        }
    }
}

/// The application doesn't look at the version of a file, so this can get Lua 5.0 as well.
#[test]
fn lua_50_gives_what_the_csharp_gives() {
    let expected = list("luadec_hks/lua50.json");
    let programs = programs();
    assert_eq!(programs.len(), expected.len());
    for ((name, bytecode), expected) in programs.iter().zip(&expected) {
        assert_eq!(&run(bytecode, false).0, expected, "{name}");
    }
}

#[test]
fn incomplete_text_is_recognized() {
    let scripts = list("luadec_hks/scripts.json");
    let text = |name: &str| scripts.iter().find(|script| script["Name"] == name).unwrap()["Text"].as_str().unwrap();
    assert!(is_incomplete(text("loops")));
    assert!(!is_incomplete(text("update")));
}
