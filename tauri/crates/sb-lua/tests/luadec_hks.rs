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

/// A function as a file has it. The generator makes the same ones (`Instructions`).
#[derive(Default)]
struct TestFunction {
    parameters: u32,
    code: Vec<u32>,
    /// With their type
    constants: Vec<Vec<u8>>,
    locals: Vec<(String, u32)>,
    up_values: usize,
    functions: Vec<TestFunction>,
}

impl TestFunction {
    fn write(&self, data: &mut Vec<u8>) {
        let int = |data: &mut Vec<u8>, value: u32| data.extend(value.to_be_bytes());
        let text = |data: &mut Vec<u8>, text: &str| {
            data.extend((text.len() as u64 + 1).to_be_bytes());
            data.extend(text.bytes().chain([0]));
        };
        int(data, 0);
        int(data, self.parameters);
        data.push(0);
        int(data, 0);
        int(data, 0);
        int(data, self.code.len() as u32);
        data.resize(data.len().next_multiple_of(4), 0);
        self.code.iter().for_each(|&instruction| int(data, instruction));
        int(data, self.constants.len() as u32);
        self.constants.iter().for_each(|constant| data.extend(constant));
        // Two unknown numbers, the counts, two lines, two names without a value, and the line of each instruction
        for value in [0, 0, self.locals.len() as u32, self.up_values as u32] {
            int(data, value);
        }
        data.resize(data.len() + 8 + 16 + 4 * self.code.len(), 0);
        for (name, start) in &self.locals {
            text(data, name);
            int(data, *start);
            int(data, 0);
        }
        (0..self.up_values).for_each(|_| text(data, "up"));
        int(data, self.functions.len() as u32);
        self.functions.iter().for_each(|function| function.write(data));
    }

    fn to_file(&self) -> Vec<u8> {
        let mut data = b"\x1BLua\x51\x0E\x00\x04\x08\x04\x04\x00".to_vec();
        data.resize(START, 0);
        self.write(&mut data);
        data
    }
}

fn abc(opcode: u32, a: u32, b: u32, c: u32) -> u32 {
    opcode << 25 | b << 17 | c << 8 | a
}

fn abx(opcode: u32, a: u32, bx: u32) -> u32 {
    opcode << 25 | bx << 8 | a
}

/// A constant with one character
fn string(c: u8) -> Vec<u8> {
    vec![4, 0, 0, 0, 0, 0, 0, 0, 2, c, 0]
}

/// A file whose function "x" has the instructions. If not all registers are set before, the first one that the
/// instructions set shows how many parameters there are. With locals, one starts at each instruction.
fn instruction_file(has_locals: bool, are_set: bool, register: u32, parameters: u32, instructions: &[u32]) -> Vec<u8> {
    let mut function = TestFunction { parameters, up_values: 2, ..Default::default() };
    let number = [vec![3], 1.5_f32.to_be_bytes().to_vec()].concat();
    // The second is a string without a value
    function.constants =
        vec![string(b'x'), [4, 0, 0, 0, 0, 0, 0, 0, 0].to_vec(), string(b'f'), number, vec![1, 1], vec![0]];
    for up_values in 0..2 {
        function.functions.push(TestFunction { code: vec![abc(9, 0, 1, 0)], up_values, ..Default::default() });
    }
    if are_set {
        function.code.extend((0..6).map(|i| abx(6, i, i % 2 * 2)));
    }
    function.code.extend(instructions);
    let used = if are_set { 0..6 } else { register..register + 1 };
    function.code.extend(used.map(|i| abx(27, i, i % 2 * 2)));
    function.code.push(abc(9, 0, 1, 0));
    if has_locals {
        let starts = 0..function.code.len() as u32;
        function.locals = starts.flat_map(|i| [(format!("a{i}"), i), (format!("b{i}"), i)]).collect();
    }
    let code =
        vec![abx(6, 0, 0), abx(6, 1, 0), abx(66, 2, 0), abx(76, 1, 0), abx(76, 1, 1), abx(27, 2, 0), abc(9, 0, 1, 0)];
    TestFunction { code, constants: vec![string(b'x')], functions: vec![function], ..Default::default() }.to_file()
}

