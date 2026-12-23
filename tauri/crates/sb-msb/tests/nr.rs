mod common;

use sb_io::SoulsFile;
use sb_msb::nr::events::EventData;
use sb_msb::nr::regions::RegionData;
use sb_msb::nr::MapFile;
use sb_msb::{Entry, Msb};

/// The kinds the C# can't read, and leaves out when it writes.
const UNWRITTEN: [(&str, &str); 7] = [
    ("Events", "AutoDrawGroup"),
    ("Regions", "StaticWaypoint"),
    ("Regions", "MapGridLayerConnection"),
    ("Regions", "EnemySpawnPoint"),
    ("Regions", "SoundState"),
    ("Regions", "MapVisibilityOverride"),
    ("Regions", "OpenCharacterActivateLimit"),
];

fn has_unwritten(msb: &MapFile) -> bool {
    UNWRITTEN.iter().any(|(param, kind)| match *param {
        "Events" => msb.events.of_kind(kind).next().is_some(),
        _ => msb.regions.of_kind(kind).next().is_some(),
    })
}

/// The C# drops the data of events it has no fields for.
fn lose_rest(msb: &mut MapFile) {
    for event in &mut msb.events.entries {
        match &mut event.data {
            EventData::MapOffset(event) => event.rest.clear(),
            EventData::PseudoMultiplayer(event) => event.rest.clear(),
            EventData::PatrolInfo(event) => event.rest.clear(),
            EventData::AutoDrawGroup(event) => event.rest.clear(),
            EventData::SignPuddle(event) => event.rest.clear(),
            EventData::RetryPoint(event) => event.rest.clear(),
            _ => {}
        }
    }
}

#[test]
fn reads_and_writes() {
    for name in ["empty", "full", "names", "versions", "v77", "v78", "v79"] {
        common::check::<MapFile>(&format!("nr/{name}"));
    }
}

#[test]
fn makes_new_entries() {
    common::check_new::<MapFile>("nr/new", &[]);
    assert_eq!(MapFile::default().to_bytes().unwrap(), common::fixture("nr/empty.msb"));
}

#[test]
fn survives_damage() {
    common::check_damaged::<MapFile>("nr/versions", 500);
    common::check_damaged::<MapFile>("nr/names", 120);
    common::check_damaged::<MapFile>("nr/full", 120);
}

#[test]
fn damage_does_what_it_does_in_csharp() {
    common::check_damaged_except::<MapFile>(
        "nr",
        |_, _| false,
        |msb, csharp, _| {
            lose_rest(msb);
            csharp == "unreadable" && has_unwritten(msb)
        },
    );
}

#[test]
fn stores_team_fights_by_version() {
    let read = |name: &str| {
        let msb = common::check::<MapFile>(name);
        let fight = msb.events.entries.into_iter().nth(1).unwrap();
        let EventData::TeamFight(fight) = fight.data else { panic!("{:?}", fight.data) };
        (fight.item_lot_deep_night != -1, fight.override_item_lot_param_id1 != -1)
    };
    assert_eq!(read("nr/v77"), (false, false));
    assert_eq!(read("nr/v78"), (true, false));
    assert_eq!(read("nr/v79"), (true, false));

    // The version of the param counts, not that of the map the event comes from
    let full = MapFile::from_bytes(&common::fixture("nr/full.msb")).unwrap();
    assert_eq!(full.events.version, 80);
    let mut old = MapFile::from_bytes(&common::fixture("nr/v77.msb")).unwrap();
    let length = old.to_bytes().unwrap().len();
    old.events.entries = full.events.of_kind("TeamFight").cloned().collect();
    for event in &mut old.events.entries {
        (event.part_name, event.region_name) = (None, None);
    }
    assert_eq!(old.to_bytes().unwrap().len(), length);
    old.events.version = 80;
    let new = MapFile::from_bytes(&old.to_bytes().unwrap()).unwrap();
    assert_eq!(new.events.entries, old.events.entries);
}

