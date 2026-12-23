//! ASCII files.

use crate::common::{bytes, text};
use crate::dump;
use sb_fbx::FbxDocument;
use serde_json::Value;

/// The files by name, with the nodes that C# reads, or null where it fails.
pub fn cases() -> Vec<(String, Vec<u8>, Option<Vec<String>>)> {
    let cases: Value = serde_json::from_slice(&bytes("ascii.json")).unwrap();
    let case = |case: &Value| {
        // A character for each byte
        let bytes = case["Bytes"].as_str().unwrap().chars().map(|c| u8::try_from(c).unwrap()).collect();
        let lines = |lines: &Vec<Value>| lines.iter().map(|l| l.as_str().unwrap().to_owned()).collect();
        (case["Name"].as_str().unwrap().to_owned(), bytes, case["Tree"].as_array().map(lines))
    };
    cases.as_array().unwrap().iter().map(case).collect()
}

#[test]
fn files_have_the_same_nodes() {
    for (name, bytes, expected) in cases() {
        let actual = FbxDocument::from_bytes(&bytes).map(|d| dump::document(&d));
        let actual = actual.map(|text| text.lines().map(str::to_owned).collect::<Vec<_>>());
        assert_eq!(actual.as_ref().ok(), expected.as_ref(), "{name}: {actual:?}");
    }
}

/// The two forms of a file are read as the same nodes.
#[test]
fn ascii_files_can_be_written_as_binary() {
    let ascii = FbxDocument::from_bytes(text("scenes/ascii.fbx").as_bytes()).unwrap();
    for version in [7400, 7500] {
        let binary = FbxDocument::from_bytes(&ascii.to_bytes_as(version).unwrap()).unwrap();
        assert_eq!((binary.version, &binary.nodes), (version, &ascii.nodes));
    }
}
