mod common;

use sb_io::{Color, SoulsFile};
use sb_msb::ds2::events::EventData;
use sb_msb::ds2::part_poses::{Bone, PartPose};
use sb_msb::ds2::parts::{Part, PartData};
use sb_msb::ds2::regions::RegionData;
use sb_msb::ds2::{MapFile, MapFormat};
use sb_msb::{BoneNames, EmptyParam, Entry, Shape};

const FORMATS: [(&str, MapFormat); 3] =
    [("scholar", MapFormat::DarkSouls2Scholar), ("le", MapFormat::DarkSouls2Le), ("be", MapFormat::DarkSouls2Be)];

fn new<E: Entry>(kind: &str) -> E {
    E::new_of(E::KINDS.iter().position(|k| k.name == kind).unwrap())
}

/// An entry has what its names stand for beside them, which is set while reading.
fn read_back(msb: &MapFile) -> MapFile {
    let mut read = rewrite(msb);
    for (part, written) in read.parts.entries.iter_mut().zip(&msb.parts.entries) {
        part.model_index = written.model_index;
    }
    read
}

fn rewrite(msb: &MapFile) -> MapFile {
    let bytes = msb.to_bytes().unwrap();
    let read = MapFile::from_bytes(&bytes).unwrap();
    assert!(read.to_bytes().unwrap() == bytes);
    read
}

#[test]
fn reads_and_writes() {
    for (folder, format) in FORMATS {
        for name in ["empty", "full", "names", "branches"] {
            assert_eq!(common::check::<MapFile>(&format!("ds2/{folder}/{name}")).format, format);
        }
        let empty = MapFile { format, ..MapFile::default() };
        assert_eq!(empty.to_bytes().unwrap(), common::fixture(&format!("ds2/{folder}/empty.msb")));
    }
}

#[test]
fn makes_new_entries() {
    // The C# gives a collision a filter that can't be read again
    common::check_new::<MapFile>("ds2/new", &["HitFilterID"]);
    for (_, format) in FORMATS {
        let mut msb = MapFile { format, ..MapFile::default() };
        msb.parts.entries.push(new("Collision"));
        msb.events.entries.push(new("Light"));
        assert_eq!(read_back(&msb), msb);
    }
}

#[test]
fn recognizes_only_scholar() {
    for (folder, format) in FORMATS {
        let bytes = common::fixture(&format!("ds2/{folder}/full.msb"));
        assert_eq!(MapFile::is(&bytes), format == MapFormat::DarkSouls2Scholar, "{folder}");
    }
    // Other games have the same header
    assert!(!MapFile::is(&common::fixture("ds3/full.msb")));
    assert!(!MapFile::is(b"MSB "));
}

#[test]
fn survives_damage() {
    for (folder, _) in FORMATS {
        common::check_damaged::<MapFile>(&format!("ds2/{folder}/branches"), 300);
        common::check_damaged::<MapFile>(&format!("ds2/{folder}/names"), 100);
        common::check_damaged::<MapFile>(&format!("ds2/{folder}/full"), 100);
    }
}

/// Takes out what the C# loses or changes.
fn lose(msb: &mut MapFile) {
    msb.bone_names = BoneNames::new("MAPSTUDIO_BONE_NAME_STRING", true);
    // Others are only read when asserts are ignored
    msb.models.version = 5;
    msb.events.version = 5;
    msb.regions.version = 5;
    msb.routes = EmptyParam::new(5, "ROUTE_PARAM_ST");
    msb.layers = EmptyParam::new(5, "LAYER_PARAM_ST");
    msb.parts.version = 5;
    msb.part_poses.version = 0;
    for event in &mut msb.events.entries {
        if let EventData::Shadow(shadow) = &mut event.data {
            (shadow.light_id, shadow.parsed_depth_offset) = (0, 0.0);
        }
    }
    for region in &mut msb.regions.entries {
        (region.ignored1, region.ignored2, region.ignored3) = (0, 0, 0);
        match &mut region.data {
            RegionData::Light(light) => light.ignored1 = 0,
            RegionData::Wind(wind) => (wind.ignored1, wind.ignored2) = (0, 0),
            _ => {}
        }
    }
}

