mod common;

use sb_io::SoulsFile;
use sb_msb::ac6::events::{Event, EventData};
use sb_msb::ac6::parts::PartData;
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
        // An event or a struct of a part that is missing, or shouldn't be there
        |error, _| error.contains("must not be 0") || error.contains("should be 0"),
        |msb, csharp, lenient| {
            msb.routes.entries.iter_mut().for_each(|route| route.name.clear());
            // An event without data gets that of a new one, not zeros and the first part
            let has_no_data = |event: &Event| {
                matches!(event.data, EventData::Treasure(_) | EventData::Generator(_))
                    && event.data == Event::new_of(event.kind_index()).data
            };
            lenient && (csharp == "unwritable" || msb.events.entries.iter().any(has_no_data))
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
        assert_eq!(read.regions.entries[entry(&read, name)].type_offset, 1, "{name}");
    }
    assert_eq!(read.regions.entries[entry(&read, "EntryPoints without")].data, msb.regions.entries[point].data);
    assert_eq!(read.regions.entries[entry(&read, "SFX without")], msb.regions.entries[sfx]);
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
