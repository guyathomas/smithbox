//! Files that are nested deeply, or that a decompiler without limits needs too much time or memory for

use sb_lua::luadec_core::{decompile_lua_function, DecompilationOptions, LuaFile};
use sb_lua::luadec_passes::{decompile, Lua50Decompiler};

const MOVE: u32 = 0;
const LOADNIL: u32 = 3;
const GETGLOBAL: u32 = 5;
const SETGLOBAL: u32 = 7;
const ADD: u32 = 12;
const JMP: u32 = 20;
const EQ: u32 = 21;
const CALL: u32 = 25;
const RETURN: u32 = 27;
const CLOSURE: u32 = 34;

fn abc(opcode: u32, a: u32, b: u32, c: u32) -> u32 {
    a << 24 | b << 15 | c << 6 | opcode
}

fn abx(opcode: u32, a: u32, bx: u32) -> u32 {
    a << 24 | bx << 6 | opcode
}

/// A jump from one instruction to another
fn jump(from: usize, to: usize) -> u32 {
    abx(JMP, 0, (to as i32 - from as i32 - 1 + 131071) as u32)
}

/// A function up to the ones within it, with the constants "x", "y" and "f"
fn function_start(functions_within: u32) -> Vec<u8> {
    // No name, line, and debug information
    let mut data = vec![0; 8 + 4];
    data.extend([0, 0, 0, 250]);
    data.extend([0; 3 * 4]);
    data.extend(3_u32.to_le_bytes());
    for name in *b"xyf" {
        data.push(4);
        data.extend(2_u64.to_le_bytes());
        data.extend([name, 0]);
    }
    data.extend(functions_within.to_le_bytes());
    data
}

fn function_end(code: &[u32]) -> Vec<u8> {
    let mut data = (code.len() as u32 + 1).to_le_bytes().to_vec();
    data.extend(code.iter().chain([&abc(RETURN, 0, 1, 0)]).flat_map(|instruction| instruction.to_le_bytes()));
    data
}

fn header() -> Vec<u8> {
    let mut data = b"\x1BLua\x50\x01\x04\x08\x04\x06\x08\x09\x09\x08".to_vec();
    data.extend(3.14159265358979E7_f64.to_le_bytes());
    data
}

/// Decompiles from a thread with a small stack.
fn decompile_data(data: Vec<u8>) -> Result<String, String> {
    let run = move || decompile(&LuaFile::read(&data).unwrap()).map_err(|e| e.to_string());
    std::thread::Builder::new().stack_size(256 << 10).spawn(run).unwrap().join().unwrap()
}

fn decompile_code(code: &[u32]) -> Result<String, String> {
    decompile_data([header(), function_start(0), function_end(code)].concat())
}

fn assert_stopped(result: Result<String, String>, message: &str) {
    let error = result.map(|text| format!("{} bytes of text", text.len())).unwrap_err();
    assert!(error.ends_with(message), "{error}");
}

const TOO_DEEP: &str = "The function is nested too deeply.";

#[test]
fn functions_within_functions() {
    let nested = |count: usize, innermost: &[u32]| {
        let mut data = header();
        (0..count).for_each(|_| data.extend(function_start(1)));
        data.extend(function_start(0));
        data.extend(function_end(innermost));
        let code = [abx(CLOSURE, 0, 0), abx(SETGLOBAL, 0, 0)];
        (0..count).for_each(|_| data.extend(function_end(&code)));
        decompile_data(data)
    };
    let text = nested(3000, &[]).unwrap();
    assert_eq!(text.matches("function x()").count(), 3000);
    assert_stopped(nested(12_000, &[]), TOO_DEEP);
    // Each of the lines begins with 12,000 spaces
    assert_stopped(nested(3000, &vec![abc(RETURN, 0, 1, 0); 23_000]), "The decompiled text is too long.");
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
        code.extend([abc(EQ, 0, 0, 1), jump(code.len() + 1, target(i)), abx(SETGLOBAL, 0, 2)]);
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
    assert_stopped(nested(40_000), "The control flow of the function is too complex.");
}

#[test]
fn small_files_of_large_instructions() {
    // Each of these instructions has 250 registers
    let too_large = "The bytecode is too large.";
    assert_stopped(decompile_code(&vec![abc(CALL, 0, 250, 250); 50_000]), too_large);
    assert_stopped(decompile_code(&vec![abc(LOADNIL, 0, 249, 0); 50_000]), too_large);
}

#[test]
fn jumps_in_a_circle() {
    // Jumps that only lead to each other. The C# doesn't end for these.
    for code in [vec![jump(0, 0)], vec![jump(0, 1), jump(1, 0)], ifs(1, |_| 3)] {
        let _ = decompile_code(&code);
    }
    let mut code = ifs(50, |i| (i * 7919) % 150);
    code.extend([jump(152, 40), jump(153, 153)]);
    let _ = decompile_code(&code);
}

#[test]
fn parameters_of_havok_script() {
    // There the count of parameters has 32 bits. A function of one instruction, with nothing else in it:
    for count in [0_u32, 256, 257, 0xFFFF, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF] {
        let mut data = b"\x1BLua\x51\x0E\x00\x04\x08\x04\x04\x00".to_vec();
        data.resize(0xEE, 0);
        data.extend([[0; 4], count.to_be_bytes()].concat());
        data.push(0);
        data.extend([[0; 4], [0; 4], 1_u32.to_be_bytes()].concat());
        data.resize(data.len().next_multiple_of(4), 0);
        data.extend([0; 4]);
        // No constants, debug information or functions
        data.extend([0; 4 * 7 + 8 * 2 + 4 + 4]);
        let file = LuaFile::read(&data).unwrap();
        assert_eq!(file.main_function().num_params, count);
        let result = decompile_lua_function(DecompilationOptions::default(), &Lua50Decompiler, &file).unwrap();
        let error = result.source.err().unwrap_or_default();
        let is_too_many = count > 256 && (count as i32) > 0;
        assert_eq!(error.contains("Register number out of bounds"), is_too_many, "{count}: {error}");
    }
}
