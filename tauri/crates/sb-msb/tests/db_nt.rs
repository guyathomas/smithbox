mod common;

use sb_io::SoulsFile;
use sb_msb::db_nt::events::EventData;
use sb_msb::db_nt::parts::{Asset, Part, PartData, SceneGparamStruct};
use sb_msb::db_nt::MapFile;
use sb_msb::Entry;

/// What is null in the C# before a map is read, but always there in the file.
const NEW: &[&str] = &["SceneGparamData", "ConnectionMapID"];
/// What a new part has in the C#, though it isn't written.
const EXTRA: &[&str] = &[
    "MapPieces.GparamData",
    "MapPieces.Unk88Data",
    "Collisions.UnkA0Data",
    "DummyAssets.DisplayData",
    "DummyAssets.GparamData",
    "DummyAssets.Unk88Data",
    "DummyEnemies.DisplayData",
    "DummyEnemies.GparamData",
    "Assets.Unk88Data",
];
/// What the C# leaves out of an asset it reads, and so can't write.
const INNER: &[&str] = &["InnerStruct68", "InnerStruct70", "InnerStruct78", "InnerStruct80"];

/// The kinds the C# can't read, and leaves out when it writes.
const UNWRITTEN: [&str; 3] = ["EnemySpawnPoint", "SoundState", "OpenCharacterActivateLimit"];

fn asset(part: &Part) -> &Asset {
    let PartData::Asset(asset) = &part.data else { panic!("{} isn't an asset", part.name) };
    asset
}

fn scene_gparam(part: &mut Part) -> Option<&mut SceneGparamStruct> {
    match &mut part.data {
        PartData::MapPiece(part) => Some(&mut part.scene_gparam_data),
        PartData::Enemy(part) => Some(&mut part.scene_gparam_data),
        PartData::DummyEnemy(part) => Some(&mut part.scene_gparam_data),
        PartData::Player(part) => Some(&mut part.scene_gparam_data),
        PartData::Collision(part) => Some(&mut part.scene_gparam_data),
        PartData::DummyAsset(part) => Some(&mut part.scene_gparam_data),
        PartData::Asset(part) => Some(&mut part.scene_gparam_data),
        PartData::PrefabAsset(part) => Some(&mut part.scene_gparam_data),
        PartData::ConnectCollision(_) => None,
    }
}

/// Takes out the blocks that the kind of a part shouldn't have.
fn lose_extra(part: &mut Part) -> bool {
    match &mut part.data {
        PartData::MapPiece(part) => part.gparam_data.take().is_some() | part.unk88_data.take().is_some(),
        PartData::Collision(part) => part.unk_a0_data.take().is_some(),
        PartData::DummyAsset(part) => {
            part.display_data.take().is_some() | part.gparam_data.take().is_some() | part.unk88_data.take().is_some()
        }
        PartData::DummyEnemy(part) => part.display_data.take().is_some() | part.gparam_data.take().is_some(),
        PartData::Asset(part) => part.unk88_data.take().is_some(),
        _ => false,
    }
}

/// The C# forgets to read a value here, and so moves those after it.
fn move_values(gparam: &mut SceneGparamStruct) {
    let g = gparam;
    let mut before = 0;
    for value in [
        &mut g.unk2c,
        &mut g.unk30,
        &mut g.unk34,
        &mut g.unk38,
        &mut g.unk3c,
        &mut g.unk40,
        &mut g.unk44,
        &mut g.unk48,
        &mut g.unk4c,
        &mut g.unk50,
        &mut g.unk54,
        &mut g.unk58,
        &mut g.unk5c,
    ] {
        std::mem::swap(value, &mut before);
    }
}

#[test]
fn reads_and_writes() {
    for name in ["empty", "full", "names", "versions"] {
        common::check::<MapFile>(&format!("db_nt/{name}"));
    }
}

