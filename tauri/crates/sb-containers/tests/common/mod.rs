//! Reading the fixtures written by the C# library (tauri/parity, ContainersFixtures).
#![allow(dead_code)]

use md5::{Digest, Md5};
use sb_io::{Error, Result};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::path::PathBuf;

pub fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

pub fn bytes(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

pub fn json(name: &str) -> Value {
    serde_json::from_slice(&bytes(name)).unwrap()
}

/// The items of an array that must have some.
pub fn cases(value: &Value) -> &[Value] {
    let cases = value.as_array().unwrap();
    assert!(!cases.is_empty());
    cases
}

pub fn get<T: DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).unwrap()
}

pub fn hex(value: &Value) -> Vec<u8> {
    let text = value.as_str().unwrap();
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
}

pub fn hash(data: &[u8]) -> String {
    Md5::digest(data).iter().map(|b| format!("{b:02X}")).collect()
}

/// The generator's Payload.
pub fn payload(kind: &str, length: usize) -> Vec<u8> {
    let mut state = 1u32;
    (0..length)
        .map(|i| {
            state = state.wrapping_mul(1103515245).wrapping_add(12345);
            if kind == "noise" || kind == "mixed" && i < 0x10000 {
                (state >> 16) as u8
            } else {
                (i / 7 % 61) as u8
            }
        })
        .collect()
}

/// Whether an error is for a damaged file that the C# library reads as something else than it says: it cuts 64-bit
/// offsets and sizes off to 32 bits, lets the table size of an EDGE file overflow, and fills those up with zeroes to any
/// size the header has.
pub fn is_refused_on_purpose(error: &Error) -> bool {
    match error {
        Error::OutOfBounds { offset, size, .. } => i32::try_from(*offset).is_err() || i32::try_from(*size).is_err(),
        Error::InvalidData(message) => {
            message.starts_with("Unexpected size of a file in a binder")
                || message.starts_with("Unexpected") && message.contains("in EDGE DCX")
        }
        _ => false,
    }
}

/// Compares what a reader makes of a file with each of its first bytes changed in turn with what the C# library makes
/// of it. The results are the start of the hash of what the reader returns, or null if it refuses the file.
pub fn check_damaged(name: &str, data: &[u8], expected: &Value, read: impl Fn(&[u8]) -> Result<Vec<u8>>) {
    let cases = cases(expected);
    let mut refused = 0;
    for (i, expected) in cases.iter().enumerate() {
        let (offset, change) = (i / 3, [0x01, 0x80, 0xFF][i % 3]);
        let mut damaged = data.to_vec();
        damaged[offset] ^= change;
        match read(&damaged) {
            Err(e) if is_refused_on_purpose(&e) => refused += usize::from(expected.is_string()),
            result => {
                let hash = result.as_ref().ok().map(|data| hash(data)[..8].to_owned());
                let error = result.err();
                assert_eq!(
                    hash.as_deref(),
                    expected.as_str(),
                    "{name} with byte 0x{offset:X} ^ 0x{change:02X} ({error:?})"
                );
            }
        }
    }
    assert!(refused * 4 <= cases.len(), "{name}: {refused} of {} aren't compared", cases.len());
}