#[test]
fn reads_regions_without_type_data() {
    let msb = MapFile::from_bytes(&common::fixture("nr/optional.msb")).unwrap();
    let written = common::fixture("nr/optional-written.msb");
    assert!(msb.to_bytes().unwrap() == written);
    assert_eq!(MapFile::from_bytes(&written).unwrap(), msb);

    // Other kinds must have it. The offset is at 0x58, and the name follows the offsets
    let mut msb = MapFile::default();
    msb.regions.entries.push(Entry::new_of(0));
    let mut bytes = msb.to_bytes().unwrap();
    let name: Vec<u8> = "Region: EntryPoint".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let start = bytes.windows(name.len()).position(|part| part == name).unwrap() - 0x68;
    bytes[start + 0x58..start + 0x60].fill(0);
    assert!(MapFile::from_bytes(&bytes).unwrap_err().to_string().contains("type_data"));
    let lenient = MapFile::from_bytes_with(&bytes, true).unwrap();
    assert!(matches!(lenient.regions.entries[0].data, RegionData::EntryPoint(_)));
}

#[test]
fn keeps_the_kinds_csharp_loses() {
    let mut msb = MapFile::from_bytes(&common::fixture("nr/full.msb")).unwrap();
    let csharp = msb.clone();
    for (label, kind) in UNWRITTEN {
        let param = msb.param_mut(label).unwrap();
        let index = param.kinds().iter().position(|k| k.name == kind).unwrap();
        for name in ["2", "1"] {
            let mut entry = sb_fields::ObjectValue::new(param.describe_kind(index).unwrap());
            sb_fields::set(&mut entry, "Name", format!("{kind} {name}").into()).unwrap();
            param.insert(0, &entry).unwrap();
        }
    }
    assert!(has_unwritten(&msb));

    let read = MapFile::from_bytes(&msb.to_bytes().unwrap()).unwrap();
    for (label, kind) in UNWRITTEN {
        let param = read.param(label).unwrap();
        let entries = (0..param.len()).filter_map(|i| param.entry(i)).filter(|entry| entry.kind().name == kind);
        assert_eq!(
            entries.map(|entry| entry.name().to_string()).collect::<Vec<_>>(),
            [1, 2].map(|n| format!("{kind} {n}"))
        );
    }
    // They come last, so everything else stays as it was
    assert_eq!(read.events.entries[..csharp.events.entries.len()], csharp.events.entries);
    assert_eq!(read.regions.entries[..csharp.regions.entries.len()], csharp.regions.entries);
    assert_eq!((read.parts, read.models), (csharp.parts, csharp.models));
}

#[test]
fn keeps_the_numbers_of_other_routes() {
    let msb = common::check::<MapFile>("nr/full");
    assert_eq!(msb.routes.of_kind("Other").map(|route| route.other_id).collect::<Vec<_>>(), [0, 1234]);
}

#[test]
fn describes_attributes() {
    let msb = MapFile::default();
    let param = msb.param("Routes").unwrap();
    let portal = param.describe_kind(0).unwrap();
    let reference = portal.field("PortalA").unwrap().attribute("MSBRegionIDReference").unwrap();
    assert_eq!(reference.arg("ReferenceType"), Some("SoulsFormats.MSB_NR+Region+OcclusionPortal"));
}

/// The C# has classes without fields for these, and drops their data. It opens no map with an `AutoDrawGroup`.
#[test]
fn keeps_the_data_of_unknown_events() {
    let mut msb = MapFile::default();
    let kind = |name: &str| sb_msb::nr::events::Event::KINDS.iter().position(|kind| kind.name == name).unwrap();
    for name in ["AutoDrawGroup", "RetryPoint", "AutoDrawGroup"] {
        msb.events.entries.push(Entry::new_of(kind(name)));
    }
    for (i, event) in msb.events.entries.iter_mut().enumerate() {
        match &mut event.data {
            EventData::AutoDrawGroup(event) => event.rest = vec![i as u8 + 1; 0x18],
            EventData::RetryPoint(event) => event.rest = vec![7; 8],
            _ => unreachable!(),
        }
    }
    let bytes = msb.to_bytes().unwrap();
    let read = MapFile::from_bytes(&bytes).unwrap();
    assert!(read.to_bytes().unwrap() == bytes);
    let data = |msb: &MapFile, name: &str| msb.events.of_kind(name).map(|event| event.data.clone()).collect::<Vec<_>>();
    for name in ["AutoDrawGroup", "RetryPoint"] {
        assert_eq!(data(&read, name), data(&msb, name));
    }
}
