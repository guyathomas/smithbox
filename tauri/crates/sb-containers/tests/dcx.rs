mod common;

use common::*;
use sb_containers::{compress, decompress, decompress_with, is_dcx, DcxType, Game, ReadOptions};
use sb_io::Error;

/// The parts of a file that don't depend on the compression library: everything outside the given ranges.
fn without(data: &[u8], length: usize, ranges: &[std::ops::Range<usize>]) -> Vec<u8> {
    let keep = |i: &usize| !ranges.iter().any(|range| range.contains(i));
    (0..length).filter(keep).map(|i| data[i]).collect()
}

fn i32_at(data: &[u8], offset: usize) -> usize {
    i32::from_be_bytes(data[offset..offset + 4].try_into().unwrap()) as usize
}

#[test]
fn compressed_files_match_dotnet() {
    let json = json("dcx/compress.json");
    let mut unreadable = 0;
    for case in cases(&json) {
        let dcx_type: DcxType = get(&case["Type"]);
        let Some(kind) = case["Kind"].as_str() else {
            assert!(case["Error"].is_string());
            assert!(compress(&[0], dcx_type).is_err(), "{dcx_type:?}");
            continue;
        };
        let data = payload(kind, get(&case["Length"]));
        let name = format!("{dcx_type:?} {kind} {}", data.len());
        let ours = compress(&data, dcx_type).unwrap();
        assert!(decompress(&ours).unwrap() == (data.clone(), dcx_type), "{name}");

        let Some(file) = case["File"].as_str() else {
            // The C# library can't read its own file
            assert_eq!(dcx_type, DcxType::DcxEdge);
            unreadable += 1;
            continue;
        };
        let theirs = bytes(file);
        assert_eq!(is_dcx(&theirs), case["IsDcx"], "{name}");
        assert_eq!(dcx_type, get(&case["Detected"]), "{name}");
        assert_eq!(case["Same"], true, "{name}");
        assert!(decompress(&theirs).unwrap() == (data.clone(), dcx_type), "{name}");

        let (header, size, data_start) = match dcx_type {
            DcxType::Zlib => (2, 0..0, 0),
            DcxType::DcpDflt => (0x2C, 0x28..0x2C, 0x2C),
            DcxType::DcxEdge => (0x70, 0x20..0x24, 0x70),
            _ => (0x4C, 0x20..0x24, 0x4C),
        };
        let mut skip = vec![size.clone()];
        if dcx_type == DcxType::DcxEdge && data.len() == 0x10000 {
            // The size of the last chunk, which SoulsFormats writes as 0 (see compress_dcx_edge)
            skip.push(0x60..0x64);
            assert_eq!((i32_at(&ours, 0x60), i32_at(&theirs, 0x60)), (0x10000, 0));
        }
        assert_eq!(without(&ours, header, &skip), without(&theirs, header, &skip), "{name}");

        match dcx_type {
            DcxType::DcxEdge => check_chunks(&ours, data.len(), &name),
            DcxType::DcxZstd => {
                assert_eq!(ours.len(), (data_start + i32_at(&ours, 0x20)).next_multiple_of(0x10), "{name}");
                assert_eq!(theirs.len() % 0x10, 0, "{name}");
                // Up to the first block: no content size, and a window no larger than the games allow
                assert_eq!(ours[data_start..data_start + 6], theirs[data_start..data_start + 6], "{name}");
            }
            DcxType::DcpDflt => {
                assert_eq!(ours.len(), data_start + i32_at(&ours, 0x28) + 8, "{name}");
                assert_eq!(ours[ours.len() - 12..], theirs[theirs.len() - 12..], "{name}: checksum and DCA");
            }
            _ => {
                if dcx_type != DcxType::Zlib {
                    assert_eq!(ours.len(), data_start + i32_at(&ours, 0x20), "{name}");
                    assert_eq!(theirs.len(), data_start + i32_at(&theirs, 0x20), "{name}");
                }
                assert_eq!(ours[ours.len() - 4..], theirs[theirs.len() - 4..], "{name}: checksum");
            }
        }
    }
    assert_eq!(unreadable, 2);
}

