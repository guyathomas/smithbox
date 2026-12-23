//! Sources compile to the bytecode, or fail with the message, that the C# application gets from Lua 5.0.2.

use sb_io::encoding::encode_shift_jis;
use sb_lua::lua50_compiler::{compile, CompileError};
use serde_json::Value;
use std::path::PathBuf;

const DEFAULT_CHUNK: &str = "@100000_battle.lua";

struct Case {
    what: String,
    source: Vec<u8>,
    chunk: Vec<u8>,
    latin1: bool,
    expected: Expected,
}

enum Expected {
    Code(Vec<u8>),
    /// The length and hash of longer bytecode.
    Hash(usize, String),
    Error(String),
}

/// In latin1 every character is a byte.
fn encode(text: &str, latin1: bool) -> Vec<u8> {
    if latin1 {
        text.chars().map(|c| u8::try_from(c).unwrap()).collect()
    } else {
        encode_shift_jis(text)
    }
}

/// The source of a case: one text, or parts, where a number says how often the next one is repeated, and '$' in it
/// stands for the number of the repetition.
fn source(case: &Value) -> String {
    let Some(parts) = case["parts"].as_array() else {
        return case["source"].as_str().unwrap().to_owned();
    };
    let mut source = String::new();
    let mut count = None;
    for part in parts {
        match (part.as_str(), count.take()) {
            (Some(text), None) => source += text,
            (Some(text), Some(count)) => source.extend((0..count).map(|i| text.replace('$', &i.to_string()))),
            (None, _) => count = part.as_u64(),
        }
    }
    source
}

fn cases() -> Vec<Case> {
    let folder: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "lua50_compiler"].iter().collect();
    let groups: Value = serde_json::from_slice(&std::fs::read(folder.join("cases.json")).unwrap()).unwrap();
    let bytecode = std::fs::read(folder.join("bytecode.bin")).unwrap();
    let mut bytecode = &bytecode[..];
    let mut cases = Vec::new();
    for (group, entries) in groups.as_object().unwrap() {
        for (i, case) in entries.as_array().unwrap().iter().enumerate() {
            let latin1 = case["latin1"] == true;
            let source = source(case);
            let expected = match (&case["error"], &case["hash"]) {
                (Value::String(message), _) => Expected::Error(message.clone()),
                (_, Value::String(hash)) => Expected::Hash(case["length"].as_u64().unwrap() as usize, hash.clone()),
                _ => {
                    let (code, rest) = bytecode.split_at(case["length"].as_u64().unwrap() as usize);
                    bytecode = rest;
                    Expected::Code(code.to_vec())
                }
            };
            cases.push(Case {
                what: format!("{group} {i}: {:?}", source.chars().take(200).collect::<String>()),
                source: encode(&source, latin1),
                chunk: encode(case["chunk"].as_str().unwrap_or(DEFAULT_CHUNK), latin1),
                latin1,
                expected,
            });
        }
    }
    assert!(bytecode.is_empty());
    cases
}

/// 64-bit FNV-1a.
fn hash(data: &[u8]) -> String {
    let hash = data.iter().fold(0xCBF29CE484222325, |hash: u64, &b| (hash ^ u64::from(b)).wrapping_mul(0x100000001B3));
    format!("{hash:016x}")
}

