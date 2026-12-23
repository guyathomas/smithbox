use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use super::ignore_case::ignore_case_key;
use super::path_builder::sanitise;
use super::shipped::{parse_supported, read};
use super::texture_index::TextureIndex;

#[test]
fn paths_have_forward_slashes_and_lower_case() {
    assert_eq!(sanitise(r"Map\M10_00_00_00\A.FLVER").unwrap().as_str(), "/map/m10_00_00_00/a.flver");
    assert_eq!(sanitise(""), None);
    assert_eq!(sanitise(r"\/"), None);
}

/// For every character below U+20000.
#[test]
fn the_same_letters_are_equal_as_in_dotnet() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/locators/same_letters.txt");
    let expected: BTreeSet<String> = fs::read_to_string(file).unwrap().lines().map(str::to_owned).collect();
    let mut groups: BTreeMap<String, String> = BTreeMap::new();
    for c in (0..0x20000).filter_map(char::from_u32) {
        groups.entry(ignore_case_key(c.encode_utf8(&mut [0; 4]))).or_default().push(c);
    }
    let found: BTreeSet<String> = groups.into_values().filter(|group| group.chars().count() > 1).collect();
    assert_eq!(found, expected);
    assert_eq!(ignore_case_key("AΣςΩ_ẞ"), "aσσω_ẞ");
}

#[test]
fn a_table_that_is_missing_newer_or_broken_is_not_used() {
    assert!(read(Path::new("no such file"), TextureIndex::parse).is_none());
    let parse = |text: &str| parse_supported(text, TextureIndex::parse);
    let good = r#"{"Version":1,"Containers":[{"Path":"/a.tpf","Rank":2}],"Textures":{"Ab":[0]}}"#;
    let index = parse(good).unwrap();
    assert_eq!(index.find("aB").map(|holder| holder.path.as_str()).collect::<Vec<_>>(), ["/a.tpf"]);
    for (from, to) in [
        ("\"Version\":1", "\"Version\":2"),
        ("\"Version\":1,", ""),
        ("[0]", "[1]"),
        ("[0]", "[-1]"),
        ("/a", "../a"),
        ("}}", "}"),
    ] {
        assert!(parse(&good.replace(from, to)).is_err(), "{to}");
    }
    assert!(parse("").is_err());
}
