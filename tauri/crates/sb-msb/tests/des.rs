mod common;

use sb_io::SoulsFile;
use sb_msb::des::MapFile;
use sb_msb::Shape;

#[test]
fn reads_and_writes() {
    for name in ["empty", "full", "names", "branches"] {
        common::check::<MapFile>(&format!("des/{name}"));
    }
}

#[test]
fn makes_new_entries() {
    common::check_new::<MapFile>("des/new", &[]);
    assert!(MapFile::default().to_bytes().unwrap() == common::fixture("des/empty.msb"));
}

#[test]
fn recognizes_its_files() {
    assert!(MapFile::is(&common::fixture("des/full.msb")));
    assert!(!MapFile::is(&common::fixture("ds1/full.msb")));
    assert!(!MapFile::is(&common::fixture("bb/full.msb")));
}

#[test]
fn survives_damage() {
    common::check_damaged::<MapFile>("des/branches", 500);
    common::check_damaged::<MapFile>("des/names", 120);
    common::check_damaged::<MapFile>("des/full", 120);
}

/// Takes out what the C# loses: other versions, which are only read when asserts are ignored.
fn lose(msb: &mut MapFile) {
    msb.models.version = 0;
    msb.events.version = 0;
    msb.regions.version = 0;
    msb.parts.version = 0;
    msb.trees.version = 0;
}

#[test]
fn damage_does_what_it_does_in_csharp() {
    common::check_damaged_with::<MapFile>("des", lose, |_, _| false);
}

#[test]
fn keeps_other_versions() {
    let mut bytes = common::fixture("des/empty.msb");
    bytes[3] = 2;
    assert!(MapFile::from_bytes(&bytes).is_err());
    let msb = MapFile::from_bytes_with(&bytes, true).unwrap();
    assert_eq!(msb.models.version, 2);
    assert!(msb.to_bytes().unwrap() == bytes);
}

#[test]
fn reads_trees() {
    let msb = common::check::<MapFile>("des/branches");
    let shorts: Vec<_> = msb.trees.entries.iter().map(|tree| tree.unk_shorts.len()).collect();
    assert_eq!(shorts, [0, 1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(msb.trees.entries[2].unk_shorts, [-1, 0x101]);
}

#[test]
fn refuses_composite_shapes() {
    let mut msb = common::check::<MapFile>("des/full");
    msb.regions.entries[0].shape = Shape::from_number(6).unwrap();
    assert!(msb.to_bytes().is_err());
}
