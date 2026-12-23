//! Reading the decompiler's fixtures

pub fn fixture(name: &str) -> serde_json::Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

/// The names and bytecode of the programs
pub fn programs() -> Vec<(String, Vec<u8>)> {
    programs_of("luadec_passes/programs.json")
}

pub fn programs_of(name: &str) -> Vec<(String, Vec<u8>)> {
    let program = |program: &serde_json::Value| {
        (program["Name"].as_str().unwrap().to_string(), base64(program["Bytecode"].as_str().unwrap()))
    };
    fixture(name).as_array().unwrap().iter().map(program).collect()
}

pub fn base64(text: &str) -> Vec<u8> {
    let mut bits = 0;
    let mut bit_count = 0;
    let mut data = Vec::new();
    for c in text.bytes().filter(|&c| c != b'=') {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        bits = bits << 6 | u32::from(value);
        bit_count += 6;
        if bit_count >= 8 {
            bit_count -= 8;
            data.push((bits >> bit_count) as u8);
        }
    }
    data
}

/// FNV-1a
#[allow(dead_code, reason = "only some of the test files need it")]
pub fn hash(data: &[u8]) -> String {
    let hash = data.iter().fold(2166136261, |hash: u32, &b| (hash ^ u32::from(b)).wrapping_mul(16777619));
    format!("{hash:08x}")
}
