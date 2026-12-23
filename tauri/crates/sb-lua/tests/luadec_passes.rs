//! The decompiler against the C#'s results (parity-app/Generators/ScriptLuadecPasses.cs).

use sb_lua::luadec_core::{decompile_lua_function, DecompilationOptions, DecompilationResult, LuaFile, LuaVersion};
use sb_lua::luadec_passes::{decompile, is_incomplete, Lua50Decompiler};
use serde_json::Value;

mod luadec_common;
use luadec_common::{fixture, hash, programs, programs_of};

fn run(file: &LuaFile, dump_ir_passes: bool) -> sb_lua::luadec_core::Result<DecompilationResult> {
    decompile_lua_function(DecompilationOptions { dump_ir_passes }, &Lua50Decompiler, file)
}

/// Compares the text or error of programs and the IR after each pass, and returns how many there were of each.
fn compare(programs: Vec<(String, Vec<u8>)>, expected: Value) -> (usize, usize, usize) {
    let expected = expected.as_array().unwrap();
    assert_eq!(programs.len(), expected.len());
    let full_ir = fixture("luadec_passes/ir.json");
    let (mut texts, mut errors, mut ir_count) = (0, 0, 0);
    for ((name, bytecode), expected) in programs.iter().zip(expected) {
        assert_eq!(name, &expected["Name"]);
        let file = LuaFile::read(bytecode).unwrap();
        let result = run(&file, true).unwrap();

        for (pass, expected) in full_ir[name].as_object().into_iter().flatten() {
            let ir = result.ir_results.iter().find(|ir| &ir.pass == pass).unwrap();
            assert_eq!(&ir.ir, expected, "{name} after {pass}");
        }
        let hashes: Vec<_> = expected["IrHashes"].as_str().unwrap().split_whitespace().collect();
        for (i, &expected) in hashes.iter().enumerate() {
            let Some(ir) = result.ir_results.get(i) else { panic!("{name}: only {i} passes: {:?}", result.source) };
            assert_eq!(hash(format!("{}\n{}", ir.pass, ir.ir).as_bytes()), expected, "{name} after {}", ir.pass);
            ir_count += 1;
        }

        match (&expected["Text"], &expected["Error"]) {
            (Value::String(text), _) => {
                assert_eq!(&result.source.unwrap(), text, "{name}");
                assert_eq!(&decompile(&file).unwrap(), text, "{name}");
                texts += 1;
            }
            (_, Value::String(error)) => {
                assert_eq!(&result.source.unwrap_err(), error, "{name}");
                assert_eq!(&decompile(&file).unwrap_err().to_string(), error, "{name}");
                errors += 1;
            }
            // The C# doesn't end for these
            _ => assert!(result.source.unwrap_err().contains("in a circle"), "{name}"),
        }
    }
    (texts, errors, ir_count)
}

#[test]
fn text_and_ir_are_those_of_the_csharp() {
    assert_eq!(compare(programs(), fixture("luadec_passes/expected.json")), (94, 11, 3719));
}

/// Mostly bytecode that the compiler doesn't make
#[test]
fn edge_cases_are_those_of_the_csharp() {
    let programs = programs_of("luadec_passes/edge_programs.json");
    assert_eq!(compare(programs, fixture("luadec_passes/edge_expected.json")), (26, 3, 899));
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
    let expected = fixture("luadec_passes/damaged.json");
    let mut programs = programs();
    programs.retain(|(_, bytecode)| bytecode.len() < 3000);
    let mut random = Lcg(1);
    for (i, expected) in expected.as_array().unwrap().iter().enumerate() {
        let (name, bytecode) = &programs[random.below(programs.len())];
        let mut data = bytecode.clone();
        if random.below(40) == 0 {
            data.truncate(random.below(data.len()));
        }
        for _ in 0..random.below(3) + 1 {
            if data.is_empty() {
                break;
            }
            let at = random.below(data.len());
            data[at] =
                if random.below(3) == 0 { random.below(256) as u8 } else { data[at] ^ 1 << random.below(8) as u8 };
        }
        let result = match LuaFile::read(&data) {
            Err(_) => "read".to_string(),
            Ok(file) if file.version() != LuaVersion::Lua50 => "version".to_string(),
            Ok(file) => match run(&file, false).map(|result| result.source) {
                Ok(Ok(text)) => format!("text {}", hash(text.replace("\r\n", "\n").as_bytes())),
                // The C# doesn't end for these
                Ok(Err(error)) if error.contains("circle") || error.contains("back to itself") => "endless".to_string(),
                Ok(Err(error)) => format!("error {}", hash(error.as_bytes())),
                Err(_) => "print".to_string(),
            },
        };
        assert_eq!(&result, expected, "{i}, {name}");
    }
}

#[test]
fn incomplete_text_is_recognized() {
    assert!(is_incomplete("-- Warning: block_3 in function 1 was not used in code generation. THIS IS LIKELY"));
    assert!(is_incomplete("-- Warning: Function 1 using already code-generated block basicblock_5"));
    assert!(!is_incomplete("print(\"block\")"));
}