#[test]
fn makes_new_entries() {
    common::check_new::<MapFile>("db_nt/new", &[NEW, EXTRA].concat());
    assert_eq!(MapFile::default().to_bytes().unwrap(), common::fixture("db_nt/empty.msb"));
}

#[test]
fn survives_damage() {
    common::check_damaged::<MapFile>("db_nt/versions", 500);
    common::check_damaged::<MapFile>("db_nt/assets", 300);
    common::check_damaged::<MapFile>("db_nt/names", 120);
    common::check_damaged::<MapFile>("db_nt/full", 120);
}

#[test]
fn damage_does_what_it_does_in_csharp() {
    common::check_damaged_except::<MapFile>(
        "db_nt",
        // Data that the C# would leave out when it writes
        |error, _| error.contains("should be 0") || error.contains("Unexpected struct98"),
        |msb, csharp, lenient| {
            msb.parts.entries.iter_mut().filter_map(scene_gparam).for_each(move_values);
            for event in &mut msb.events.entries {
                if let EventData::MapOffset(event) = &mut event.data {
                    event.rest.clear();
                }
            }
            // The C# reads blocks a kind shouldn't have, but leaves them out. It adds missing ones,
            // or fails
            let extra = msb.parts.entries.iter_mut().map(lose_extra).fold(false, |any, lost| any | lost);
            if extra && csharp.starts_with("un") || msb.parts.entries.iter().any(|part| part.missing_blocks != 0) {
                return true;
            }
            match csharp {
                // Of a part that lacks a block, or has one it shouldn't have
                "unreadable" | "unwritable" if lenient => true,
                "unreadable" => {
                    msb.models.of_kind("PrefabAsset").next().is_some()
                        || UNWRITTEN.iter().any(|kind| msb.regions.of_kind(kind).next().is_some())
                }
                "unwritable" => msb.parts.of_kind("Asset").next().is_some(),
                _ => false,
            }
        },
    );
}

#[test]
fn writes_assets_it_has_read() {
    let msb = common::check_except::<MapFile>("db_nt/assets", INNER);
    let [new, filled] = &msb.parts.entries[..] else { panic!("{} parts", msb.parts.entries.len()) };
    let (new, filled) = (asset(new), asset(filled));
    assert_eq!(new.inner_struct68, Asset::default().inner_struct68);
    assert_ne!(filled.inner_struct68, new.inner_struct68);
    assert_ne!(filled.inner_struct70, new.inner_struct70);
    assert_ne!(filled.inner_struct78, new.inner_struct78);
    assert_ne!(filled.inner_struct80, new.inner_struct80);
}

/// No real map was seen, so there may be other data where the C# expected something it had to turn off.
#[test]
fn keeps_unknown_asset_data() {
    let bytes = common::fixture("db_nt/assets.msb");
    let offsets: Vec<u8> = [0xA0u64, 0xE0, 0x120, 0x160].iter().flat_map(|offset| offset.to_le_bytes()).collect();
    let at = bytes.windows(offsets.len()).position(|part| part == offsets).unwrap();
    for value in [0, 0xA8] {
        let mut changed = bytes.clone();
        changed[at] = value;
        // It can be read, as in the C#
        let msb = MapFile::from_bytes(&changed).unwrap();
        assert_eq!(asset(&msb.parts.entries[0]).inner_struct68, None);
        assert!(asset(&msb.parts.entries[1]).inner_struct68.is_some());
        assert!(msb.to_bytes().unwrap() == changed);
        // Also when it moves
        let mut moved = msb.clone();
        moved.parts.entries[0].sib_path = "A path of another length".into();
        moved.parts.entries.reverse();
        let read = MapFile::from_bytes(&moved.to_bytes().unwrap()).unwrap();
        assert_eq!(asset(&read.parts.entries[1]), asset(&moved.parts.entries[1]));
    }
    // Something elsewhere can move away, so that isn't written
    let mut changed = bytes.clone();
    changed[at + 1] = 2;
    let msb = MapFile::from_bytes(&changed).unwrap();
    assert!(msb.to_bytes().unwrap_err().to_string().contains("asset"));
}

