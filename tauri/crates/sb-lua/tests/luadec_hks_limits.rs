//! Havok Script files that are nested deeply, or that a decompiler without limits needs too much time or memory for

use sb_lua::luadec_core::LuaFile;
use sb_lua::luadec_hks::{decompile, decompile_function};

const EQ: u32 = 4;
const GETGLOBAL: u32 = 6;
const MOVE: u32 = 7;
const RETURN: u32 = 9;
const TFORLOOP: u32 = 14;
const LOADNIL: u32 = 26;
const SETGLOBAL: u32 = 27;
const JMP: u32 = 28;
const CALL: u32 = 30;
const ADD: u32 = 40;
const NEWTABLE: u32 = 52;
const CONCAT: u32 = 60;
const FORPREP: u32 = 62;
const FORLOOP: u32 = 63;
const SETLIST: u32 = 64;
const CLOSURE: u32 = 66;
const DATA: u32 = 76;

fn abc(opcode: u32, a: u32, b: u32, c: u32) -> u32 {
    opcode << 25 | b << 17 | c << 8 | a
}

fn abx(opcode: u32, a: u32, bx: u32) -> u32 {
    opcode << 25 | bx << 8 | a
}

/// A jump from one instruction to another
fn jump(opcode: u32, a: u32, from: usize, to: usize) -> u32 {
    abx(opcode, a, (to as i32 - from as i32 - 1 + 0xFFFF) as u32)
}

fn header() -> Vec<u8> {
    let mut data = b"\x1BLua\x51\x0E\x00\x04\x08\x04\x08\x00".to_vec();
    data.resize(0xEE, 0);
    data
}

/// A function up to the ones within it, with the constants "x", "y" and "f", and without debug information
fn add_function(data: &mut Vec<u8>, parameters: u32, code: &[u32], functions_within: u32) {
    let ints = |data: &mut Vec<u8>, values: &[u32]| data.extend(values.iter().flat_map(|value| value.to_be_bytes()));
    ints(data, &[0, parameters]);
    data.push(0);
    ints(data, &[250, 0, code.len() as u32 + 1]);
    data.resize(data.len().next_multiple_of(4), 0);
    ints(data, code);
    ints(data, &[abc(RETURN, 0, 1, 0), 3]);
    for name in *b"xyf" {
        data.push(4);
        data.extend(2_u64.to_be_bytes());
        data.extend([name, 0]);
    }
    // Two unknown numbers, no locals and up-values, two lines, and no names
    ints(data, &[0; 6 + 4]);
    data.resize(data.len() + 4 * (code.len() + 1), 0);
    ints(data, &[functions_within]);
}

/// Decompiles from a thread with a small stack.
fn decompile_data(data: Vec<u8>) -> Result<String, String> {
    let run = move || decompile(&LuaFile::read(&data).unwrap()).map_err(|e| e.to_string());
    std::thread::Builder::new().stack_size(256 << 10).spawn(run).unwrap().join().unwrap()
}

fn decompile_code(code: &[u32]) -> Result<String, String> {
    let mut data = header();
    add_function(&mut data, 0, code, 0);
    decompile_data(data)
}

fn assert_stopped(result: Result<String, String>, message: &str) {
    let error = result.unwrap_err();
    assert!(error.ends_with(message), "{error}");
}

const TOO_DEEP: &str = "The function is nested too deeply.";

fn nested_functions(count: usize) -> Vec<u8> {
    let mut data = header();
    let code = [abx(CLOSURE, 0, 0), abx(SETGLOBAL, 0, 0)];
    (0..count).for_each(|_| add_function(&mut data, 0, &code, 1));
    add_function(&mut data, 0, &[], 0);
    data
}

#[test]
fn functions_within_functions() {
    let text = decompile_data(nested_functions(3000)).unwrap();
    assert_eq!(text.matches("function x()").count(), 3000);
    assert_stopped(decompile_data(nested_functions(12_000)), TOO_DEEP);
}

#[test]
fn one_function_of_many() {
    let file = LuaFile::read(&nested_functions(3000)).unwrap();
    assert_eq!(decompile_function(&file, 2900).unwrap().matches("function x()").count(), 100);
    assert_eq!(decompile_function(&file, 3000).unwrap(), "function ()\n    \nend");
    assert!(decompile_function(&file, 3001).is_err());
    assert!(decompile_function(&file, usize::MAX).is_err());
}

