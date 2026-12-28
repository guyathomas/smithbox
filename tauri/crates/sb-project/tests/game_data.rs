#[path = "common/game_data.rs"]
pub mod game_data;

use std::path::PathBuf;

use sb_contract::ProjectType;

#[test]
fn game_data_accepts_csharp_and_rust_lists_with_quoted_windows_paths() {
    let folder = r"C:\Games\Mod = Trial\Game";
    for separator in [':', '='] {
        let line = format!("\u{feff}  ER {separator} \"{folder}\" \r");
        assert_eq!(game_data::entry(&line), Some(("ER", folder)));
    }
    for line in ["  # ER: .", ";ER=.", "// ER: .", "", "ER: \"\"", "no separator"] {
        assert_eq!(game_data::entry(line), None);
    }
}

#[test]
fn game_data_requires_a_compatible_installation() {
    let optional = "# enable one below\nUNKNOWN=.\nNONE=.\nDES: .\nER: Cargo.toml";
    assert!(game_data::locations("gparam", optional.as_bytes()).is_err());
    let mixed = format!("{optional}\n  ds3: \".\"\r\n");
    assert_eq!(game_data::locations("gparam", mixed.as_bytes()).unwrap(), [(ProjectType::DS3, PathBuf::from("."))]);
}

#[test]
fn game_data_reads_the_windows_powershell_list_encoding() {
    let list: Vec<_> = "\u{feff}DS3: \".\"\r\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert_eq!(game_data::locations("gparam", &list).unwrap(), [(ProjectType::DS3, PathBuf::from("."))]);
}