#[test]
fn damage_does_what_it_does_in_csharp() {
    for (folder, _) in FORMATS {
        common::check_damaged_except::<MapFile>(
            &format!("ds2/{folder}"),
            |_, _| false,
            |msb, csharp, _| {
                lose(msb);
                // It can't write a bone without a name
                csharp == "unwritable"
                    && msb.part_poses.entries.iter().any(|pose| pose.bones.iter().any(|bone| bone.name.is_none()))
            },
        );
    }
}

#[test]
fn keeps_what_csharp_loses() {
    for (folder, _) in FORMATS {
        let mut msb = common::check::<MapFile>(&format!("ds2/{folder}/full"));
        for event in &mut msb.events.entries {
            if let EventData::Shadow(shadow) = &mut event.data {
                (shadow.light_id, shadow.parsed_depth_offset, shadow.color) =
                    (7, 0.5, Color { r: 1, g: 2, b: 3, a: 4 });
            }
        }
        for region in &mut msb.regions.entries {
            (region.ignored1, region.ignored2, region.ignored3) = (1, -2, 3);
            match &mut region.data {
                RegionData::Light(light) => light.ignored1 = -4,
                RegionData::Wind(wind) => (wind.ignored1, wind.ignored2) = (5, -6),
                _ => {}
            }
        }
        assert_eq!(rewrite(&msb), msb);
    }
}

#[test]
fn keeps_the_names_of_bones() {
    for (folder, _) in FORMATS {
        let bones = |msb: &MapFile, pose: usize| -> Vec<_> {
            msb.part_poses.entries[pose].bones.iter().map(|bone| bone.name.clone()).collect()
        };
        let msb = common::check::<MapFile>(&format!("ds2/{folder}/branches"));
        assert_eq!(msb.bone_names.names, ["Master", "Spine", "Neck", " {1}", "首"]);

        // Those that nothing uses come last
        let mut fewer = msb.clone();
        fewer.part_poses.entries.remove(0);
        let read = rewrite(&fewer);
        assert_eq!(read.bone_names.names, ["Neck", " {1}", "Spine", "首", "Master"]);
        assert_eq!(bones(&read, 1), bones(&msb, 2));

        // One without a name adds nothing. The C# can't write it
        let mut unnamed = msb.clone();
        unnamed.part_poses.entries[0].bones[0].name = None;
        let read = rewrite(&unnamed);
        assert_eq!(bones(&read, 0), [None, Some("Spine".into()), Some("Master".into())]);
        assert_eq!(read.bone_names.names.len(), 5);
    }
}

/// An index counts entries of the kind the C# looks among, and a name in other case is another.
#[test]
fn finds_names_like_csharp() {
    let mut msb = MapFile::default();
    msb.parts.entries.extend([new::<Part>("Object"), new::<Part>("Collision"), new::<Part>("ConnectCollision")]);
    for (part, name) in msb.parts.entries.iter_mut().zip(["o", "h", "c"]) {
        part.name = name.into();
    }
    let PartData::ConnectCollision(connection) = &mut msb.parts.entries[2].data else { unreachable!() };
    connection.collision_name = Some("h".into());
    // The index among the collisions, not all parts
    let PartData::ConnectCollision(connection) = &rewrite(&msb).parts.entries[2].data else { unreachable!() };
    assert_eq!((connection.collision_name.as_deref(), connection.collision_index), (Some("h"), 0));

    let PartData::ConnectCollision(connection) = &mut msb.parts.entries[2].data else { unreachable!() };
    connection.collision_name = Some("H".into());
    assert!(msb.to_bytes().unwrap_err().to_string().contains("\"H\", which does not exist"));
}

#[test]
fn refuses_what_can_not_be_stored() {
    let mut msb = MapFile::default();
    let mut pose = new::<PartPose>("PartPose");
    pose.bones = vec![Bone::default(); 0x8000];
    msb.part_poses.entries.push(pose);
    assert!(msb.to_bytes().is_err());
    msb.part_poses.entries[0].bones.pop();
    rewrite(&msb);

    let mut msb = common::check::<MapFile>("ds2/le/full");
    msb.regions.entries[0].shape = Shape::from_number(6).unwrap();
    assert!(msb.to_bytes().is_err());
}
