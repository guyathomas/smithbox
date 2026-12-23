mod common;

use sb_io::SoulsFile;
use sb_msb::sdt::MapFile;

#[test]
fn reads_and_writes() {
    for name in ["empty", "full", "names", "versions"] {
        common::check::<MapFile>(&format!("sdt/{name}"));
    }
}

#[test]
fn makes_new_entries() {
    common::check_new::<MapFile>("sdt/new", &[]);
    assert_eq!(MapFile::default().to_bytes().unwrap(), common::fixture("sdt/empty.msb"));
}

#[test]
fn survives_damage() {
    common::check_damaged::<MapFile>("sdt/versions", 500);
    common::check_damaged::<MapFile>("sdt/names", 120);
    common::check_damaged::<MapFile>("sdt/full", 120);
}

#[test]
fn damage_does_what_it_does_in_csharp() {
    common::check_damaged_like_csharp::<MapFile>("sdt", |_, _| false);
}
