mod common;

use sb_io::SoulsFile;
use sb_msb::ac6::events::{Event, EventData};
use sb_msb::ac6::parts::{Part, PartData};
use sb_msb::ac6::regions::{Region, RegionData};
use sb_msb::ac6::MapFile;
use sb_msb::{Entry, Shape};

/// The C# forgets the names of the routes it reads.
const ROUTES: &[&str] = &["Routes.Routes[0].Name", "Routes.Routes[1].Name", "Routes.Routes[2].Name"];

fn kind<E: Entry>(name: &str) -> usize {
    E::KINDS.iter().position(|kind| kind.name == name).unwrap()
}

fn new_region(kind_name: &str) -> Region {
    let mut region = Region::new_of(kind::<Region>(kind_name));
    region.name = "new".into();
    region
}

fn rewrite(msb: &MapFile) -> MapFile {
    let bytes = msb.to_bytes().unwrap();
    let read = MapFile::from_bytes(&bytes).unwrap();
    assert!(read.to_bytes().unwrap() == bytes);
    read
}

#[test]
fn reads_and_writes() {
    for name in ["empty", "v45", "v51"] {
        common::check::<MapFile>(&format!("ac6/{name}"));
    }
    common::check_except::<MapFile>("ac6/full", ROUTES);
    let names: Vec<_> = (0..18).map(|i| format!("Routes.Routes[{i}].Name")).collect();
    common::check_except::<MapFile>("ac6/names", &names.iter().map(String::as_str).collect::<Vec<_>>());
}

#[test]
fn makes_new_entries() {
    common::check_new::<MapFile>("ac6/new", &["WalkRegionNames"]);
    assert_eq!(MapFile::default().to_bytes().unwrap(), common::fixture("ac6/empty.msb"));
}

/// The C# has the first region here, though the file has no index.
#[test]
fn keeps_that_regions_have_no_data() {
    let msb = common::check_except::<MapFile>("ac6/branches", &["WindSFX[0].WindAreaName"]);
    let others: Vec<_> = msb.regions.of_kind("Other").map(|region| region.other_type_data.len()).collect();
    // With what fills it up to a multiple of 8
    assert_eq!(others, [0, 0, 8, 24]);
    let structs = msb.parts.entries.iter().map(|part| match &part.data {
        PartData::Enemy(enemy) => enemy.unk_enemy_struct70.is_some(),
        _ => unreachable!(),
    });
    assert_eq!(structs.collect::<Vec<_>>(), [false, true]);
}

#[test]
fn survives_damage() {
    common::check_damaged::<MapFile>("ac6/branches", 500);
    common::check_damaged::<MapFile>("ac6/v51", 200);
    common::check_damaged::<MapFile>("ac6/names", 120);
    common::check_damaged::<MapFile>("ac6/full", 120);
}

#[test]
fn damage_does_what_it_does_in_csharp() {
    common::check_damaged_except::<MapFile>(
        "ac6",
        // A struct of a part that shouldn't be there
        |error, _| error.contains("should be 0"),
        |msb, csharp, lenient| {
            msb.routes.entries.iter_mut().for_each(|route| route.name.clear());
            // An event without data stays without, and isn't given zeros and the first part. The C# fails for a part
            // A composite shape without data refers to nothing, not to the first region
            let empty = Shape::Composite { children: Default::default() };
            lenient && csharp == "unwritable"
                || msb.regions.entries.iter().any(|region| region.shape == empty)
                || msb.events.entries.iter().any(|event| event.missing_blocks != 0)
                || csharp == "unwritable" && msb.parts.entries.iter().any(|part| part.missing_blocks != 0)
        },
    );
}

#[test]
fn writes_the_data_of_new_and_changed_regions() {
    for kind in Region::KINDS {
        let mut msb = MapFile::default();
        msb.regions.entries.push(new_region(kind.name));
        let read = rewrite(&msb);
        let mut region = read.regions.entries[0].clone();
        assert_eq!(region.data, msb.regions.entries[0].data, "{}", kind.name);
        (region.type_offset, region.activation_part_index) = (0, 0);
        assert_eq!(region, msb.regions.entries[0]);
    }

    let mut msb = common::check_except::<MapFile>("ac6/branches", &["WindSFX[0].WindAreaName"]);
    // One without data gets it once there is something in it, or if it becomes another kind
    let entry = |msb: &MapFile, name: &str| msb.regions.entries.iter().position(|region| region.name == name).unwrap();
    let point = entry(&msb, "EntryPoints without");
    let RegionData::EntryPoint(data) = &mut msb.regions.entries[point].data else { unreachable!() };
    data.priority = 5;
    let edge = entry(&msb, "JumpEdgeRestrictions without");
    msb.regions.entries[edge] = msb.regions.entries[edge].change_kind(kind::<Region>("BigJump"));
    let sfx = entry(&msb, "SFX without");
    let bytes = msb.to_bytes().unwrap();
    let read = MapFile::from_bytes(&bytes).unwrap();
    for name in ["EntryPoints without", "JumpEdgeRestrictions without"] {
        assert!(read.regions.entries[entry(&read, name)].type_offset > 0, "{name}");
    }
    assert_eq!(read.regions.entries[entry(&read, "EntryPoints without")].data, msb.regions.entries[point].data);
    assert_eq!(read.regions.entries[entry(&read, "SFX without")], msb.regions.entries[sfx]);
}

