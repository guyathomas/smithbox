mod common;

use sb_io::SoulsFile;
use sb_msb::ds3::events::EventData;
use sb_msb::ds3::parts::Part;
use sb_msb::ds3::parts_poses::Bone;
use sb_msb::ds3::MapFile;
use sb_msb::{BoneNames, Entry, Shape};

#[test]
fn reads_and_writes() {
    for name in ["empty", "full", "names", "branches"] {
        common::check::<MapFile>(&format!("ds3/{name}"));
    }
}

#[test]
fn makes_new_entries() {
    common::check_new::<MapFile>("ds3/new", &[]);
    assert_eq!(MapFile::default().to_bytes().unwrap(), common::fixture("ds3/empty.msb"));
}

/// A part without a SIB path isn't padded like one with an empty path.
#[test]
fn writes_a_part_without_a_path() {
    let mut msb = MapFile::default();
    let player = Part::KINDS.iter().position(|kind| kind.name == "Player").unwrap();
    msb.parts.entries.push(Part::new_of(player));
    assert_eq!(msb.to_bytes().unwrap(), common::fixture("ds3/part.msb"));
}

#[test]
fn survives_damage() {
    common::check_damaged::<MapFile>("ds3/branches", 500);
    common::check_damaged::<MapFile>("ds3/names", 120);
    common::check_damaged::<MapFile>("ds3/full", 120);
}

/// Takes out what the C# loses or changes.
fn lose(msb: &mut MapFile) {
    msb.bone_names = BoneNames::new("MAPSTUDIO_BONE_NAME_STRING", false);
    // Others are only read when asserts are ignored
    let new = MapFile::default();
    msb.models.version = new.models.version;
    msb.events.version = new.events.version;
    msb.regions.version = new.regions.version;
    msb.routes.version = new.routes.version;
    msb.layers.version = new.layers.version;
    msb.parts.version = new.parts.version;
    msb.parts_poses.version = new.parts_poses.version;
    for event in &mut msb.events.entries {
        if let EventData::PseudoMultiplayer(event) = &mut event.data {
            (event.ignored1, event.ignored2) = (0, 0);
        }
    }
}

#[test]
fn damage_does_what_it_does_in_csharp() {
    common::check_damaged_with::<MapFile>("ds3", lose, |_, _| false);
}

#[test]
fn missing_data_does_what_it_does_in_csharp() {
    common::check_damaged_with::<MapFile>("ds3/offsets", lose, |_, _| false);
}

#[test]
fn keeps_what_csharp_loses() {
    let mut msb = common::check::<MapFile>("ds3/full");
    let event = msb.events.entries.iter_mut().find(|event| event.kind().name == "PseudoMultiplayer").unwrap();
    let EventData::PseudoMultiplayer(data) = &mut event.data else { unreachable!() };
    (data.ignored1, data.ignored2) = (0xFF, 0xFE);
    assert_eq!(MapFile::from_bytes(&msb.to_bytes().unwrap()).unwrap().events, msb.events);
}

#[test]
fn keeps_the_names_of_bones() {
    let bones = |msb: &MapFile, pose: usize| -> Vec<_> {
        msb.parts_poses.entries[pose].bones.iter().map(|bone| bone.name.clone()).collect()
    };
    let msb = common::check::<MapFile>("ds3/branches");
    assert_eq!(msb.bone_names.names, ["Master", "Spine", "Neck", " {1}", "首"]);

    // Those that nothing uses come last, and don't become more
    let mut fewer = msb.clone();
    fewer.parts_poses.entries.remove(0);
    let bytes = fewer.to_bytes().unwrap();
    let read = MapFile::from_bytes(&bytes).unwrap();
    assert_eq!(read.bone_names.names, ["Neck", " {1}", "Spine", "首", "Master"]);
    assert_eq!(bones(&read, 1), bones(&msb, 2));
    assert_eq!(read.to_bytes().unwrap(), bytes);

    // Two bones with one name stay two
    let mut same = msb.clone();
    same.bone_names.names.clear();
    same.parts_poses.entries.truncate(1);
    same.parts_poses.entries[0].bones =
        ["a", "a {2}"].map(|name| Bone { name: Some(name.into()), ..Bone::default() }).into();
    let bytes = same.to_bytes().unwrap();
    let text: Vec<u8> = "a {2}".encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert!(!bytes.windows(text.len()).any(|window| window == text));
    let read = MapFile::from_bytes(&bytes).unwrap();
    assert_eq!(bones(&read, 0), [Some("a".into()), Some("a {2}".into())]);
}

#[test]
fn refuses_composite_shapes() {
    let mut msb = common::check::<MapFile>("ds3/full");
    msb.regions.entries[0].shape = Shape::from_number(6).unwrap();
    assert!(msb.to_bytes().is_err());
}