fn check_chunks(file: &[u8], length: usize, name: &str) {
    let count = i32_at(file, 0x68);
    assert_eq!(count, length.div_ceil(0x10000), "{name}");
    let data_start = 0x70 + count * 0x10;
    let (mut end, mut total) = (0, 0);
    for i in 0..count {
        let entry = 0x70 + i * 0x10;
        let (offset, size) = (i32_at(file, entry + 4), i32_at(file, entry + 8));
        assert_eq!((i32_at(file, entry), offset), (0, end), "{name}");
        end = (offset + size).next_multiple_of(0x10);
        total += size;
    }
    assert_eq!(file.len(), data_start + end, "{name}");
    assert_eq!(i32_at(file, 0x20), total, "{name}");
}

#[test]
fn default_types_match_dotnet() {
    let json = json("dcx/defaults.json");
    let games = [
        ("DemonsSouls", Game::Des),
        ("DarkSouls1", Game::Ds1),
        ("DarkSouls2", Game::Ds2),
        ("Bloodborne", Game::Bb),
        ("DarkSouls3", Game::Ds3),
        ("Sekiro", Game::Sdt),
        ("EldenRing", Game::Er),
        ("AC6", Game::Ac6),
    ];
    assert_eq!(json.as_object().unwrap().len(), games.len());
    for (name, game) in games {
        assert_eq!(DcxType::default_for(game), get(&json[name]), "{name}");
    }
}

#[test]
fn edge_chunks_that_do_not_compress_are_stored() {
    let data = payload("mixed", 0x11000);
    let file = compress(&data, DcxType::DcxEdge).unwrap();
    assert_eq!((i32_at(&file, 0x70 + 8), i32_at(&file, 0x70 + 12)), (0x10000, 0));
    assert_eq!(i32_at(&file, 0x80 + 12), 1);
    assert!(file[0x90..0x10090] == data[..0x10000]);
}

#[test]
fn unusual_files_are_read_as_dotnet_does() {
    for case in cases(&json("dcx/read.json")) {
        let file: String = get(&case["File"]);
        let game: Option<Game> = get(&case["Project"]);
        let options = ReadOptions {
            ignore_asserts: get(&case["IgnoreAsserts"]),
            dcx_fallback: game.and_then(DcxType::fallback_for),
        };
        match decompress_with(&bytes(&file), &options) {
            Ok((data, dcx_type)) => {
                assert_eq!(Some(dcx_type), get(&case["Type"]), "{file}");
                assert_eq!(data.len(), case["Length"], "{file}");
                assert_eq!(hash(&data), case["Hash"], "{file}");
            }
            Err(e) => assert!(case["Type"].is_null(), "{file}: {e}"),
        }
    }
}

#[test]
fn damaged_headers_are_read_as_dotnet_does() {
    for case in cases(&json("dcx/damaged.json")) {
        let file: String = get(&case["File"]);
        let options = ReadOptions { ignore_asserts: get(&case["IgnoreAsserts"]), dcx_fallback: None };
        check_damaged(&format!("{file} {options:?}"), &bytes(&file), &case["Results"], |data| {
            decompress_with(data, &options).map(|(data, _)| data)
        });
    }
}

#[test]
fn an_impossible_edge_size_is_refused() {
    let mut file = compress(&payload("text", 1000), DcxType::DcxEdge).unwrap();
    file[0x1C] = 0x7F;
    assert!(matches!(decompress(&file), Err(Error::InvalidData(_))));
}

#[test]
fn types_are_serialized_by_their_dotnet_names() {
    assert_eq!(serde_json::to_value(DcxType::DcxDflt11000_44_9_15).unwrap(), "DCX_DFLT_11000_44_9_15");
    let names: Vec<_> = DcxType::ALL.iter().map(|t| serde_json::to_value(t).unwrap()).collect();
    assert_eq!(names[..4], ["Unknown", "None", "Zlib", "DCP_EDGE"]);
}