#[test]
fn nested_expressions() {
    // a = x + y + y + ...
    let sum = |count: usize| {
        let mut code = vec![abx(GETGLOBAL, 0, 0), abx(GETGLOBAL, 1, 1)];
        code.extend((0..count).flat_map(|_| [abc(MOVE, 2, 1, 0), abc(ADD, 0, 0, 2)]));
        code.push(abx(SETGLOBAL, 0, 0));
        decompile_code(&code)
    };
    assert_eq!(sum(2000).unwrap().matches('+').count(), 2000);
    assert_stopped(sum(10_100), TOO_DEEP);
}

/// `count` times `if x == y then f = x end`, each jumping to `target` if the condition is false
fn ifs(count: usize, target: impl Fn(usize) -> usize) -> Vec<u32> {
    let mut code = vec![abx(GETGLOBAL, 0, 0), abx(GETGLOBAL, 1, 1)];
    for i in 0..count {
        code.extend([abc(EQ, 0, 0, 1), jump(JMP, 0, code.len() + 1, target(i)), abx(SETGLOBAL, 0, 2)]);
    }
    code
}

#[test]
fn many_conditions() {
    let in_a_row = |count| decompile_code(&ifs(count, |i| 2 + 3 * (i + 1)));
    assert_eq!(in_a_row(3000).unwrap().matches("    f = f0_local0").count(), 3000);
    assert_stopped(in_a_row(12_000), TOO_DEEP);

    let nested = |count| decompile_code(&ifs(count, |_| 2 + 3 * count));
    let text = nested(400).unwrap();
    assert!(text.contains(&format!("\n{}f = f0_local0", "    ".repeat(400))), "{text}");
    // A jump reaches at most 65535 instructions
    assert_stopped(nested(20_000), TOO_DEEP);
}

#[test]
fn small_files_of_large_instructions() {
    // Each of these instructions has 250 registers
    let too_large = "The bytecode is too large.";
    for instruction in [
        abc(CALL, 0, 250, 250),
        abc(LOADNIL, 0, 249, 0),
        abc(TFORLOOP, 0, 0, 250),
        abc(CONCAT, 0, 0, 249),
        abc(SETLIST, 0, 249, 1),
        abc(RETURN, 0, 250, 0),
    ] {
        assert_stopped(decompile_code(&vec![instruction; 50_000]), too_large);
    }
}

#[test]
fn more_parameters_than_registers() {
    let with_parameters = |count: u32| {
        let mut data = header();
        add_function(&mut data, count, &[], 0);
        decompile_data(data)
    };
    assert!(with_parameters(200).is_ok());
    for count in [300, 1 << 24, i32::MAX as u32] {
        assert_stopped(with_parameters(count), "Register number out of bounds");
    }
    // These are negative for the C#
    for count in [1 << 31, u32::MAX] {
        assert_stopped(with_parameters(count), "(Parameter 'capacity')");
    }
}

#[test]
fn counts_beyond_the_end_of_the_file() {
    let mut data = header();
    add_function(&mut data, 0, &[abc(NEWTABLE, 0, 0, 0)], 0);
    for at in 0xEE..data.len() {
        for value in [0x7F, 0xFF] {
            let mut data = data.clone();
            data[at] = value;
            if let Ok(file) = LuaFile::read(&data) {
                let _ = decompile(&file);
            }
        }
    }
}

#[test]
fn jumps_in_a_circle() {
    // Jumps that only lead to each other. The C# doesn't end for these.
    for code in [vec![jump(JMP, 0, 0, 0)], vec![jump(JMP, 0, 0, 1), jump(JMP, 0, 1, 0)], ifs(1, |_| 3)] {
        let _ = decompile_code(&code);
    }
    let mut code = ifs(50, |i| (i * 7919) % 150);
    code.extend([jump(JMP, 0, 152, 40), jump(JMP, 0, 153, 153)]);
    let _ = decompile_code(&code);
    // Loops whose ends lead to themselves or to each other
    for (from, to) in [(0, 0), (0, 1), (1, 0), (1, 3)] {
        let code = [jump(FORPREP, 0, 0, from), jump(FORLOOP, 0, 1, to), abc(TFORLOOP, 0, 0, 1), jump(JMP, 0, 3, from)];
        let _ = decompile_code(&code);
    }
}

#[test]
fn many_data_instructions() {
    // Each DATA is removed on its own
    let mut code = vec![abx(GETGLOBAL, 0, 0)];
    code.resize(200_000, abc(DATA, 0, 0, 0));
    code.push(abx(SETGLOBAL, 0, 1));
    assert_eq!(decompile_code(&code).unwrap().trim(), "y = x");
}
