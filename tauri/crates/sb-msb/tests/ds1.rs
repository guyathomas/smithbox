mod common;

use sb_io::SoulsFile;
use sb_msb::ds1::parts::PartData;
use sb_msb::ds1::MapFile;
use sb_msb::Shape;

const ALL: [&str; 8] = ["empty", "full", "names", "branches", "empty-be", "full-be", "names-be", "branches-be"];

#[test]
fn reads_and_writes() {
    for name in ALL {
        let msb = common::check::<MapFile>(&format!("ds1/{name}"));
        assert_eq!(msb.big_endian, name.ends_with("-be"), "{name}");
        assert!(MapFile::is(&common::fixture(&format!("ds1/{name}.msb"))), "{name}");
    }
    assert!(!MapFile::is(&common::fixture("bb/full.msb")));
}

/// Both byte orders have the same values, and either can be saved as the other.
#[test]
fn changes_the_byte_order() {
    for name in ["empty", "full", "names", "branches"] {
        let mut msb = common::check::<MapFile>(&format!("ds1/{name}"));
        msb.big_endian = true;
        assert_eq!(msb, common::check::<MapFile>(&format!("ds1/{name}-be")));
    }
}

/// The C# has no indices in a new generator before it is written.
#[test]
fn makes_new_entries() {
    common::check_new::<MapFile>("ds1/new", &["SpawnPointIndices", "SpawnPartIndices"]);
    assert!(MapFile::default().to_bytes().unwrap() == common::fixture("ds1/empty.msb"));
}

#[test]
fn survives_damage() {
    common::check_damaged::<MapFile>("ds1/branches", 300);
    common::check_damaged::<MapFile>("ds1/branches-be", 300);
    common::check_damaged::<MapFile>("ds1/names", 120);
    common::check_damaged::<MapFile>("ds1/full", 120);
    common::check_damaged::<MapFile>("ds1/full-be", 120);
}

/// Takes out what the C# loses: other versions, which are only read when asserts are ignored, and which of the
/// environments with a name a collision has.
fn lose(msb: &mut MapFile) {
    msb.models.version = 0;
    msb.events.version = 0;
    msb.regions.version = 0;
    msb.parts.version = 0;
    let names: Vec<_> = msb.events.of_kind("Environment").map(|event| event.name.clone()).collect();
    for part in &mut msb.parts.entries {
        let PartData::Collision(collision) = &mut part.data else { continue };
        if let Some(name) = collision.env_light_map_spot_name.as_mut().filter(|name| !names.contains(name)) {
            *name = sb_msb::reambiguate(name);
        }
    }
}

#[test]
fn damage_does_what_it_does_in_csharp() {
    common::check_damaged_with::<MapFile>("ds1", lose, |_, _| false);
}

#[test]
fn keeps_which_environment_a_collision_has() {
    let mut msb = common::check::<MapFile>("ds1/branches");
    let collision = |msb: &MapFile| {
        let mut parts = msb.parts.of_kind("Collision");
        let PartData::Collision(collision) = &parts.next().unwrap().data else { unreachable!() };
        (collision.env_light_map_spot_name.clone().unwrap(), collision.env_light_map_spot_index)
    };
    assert_eq!(collision(&msb), ("環境".into(), 1));
    for event in msb.events.entries.iter_mut().filter(|event| event.name == "空") {
        event.name = "環境".into();
    }
    // Now it means the first
    let read = MapFile::from_bytes(&msb.to_bytes().unwrap()).unwrap();
    assert_eq!(collision(&read), ("環境".into(), 0));

    for part in &mut msb.parts.entries {
        if let PartData::Collision(collision) = &mut part.data {
            collision.env_light_map_spot_name = Some("環境 {2}".into());
        }
    }
    let bytes = msb.to_bytes().unwrap();
    let read = MapFile::from_bytes(&bytes).unwrap();
    assert_eq!(collision(&read), ("環境 {2}".into(), 1));
    assert_eq!(read.to_bytes().unwrap(), bytes);
}

#[test]
fn refuses_composite_shapes() {
    let mut msb = common::check::<MapFile>("ds1/full");
    msb.regions.entries[0].shape = Shape::from_number(6).unwrap();
    assert!(msb.to_bytes().is_err());
}