/// The C# can't save a part that lacks a block, and leaves out those it doesn't expect.
#[test]
fn keeps_which_blocks_parts_have() {
    let mut msb = MapFile::default();
    for i in 0..Part::KINDS.len() {
        let missing_blocks = ((i as i64 + 1) << 32) | 0xFFFF_FFFF;
        msb.parts.entries.push(Part { missing_blocks, ..Part::new_of(i) });
        let mut part = Part::new_of(i);
        match &mut part.data {
            PartData::MapPiece(part) => {
                (part.gparam_data, part.unk88_data) = (Some(Default::default()), Some(Default::default()));
            }
            PartData::Collision(part) => part.unk_a0_data = Some(Default::default()),
            PartData::DummyAsset(part) => {
                (part.gparam_data, part.unk88_data) = (Some(Default::default()), Some(Default::default()));
                part.display_data = Some(Default::default());
            }
            PartData::DummyEnemy(part) => {
                (part.gparam_data, part.display_data) = (Some(Default::default()), Some(Default::default()));
            }
            PartData::Asset(part) => part.unk88_data = Some(Default::default()),
            _ => {}
        }
        msb.parts.entries.push(part);
    }
    let bytes = msb.to_bytes().unwrap();
    let read = MapFile::from_bytes(&bytes).unwrap();
    assert!(read.to_bytes().unwrap() == bytes);
    for (read, written) in read.parts.entries.chunks(2).zip(msb.parts.entries.chunks(2)) {
        assert!(read[0].missing_blocks > 0);
        assert_eq!(read[0].data, written[0].data);
        assert_eq!((&read[1].data, read[1].missing_blocks), (&written[1].data, 0));
    }
}

#[test]
fn keeps_what_csharp_loses() {
    let mut msb = common::check::<MapFile>("db_nt/full");
    let csharp = msb.clone();
    let index = |kinds: &[sb_msb::Kind], name: &str| kinds.iter().position(|kind| kind.name == name).unwrap();
    for name in UNWRITTEN {
        msb.regions.entries.insert(0, Entry::new_of(index(sb_msb::db_nt::regions::Region::KINDS, name)));
    }
    // In the C# it has the number of an asset
    let mut model =
        <sb_msb::db_nt::models::Model as Entry>::new_of(index(sb_msb::db_nt::models::Model::KINDS, "PrefabAsset"));
    model.name = "AEP001_001_01".into();
    msb.models.entries.insert(0, model);
    for (i, gparam) in msb.parts.entries.iter_mut().filter_map(scene_gparam).enumerate() {
        (gparam.unk2c, gparam.unk30, gparam.unk5c) = (i as i32 + 1, 2, 3);
    }

    let bytes = msb.to_bytes().unwrap();
    let read = MapFile::from_bytes(&bytes).unwrap();
    assert!(read.to_bytes().unwrap() == bytes);
    let regions = csharp.regions.entries.len();
    assert_eq!(read.regions.entries[..regions], csharp.regions.entries);
    assert_eq!(read.regions.entries[regions..].iter().map(|r| r.kind().name).collect::<Vec<_>>(), UNWRITTEN);
    let model = read.models.entries.last().unwrap();
    assert_eq!((model.kind().name, model.kind().number, model.name.as_str()), ("PrefabAsset", 11, "AEP001_001_01"));
    assert_eq!(read.parts, msb.parts);
}

#[test]
fn accepts_any_last_offset() {
    let mut bytes = common::fixture("db_nt/empty.msb");
    // The last param has no entries, so its next offset is before its name
    let name: Vec<u8> = "PARTS_PARAM_ST".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let at = bytes.windows(name.len()).position(|part| part == name).unwrap() - 8;
    assert_eq!(bytes[at..at + 8], [0; 8]);
    bytes[at] = 8;
    assert_eq!(MapFile::from_bytes(&bytes).unwrap(), MapFile::default());
}
