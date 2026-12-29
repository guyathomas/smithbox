//! Byte comparisons recorded by parity-app/Generators/MaptoolsListFiles.cs.
use super::{
    formats::{ThreadMap, Threads, Tokens},
    load::LoadList,
};
use base64::Engine;
use sb_containers::Bnd4;
use sb_io::SoulsFile;
use sb_mapfiles::Aith;
use serde::Deserialize;

const TEXT: &str =
    "#Maps\r\nmap:/MapStudio/m10_00_00_00.msb\t# first\r\n\r\n#map:/MapStudio/m11_00_00_00.msb # off\r\n";

#[test]
fn load_lists_keep_their_bytes() {
    for text in ["", "a", "map:/a\r\nmap:/b", "map:/a\nmap:/b\n\n", "map:/a  # x#y\r\n#\r\n", TEXT] {
        assert_eq!(LoadList::read(text.as_bytes()).write(), text.as_bytes());
    }
    let padded = b"map:/a\r\n\0\0\0\0\0\0\0\0\0\0\0\0";
    let mut list = LoadList::read(padded);
    assert_eq!(list.write(), padded);
    // Another length is filled up to 16
    list.lines[0].path.push_str("bc");
    assert_eq!(list.write(), b"map:/abc\r\n\0\0\0\0\0\0");
    assert_eq!(list.default_path(), "map:/MapStudio/");
}

/// What parity-app/Generators/MaptoolsListFiles.cs wrote.
#[test]
fn files_are_written_as_in_c_sharp() {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Cases {
        load_lists: Vec<Case>,
        tokens: String,
        threads: String,
    }
    #[derive(Deserialize)]
    struct Case {
        data: String,
        same: String,
        edits: Vec<Edit>,
    }
    #[derive(Deserialize)]
    struct Edit {
        line: usize,
        what: String,
        data: String,
    }
    let bytes = |text: &str| base64::engine::general_purpose::STANDARD.decode(text).unwrap();

    let cases: Cases = serde_json::from_str(include_str!("../../tests/fixtures/list_files/cases.json")).unwrap();
    for case in &cases.load_lists {
        let data = bytes(&case.data);
        let original = LoadList::read(&data);
        // C# normalizes mixed line endings. Preserve the source bytes on a no-op save,
        // and compare the encoder with the reference even in that case.
        assert_eq!(original.write(), data);
        assert_eq!(original.encode_lines(), bytes(&case.same));
        for edit in &case.edits {
            let mut list = original.clone();
            let line = &mut list.lines[edit.line];
            match edit.what.as_str() {
                "off" => line.set_enabled(false),
                "on" => line.set_enabled(true),
                "comment" => line.set_comment("new"),
                _ => line.set_comment(""),
            }
            let (now, wanted) = (list.encode_lines(), bytes(&edit.data));
            let saved = if list == original { &data } else { &wanted };
            assert_eq!(&list.write(), saved);
            assert_eq!(now, wanted, "{:?}, line {}, {}", String::from_utf8_lossy(&data), edit.line, edit.what);
        }
    }

    let mut tokens = Tokens::read(Bnd4::default()).unwrap();
    tokens.lists.insert("m01_00_00_00".into(), vec![5, 0, -3, 2_000_000_000]);
    assert_eq!(tokens.write().unwrap().files[0].bytes, bytes(&cases.tokens));
    let maps = [("m01_02_30_00", 0x12, 14), ("m09_00_00_01", 0xff, 0), ("m50_10_99_00", 0, 3)];
    let mut threads = Threads::new(Aith::default());
    threads.maps = maps.iter().map(|&(name, block, _)| ThreadMap { name: name.to_owned(), block }).collect();
    threads.generate(|map| Ok(maps.iter().find(|&&(name, _, _)| name == map).unwrap().2)).unwrap();
    assert_eq!(threads.data.to_bytes().unwrap(), bytes(&cases.threads));
}