#[test]
fn compiles_as_lua() {
    let cases = cases();
    let mut wrong = Vec::new();
    for case in &cases {
        let result = compile(&case.source, &case.chunk);
        let problem = match (&case.expected, &result) {
            (Expected::Code(code), Ok(ours)) if ours == code => continue,
            (Expected::Code(code), Ok(ours)) => {
                let at = ours.iter().zip(code).position(|(a, b)| a != b);
                format!("{} bytes instead of {}, first difference at {at:?}", ours.len(), code.len())
            }
            (Expected::Hash(length, expected), Ok(ours)) if ours.len() == *length && hash(ours) == *expected => {
                continue
            }
            (Expected::Hash(length, _), Ok(ours)) => format!("{} bytes instead of {length}, or others", ours.len()),
            (Expected::Error(message), Err(e)) => {
                let same = if case.latin1 { e.message == encode(message, true) } else { e.to_string() == *message };
                if same {
                    continue;
                }
                format!("{e:?} instead of {message:?}", e = e.to_string())
            }
            (Expected::Error(message), Ok(_)) => format!("compiles instead of {message:?}"),
            (_, Err(e)) => format!("doesn't compile: {e}"),
        };
        wrong.push(format!("{}\n    {problem}", case.what));
    }
    assert!(wrong.is_empty(), "{} of {} cases:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

/// Every message of the compiler that a source of a possible size can give is among the cases.
#[test]
fn every_message_is_covered() {
    let messages = [
        "too many lines in a chunk", // Needs 2 GB
        "code size overflow",        // As well
        "ambiguous syntax (decimal point x string concatenation) near",
        "malformed number near",
        "unfinished long string near `<eof>'",
        "unfinished long comment near `<eof>'",
        "unfinished string near `<eof>'",
        "unfinished string near `'",
        "escape sequence too large near",
        "invalid control char near `char(",
        "too many local variables (limit=200) near",
        "too many upvalues (limit=32) near",
        "too many parameters (limit=100) near",
        "too many items in a constructor (limit=262143) near",
        "too many syntax levels near",
        "`=' expected near",
        "`)' expected near",
        "`]' expected near",
        "`}' expected near",
        "`(' expected near",
        "`do' expected near",
        "`end' expected near",
        "`then' expected near",
        "`until' expected near",
        "`in' expected near",
        "`,' expected near",
        "`)' expected (to close `(' at line ",
        "`}' expected (to close `{' at line ",
        "`end' expected (to close `if' at line ",
        "`end' expected (to close `for' at line ",
        "`end' expected (to close `while' at line ",
        "`end' expected (to close `function' at line ",
        "`end' expected (to close `do' at line ",
        "`until' expected (to close `repeat' at line ",
        "<name> expected near",
        "<name> or `...' expected near",
        "<eof> expected near",
        "`=' or `in' expected near",
        "ambiguous syntax (function call x new statement) near",
        "function arguments expected near",
        "unexpected symbol near",
        "syntax error near",
        "`while' condition too complex near",
        "no loop to break near",
        "control structure too long near",
        "function or expression too complex near",
        "constant table overflow",
        "unexpected end of file in ",
        "bad signature in ",
    ];
    let errors: Vec<_> = cases()
        .into_iter()
        .filter_map(|case| match case.expected {
            Expected::Error(message) => Some(message),
            _ => None,
        })
        .collect();
    let missing: Vec<_> = messages.iter().filter(|m| !errors.iter().any(|e| e.contains(**m))).collect();
    assert_eq!(missing, [&messages[0], &messages[1]]);
}

/// Lua would load bytecode and write it again, which the application can't get to: it only compiles what it could parse.
#[test]
fn bytecode_is_refused() {
    let code = compile(b"x = 1", b"@a.lua").unwrap();
    let error = compile(&code, b"@a.lua").unwrap_err();
    assert_eq!(error, CompileError { message: b"already compiled: a.lua".to_vec() });
}

#[test]
fn errors_show_as_text() {
    let compile = |source: &str| compile(&encode_shift_jis(source), b"@a.lua").unwrap_err();
    let error: Box<dyn std::error::Error> = Box::new(compile("x = 1 \"待機\""));
    assert_eq!(error.to_string(), "a.lua:1: unexpected symbol near `\"待機\"'");
    // Only the first byte of a character is a token, and with the quote after it that isn't a character
    let error = compile("x = 攻撃");
    assert_eq!(error.message, b"a.lua:1: unexpected symbol near `\x8D'");
    assert_eq!(error.to_string(), "a.lua:1: unexpected symbol near `?");
    // What .NET gives for characters with two codes, for pairs that are none, and for the user's own characters
    let message = b"\x87\x54 \xFA\x40 \xFA\x4A \xFC\x4B \xF0\x40 \xF9\xFC \xED\x40 \xEA\xA5 \xFD@ \xFC";
    let error = CompileError { message: message.to_vec() };
    assert_eq!(error.to_string(), "Ⅰ ⅰ ? 黑 \u{E000} \u{E757} ? ? \u{F8F1}@ ?");
}
