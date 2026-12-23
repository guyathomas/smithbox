//! Compares with fixtures written by the C# library (tauri/parity).

use sb_io::{encoding, Reader, Writer};
use serde_json::Value;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn shift_jis_decoding_matches_dotnet() {
    let data = fixture("shift_jis_decode.bin");
    let mut position = 0;
    let sequences =
        (0..0x100u32).map(|i| vec![i as u8]).chain((0x8000..0x10000u32).map(|i| vec![(i >> 8) as u8, i as u8]));
    let mut wrong = Vec::new();
    for bytes in sequences {
        let length = data[position] as usize;
        let units: Vec<u16> = data[position + 1..position + 1 + length * 2]
            .as_chunks()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        position += 1 + length * 2;
        let (expected, actual) = (String::from_utf16_lossy(&units), encoding::decode_shift_jis(&bytes));
        if actual != expected {
            wrong.push(format!("{bytes:02X?}: {expected:?} in .NET, {actual:?} here"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} differ, e.g. {:#?}",
        wrong.len(),
        wrong.iter().step_by(wrong.len() / 40 + 1).collect::<Vec<_>>()
    );
}

#[test]
fn shift_jis_encoding_matches_dotnet() {
    let data = fixture("shift_jis_encode.bin");
    let mut wrong = Vec::new();
    for (code, entry) in data.as_chunks::<3>().0.iter().enumerate() {
        let Some(c) = char::from_u32(code as u32) else { continue };
        let expected = &entry[1..1 + entry[0] as usize];
        let actual = encoding::encode_shift_jis(&c.to_string());
        if actual != expected {
            wrong.push(format!("U+{code:04X}: {expected:02X?} in .NET, {actual:02X?} here"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} differ, e.g. {:#?}",
        wrong.len(),
        wrong.iter().step_by(wrong.len() / 40 + 1).collect::<Vec<_>>()
    );
}

#[test]
fn text_edge_cases_match_dotnet() {
    let json: Value = serde_json::from_slice(&fixture("text.json")).unwrap();
    let bytes =
        |key: &str| -> Vec<u8> { json[key].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u8).collect() };
    assert_eq!(encoding::decode_ascii(&[0x41, 0x80, 0xFF]), json["AsciiDecode"]);
    assert_eq!(encoding::encode_ascii("a😀é"), bytes("AsciiEncodeSurrogatePair"));
    assert_eq!(encoding::encode_shift_jis("a😀é"), bytes("ShiftJisEncodeSurrogatePair"));
    assert_eq!(encoding::decode_utf16(&[0x41, 0, 0x42], false), json["Utf16OddLength"]);
    assert_eq!(encoding::decode_utf16(&[0x00, 0xD8, 0x41, 0], false), json["Utf16LoneSurrogate"]);
}

#[test]
fn writer_matches_dotnet() {
    for (big_endian, name) in [(false, "writer_le.bin"), (true, "writer_be.bin")] {
        let mut bw = Writer::new(big_endian);
        bw.write_u8(0xAB);
        bw.pad(4).unwrap();
        bw.reserve_i32("a").unwrap();
        bw.varint_long = true;
        bw.reserve_varint("v").unwrap();
        bw.varint_long = false;
        bw.write_varint(-2);
        bw.write_i16(-300);
        bw.write_u16(60000);
        bw.write_f32(1.5);
        bw.write_f64(-2.25);
        bw.write_i64(i64::MIN + 5);
        bw.write_fix_str("テスト", 9, 0x11);
        bw.write_fix_str("テスト", 5, 0);
        bw.write_fix_str_w("abc", 12, 0x22);
        bw.write_fix_str_w("abcdef", 6, 0);
        bw.write_shift_jis("地図", true);
        bw.write_utf16("地図", true);
        bw.write_map_id_bytes(&[0, 40, 52, 61]);
        bw.fill_i32("a", 0x01020304).unwrap();
        bw.varint_long = true;
        bw.fill_varint("v", 0x0102030405060708).unwrap();
        bw.pad_relative(3, 16).unwrap();
        assert_eq!(bw.finish().unwrap(), fixture(name), "{name}");
    }
}

/// A write past the end of the data, by its name in the fixture.
type GapWrite = (&'static str, fn(&mut Writer));

#[test]
fn edge_cases_match_dotnet() {
    let json: Value = serde_json::from_slice(&fixture("edge_cases.json")).unwrap();
    let int = |v: &Value| v.as_i64().unwrap();
    let bytes = |v: &Value| -> Vec<u8> { v.as_array().unwrap().iter().map(|b| int(b) as u8).collect() };
    let field = bytes(&json["field"]);

    for case in json["fixStrW"].as_array().unwrap() {
        let mut br = Reader::new(case["bigEndian"].as_bool().unwrap(), &field);
        br.set_position(int(&case["start"]));
        assert_eq!(br.read_fix_str_w(int(&case["size"]) as usize).unwrap(), case["text"], "{case}");
        assert_eq!(br.position(), int(&case["end"]), "{case}");
    }

    for case in json["pads"].as_array().unwrap() {
        let mut br = Reader::new(false, &field);
        br.set_position(int(&case["position"]));
        br.pad_relative(int(&case["start"]), int(&case["align"])).unwrap();
        assert_eq!(br.position(), int(&case["end"]), "{case}");
    }

    let writes: [GapWrite; 10] = [
        ("nothing", |_| {}),
        ("byte", |bw| bw.write_u8(2)),
        ("bytes", |bw| bw.write_bytes(&[])),
        ("sbytes", |bw| bw.write_i8s(&[])),
        ("ascii", |bw| bw.write_ascii("", false)),
        ("shiftJis", |bw| bw.write_shift_jis("", false)),
        ("utf16", |bw| bw.write_utf16("", false)),
        ("fixStr", |bw| bw.write_fix_str("", 0, 0)),
        ("pattern", |bw| bw.write_pattern(0, 0)),
        ("mapId", |bw| bw.write_map_id_bytes(&[])),
    ];
    let gaps = json["gaps"].as_object().unwrap();
    assert_eq!(gaps.len(), writes.len());
    for (name, write) in writes {
        let mut bw = Writer::new(false);
        bw.write_u8(1);
        bw.set_position(8).unwrap();
        write(&mut bw);
        assert_eq!(bw.finish().unwrap(), bytes(&gaps[name]), "{name}");
    }

    let nan = f32::NAN.to_le_bytes();
    assert_eq!(Reader::new(false, &nan).assert_f32(&[f32::NAN]).is_ok(), json["nanAssertPasses"]);
    assert_eq!(Reader::new(false, &field).get_i8s(100, 0).unwrap().len() as i64, int(&json["emptySBytesPastTheEnd"]));
}