/// Each instruction with operands of every kind, each pair of those that belong together, and a few longer sequences:
/// with registers that are set or not, with and without locals.
#[test]
fn each_instruction_gives_what_the_csharp_gives() {
    let operands =
        [(0, 1, 2), (1, 0, 0x100), (2, 2, 0x101), (3, 1, 1), (0, 0, 0), (1, 3, 0x103), (4, 5, 3), (2, 4, 0x104)];
    let jump = |offset: i32| (offset + 0xFFFF) as u32;
    let mut files = Vec::new();
    for opcode in 0..92 {
        for (a, b, c) in operands {
            let code = match opcode {
                1 | 4 | 14 | 56..=59 | 71 => vec![abc(opcode, a, b, c), abx(28, 0, jump(1))],
                // Also jumps back by more than 32767 instructions, which the C# takes for jumps ahead
                28 | 62 | 63 => vec![abx(opcode, a, if c < 0x100 { jump(b as i32) } else { b })],
                66 if b == 1 => vec![abx(66, a, 1), abx(76, 1, c)],
                6 | 25 | 27 | 66 | 91 => vec![abx(opcode, a, b)],
                _ => vec![abc(opcode, a, b, c)],
            };
            for (are_set, has_locals) in [(true, false), (true, true), (false, false), (false, true)] {
                let name = format!("opcode {opcode} {a} {b} {c}, set: {are_set}, locals: {has_locals}");
                files.push((name, instruction_file(has_locals, are_set, a, 1, &code)));
            }
        }
    }
    // LOADBOOL, LOADNIL, DATA, CALL_I, RETURN, TAILCALL_I, VARARG, SETLIST, NEWTABLE, SETFIELD, SELF, MOVE
    let paired = [
        abc(13, 1, 0, 0),
        abc(13, 1, 1, 0),
        abc(26, 2, 3, 0),
        abc(26, 1, 1, 0),
        abc(76, 0, 0, 0),
        abc(2, 1, 1, 0),
        abc(2, 0, 0, 2),
        abc(9, 1, 0, 0),
        abc(22, 0, 2, 0),
        abc(67, 2, 0, 0),
        abc(64, 1, 0, 1),
        abc(64, 1, 2, 2),
        abc(52, 1, 0, 0),
        abc(15, 1, 0, 0x102),
        abc(8, 1, 0, 0x100),
        abc(7, 1, 0, 0),
    ];
    for (first, second) in paired.iter().flat_map(|&first| paired.map(|second| (first, second))) {
        for has_locals in [false, true] {
            let name = format!("{first:08x} {second:08x}, locals: {has_locals}");
            files.push((name, instruction_file(has_locals, true, 0, 1, &[first, second])));
        }
    }

    let reuse = |last: u32| {
        let assigned = (1..=last).map(|i| abx(6, i, 0));
        assigned.chain((1..=last).flat_map(|i| [abx(27, i, 0), abx(27, i, 2)])).collect::<Vec<_>>()
    };
    let sequences = [
        // A jump to a closure that has an up-value
        (
            1,
            vec![
                abx(6, 1, 0),
                abc(1, 0, 0, 0),
                abx(28, 0, jump(1)),
                abx(27, 0, 0),
                abx(66, 2, 1),
                abx(76, 1, 1),
                abx(27, 2, 2),
            ],
        ),
        // for … in and for, then other variables in the registers of the loop's
        (
            1,
            [
                vec![abx(6, 1, 0), abx(6, 2, 0), abx(6, 3, 0), abx(28, 0, jump(4)), abx(6, 6, 2), abc(7, 7, 4, 0)],
                vec![abc(7, 8, 5, 0), abc(2, 6, 3, 1), abc(14, 1, 0, 2), abx(28, 0, jump(-6))],
                reuse(5),
            ]
            .concat(),
        ),
        (
            1,
            [
                vec![abx(25, 1, 3), abx(6, 4, 0), abx(27, 4, 0), abx(27, 4, 2), abx(25, 2, 3), abx(25, 3, 3)],
                vec![abx(62, 1, jump(3)), abx(6, 5, 2), abc(7, 6, 4, 0)],
                vec![abc(2, 5, 2, 1), abx(63, 1, jump(-4))],
                reuse(4),
            ]
            .concat(),
        ),
        // A value of false for several registers keeps them all in the block's range of registers
        (
            1,
            [
                vec![abx(6, 1, 0), abx(27, 1, 2), abc(1, 0, 0, 0), abx(28, 0, jump(4))],
                vec![abc(13, 3, 0, 0), abc(26, 4, 5, 0), abx(6, 1, 2), abx(27, 1, 0)],
            ]
            .concat(),
        ),
        // Comparisons turn around by the numbers of their constants, which the name after GETFIELD has none of
        (1, vec![abc(52, 1, 0, 0), abc(15, 1, 0, 0x103), abc(56, 0, 1, 0x102), abx(28, 0, jump(1)), abx(27, 0, 0)]),
        (1, vec![abx(6, 1, 2), abc(0, 1, 1, 0), abc(56, 0, 1, 0x101), abx(28, 0, jump(1)), abx(27, 0, 0)]),
        // A SELF and a loop whose own registers are parameters, which only a damaged file has
        (1, vec![abc(8, 0, 0, 0x100), abx(6, 3, 0), abx(27, 3, 2)]),
        (3, vec![abx(62, 0, jump(2)), abx(6, 5, 0), abx(27, 5, 2), abx(63, 0, jump(-3))]),
    ];
    for (i, (parameters, code)) in sequences.iter().enumerate() {
        for has_locals in [false, true] {
            let name = format!("sequence {i}, locals: {has_locals}");
            files.push((name, instruction_file(has_locals, false, 0, *parameters, code)));
        }
    }

    // Functions that end without a RETURN: a single DATA, and a LOADBOOL and LOADNIL, which stay as they are at the end
    let mut function = TestFunction { code: vec![abc(76, 0, 0, 0)], ..Default::default() };
    files.push(("DATA".to_string(), function.to_file()));
    function.code = vec![abc(13, 0, 0, 0), abc(26, 1, 2, 0)];
    files.push(("LOADBOOL, LOADNIL".to_string(), function.to_file()));
    // With a local for the LOADBOOL only
    function.code.push(abc(9, 0, 1, 0));
    function.locals.push(("a".to_string(), 1));
    files.push(("LOADBOOL, LOADNIL, one local".to_string(), function.to_file()));
    // Any size of numbers but 8 is taken for 4
    let constants = vec![[vec![3], 1.5_f32.to_be_bytes().to_vec()].concat(), string(b'x')];
    let code = vec![abx(25, 0, 0), abx(27, 0, 1), abc(9, 0, 1, 0)];
    let mut data = TestFunction { code, constants, ..Default::default() }.to_file();
    data[10] = 9;
    files.push(("numbers of 9 bytes".to_string(), data));

    let expected = list("luadec_hks/instructions.json");
    let expected: Vec<_> = expected.iter().flat_map(|line| line.as_str().unwrap().split(' ')).collect();
    assert_eq!(files.len(), expected.len());
    let mut texts = 0;
    for ((name, data), expected) in files.iter().zip(expected) {
        // The IR of a function without a RETURN at its end can't be printed
        let bytecode = LuaFile::read(data).unwrap().main_function().bytecode.clone();
        let (result, ir_results) = run(data, bytecode[bytecode.len() - 4] >> 1 == 9);
        let all: String = [&result].into_iter().chain(&ir_results).map(|part| format!("{part}\n")).collect();
        assert_eq!(hash(all.as_bytes()), expected, "{name}\n{all}");
        texts += usize::from(result.starts_with("text"));
    }
    assert_eq!((files.len(), texts), (3476, 1607));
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