/// The C# gives such an event zeros and the first part and region, and can't save such a part.
#[test]
fn keeps_that_events_and_parts_lack_data() {
    let lacking = |kind: usize| ((kind as i64 + 1) << 32) | 0xFFFF_FFFF;
    let mut msb = MapFile::default();
    for i in 0..Event::KINDS.len() {
        msb.events.entries.push(Event { missing_blocks: lacking(i), ..Event::new_of(i) });
    }
    for i in 0..Part::KINDS.len() {
        msb.parts.entries.push(Part { missing_blocks: lacking(i), ..Part::new_of(i) });
    }
    let mut msb = rewrite(&msb);
    for event in &msb.events.entries {
        assert_eq!(event.missing_blocks != 0, event.kind().name != "Other", "{}", event.kind().name);
        assert_eq!(event.data, Event::new_of(event.kind_index()).data);
    }
    let with_gparam = |part: &&Part| !matches!(part.kind().name, "Player" | "ConnectCollision");
    assert!(msb.parts.entries.iter().filter(with_gparam).all(|part| part.missing_blocks != 0));

    // Something put in it, or another kind, brings it back
    let treasure = &mut msb.events.entries[kind::<Event>("Treasure")];
    let EventData::Treasure(data) = &mut treasure.data else { unreachable!() };
    data.action_button_id += 1;
    let treasure = treasure.data.clone();
    let enemy = &mut msb.parts.entries[kind::<Part>("Enemy")];
    let PartData::Enemy(data) = &mut enemy.data else { unreachable!() };
    data.gparam_config_struct.light_id += 1;
    let enemy = enemy.data.clone();
    msb.parts.entries.push(msb.parts.entries[kind::<Part>("MapPiece")].change_kind(kind::<Part>("Asset")));
    let read = rewrite(&msb);
    let event = &read.events.entries[kind::<Event>("Treasure")];
    assert_eq!((&event.data, event.missing_blocks), (&treasure, 0));
    let part = &read.parts.entries[kind::<Part>("Enemy")];
    assert_eq!((&part.data, part.missing_blocks), (&enemy, 0));
    let assets: Vec<_> = read.parts.of_kind("Asset").map(|part| part.missing_blocks != 0).collect();
    assert_eq!(assets, [true, false]);
}

/// Their offset is 0 in the maps of the game.
#[test]
fn gives_no_data_to_a_region_that_becomes_a_kind_without_any() {
    let mut msb = MapFile::default();
    msb.regions.entries.push(new_region("BigJump"));
    let mut msb = rewrite(&msb);
    assert!(msb.regions.entries[0].type_offset > 0);
    msb.regions.entries[0] = msb.regions.entries[0].change_kind(kind::<Region>("JumpEdgeRestriction"));
    assert!(rewrite(&msb).regions.entries[0].type_offset < 0);
}

#[test]
fn keeps_the_names_of_routes() {
    let msb = common::check_except::<MapFile>("ac6/routes", ROUTES);
    let names: Vec<_> = msb.routes.entries.iter().map(|route| route.name.as_str()).collect();
    assert_eq!(names, ["route", "ルート", "route {2}"]);
}

/// The C# makes 64 names, though the file has room for 24.
#[test]
fn writes_new_patrol_routes() {
    let mut msb = MapFile::default();
    msb.events.entries.push(Entry::new_of(kind::<Event>("PatrolRoute")));
    msb.regions.entries.push(new_region("Patrol"));
    let EventData::PatrolRoute(route) = &mut msb.events.entries[0].data else { unreachable!() };
    route.walk_region_names[23] = Some("new".into());
    let read = rewrite(&msb);
    assert_eq!(read.events, msb.events);
}

#[test]
fn refuses_what_can_not_be_stored() {
    let mut msb = MapFile::default();
    msb.regions.entries = vec![new_region("Patrol"); 2];
    msb.regions.entries[0].parent_region_names = vec![None; 0x8000];
    assert!(msb.to_bytes().is_err());
    msb.regions.entries[0].parent_region_names.pop();
    rewrite(&msb);
}

/// The C# reads these maps, but can't save them.
#[test]
fn refuses_parts_that_do_not_fit() {
    let bytes = common::fixture("ac6/full.msb");
    let msb = MapFile::from_bytes(&bytes).unwrap();
    let name: Vec<u8> = "Players b\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let at = bytes.windows(name.len()).rposition(|part| part == name).unwrap();
    let offset = |start: usize| u64::from_le_bytes(bytes[start..start + 8].try_into().unwrap()) as usize;
    let start = (8..at).rev().find(|&start| start + offset(start) == at);
    let start = start.unwrap();
    let mut changed = bytes.clone();
    changed[start + 0x70] = 8;
    assert!(MapFile::from_bytes(&changed).unwrap_err().to_string().contains("gparam"));
    // Unless asserts are ignored
    assert_eq!(MapFile::from_bytes_with(&changed, true).unwrap(), msb);
}

#[test]
fn stores_composite_shapes() {
    let msb = common::check_except::<MapFile>("ac6/branches", &["WindSFX[0].WindAreaName"]);
    assert!(msb.regions.entries.iter().any(|region| matches!(region.shape, Shape::Composite { .. })));
}
