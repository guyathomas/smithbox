mod common;

use sb_io::SoulsFile;
use sb_msb::bb::parts::PartData;
use sb_msb::bb::MapFile;
use sb_msb::{Entry, Msb, Shape};

#[test]
fn reads_and_writes() {
    for name in ["empty", "full", "names", "branches"] {
        common::check::<MapFile>(&format!("bb/{name}"));
    }
}

#[test]
fn makes_new_entries() {
    common::check_new::<MapFile>("bb/new", &[]);
    assert!(MapFile::default().to_bytes().unwrap() == common::fixture("bb/empty.msb"));
}

#[test]
fn survives_damage() {
    common::check_damaged::<MapFile>("bb/branches", 200);
    common::check_damaged::<MapFile>("bb/patrols", 500);
    common::check_damaged::<MapFile>("bb/names", 120);
    common::check_damaged::<MapFile>("bb/full", 120);
}

/// Every enemy's patrol, by its name.
fn patrols(msb: &mut MapFile) -> Vec<&mut Option<String>> {
    let parts = msb.parts.entries.iter_mut();
    let names = parts.filter_map(|part| match &mut part.data {
        PartData::Enemy(enemy) | PartData::DummyEnemy(enemy) => Some(&mut enemy.patrol_info_name),
        _ => None,
    });
    names.collect()
}

/// Takes out what the C# loses: other versions, which are only read when asserts are ignored, and which of the patrols
/// with a name an enemy has.
fn lose(msb: &mut MapFile) {
    let new = MapFile::default();
    msb.models.version = new.models.version;
    msb.events.version = new.events.version;
    msb.regions.version = new.regions.version;
    msb.parts.version = new.parts.version;
    let names: Vec<_> = msb.events.of_kind("PatrolInfo").map(|event| event.name.clone()).collect();
    for patrol in patrols(msb).into_iter().filter_map(|patrol| patrol.as_mut()) {
        if !names.contains(patrol) {
            *patrol = sb_msb::reambiguate(patrol);
        }
        if let Some(first) = names.iter().find(|name| name.to_lowercase() == patrol.to_lowercase()) {
            patrol.clone_from(first);
        }
    }
}

#[test]
fn damage_does_what_it_does_in_csharp() {
    common::check_damaged_with::<MapFile>("bb", lose, |_, _| false);
}

#[test]
fn keeps_which_patrol_an_enemy_has() {
    let bytes = common::fixture("bb/patrols.msb");
    let mut msb = MapFile::from_bytes(&bytes).unwrap();
    let names: Vec<_> = patrols(&mut msb).into_iter().map(|name| name.clone().unwrap()).collect();
    assert_eq!(names, ["path", "path {2}", "PATH", "last", "path {3}"]);
    assert!(msb.to_bytes().unwrap() == bytes);
    assert_eq!(msb.missing_references().unwrap(), []);

    // One that is gone isn't replaced by another
    let mut fewer = msb.clone();
    let last = fewer.events.entries.iter().rposition(|event| event.name == "path").unwrap();
    fewer.events.entries.remove(last);
    let missing = fewer.missing_references().unwrap();
    assert_eq!(missing.iter().map(|missing| missing.name.as_str()).collect::<Vec<_>>(), ["path {3}"]);

    // Nor does one without a name count as none
    let mut blank = msb.clone();
    let event = blank.events.entries.iter_mut().find(|event| event.name == "last").unwrap();
    event.name.clear();
    let patrol = patrols(&mut blank).into_iter().find(|patrol| patrol.as_deref() == Some("last")).unwrap();
    *patrol = Some(" {1}".into());
    assert_eq!(MapFile::from_bytes(&blank.to_bytes().unwrap()).unwrap(), blank);

    lose(&mut msb);
    assert!(msb.to_bytes().unwrap() == common::fixture("bb/patrols.saved.msb"));
}

#[test]
fn describes_parts_like_csharp() {
    let msb = common::check::<MapFile>("bb/branches");
    let label = |i: usize| msb.parts.entries.iter().find(|part| part.name == format!("{i:02}")).unwrap().label();
    assert_eq!((label(0), label(5)), ("MapPiece 00".into(), "Other 05 - ddddd".into()));
}

#[test]
fn refuses_composite_shapes() {
    let mut msb = common::check::<MapFile>("bb/full");
    msb.regions.entries[0].shape = Shape::from_number(6).unwrap();
    assert!(msb.to_bytes().is_err());
}

/// The C# counts up to the index of a patrol, and finds none for a negative one.
#[test]
fn reads_a_negative_index_of_a_patrol() {
    let mut bytes = common::fixture("bb/full.msb");
    let msb = MapFile::from_bytes(&bytes).unwrap();
    // -1, of a dummy enemy
    assert_eq!(bytes[0x1F80..0x1F82], [0xFF; 2]);
    bytes[0x1F80] = 0xA2;
    assert_eq!(MapFile::from_bytes(&bytes).unwrap(), msb);
}
