mod common;

use sb_io::SoulsFile;
use sb_msb::er::events::{Event, EventData};
use sb_msb::er::regions::Region;
use sb_msb::er::MapFile;
use sb_msb::{Entry, Msb, Shape};

#[test]
fn reads_and_writes() {
    for name in ["empty", "full", "names", "versions"] {
        common::check::<MapFile>(&format!("er/{name}"));
    }
}

#[test]
fn makes_new_entries() {
    common::check_new::<MapFile>("er/new", &[]);
    assert_eq!(MapFile::default().to_bytes().unwrap(), common::fixture("er/empty.msb"));
}

#[test]
fn survives_damage() {
    common::check_damaged::<MapFile>("er/versions", 500);
    common::check_damaged::<MapFile>("er/names", 120);
    common::check_damaged::<MapFile>("er/full", 120);
}

#[test]
fn keeps_the_numbers_of_other_entries() {
    let msb = common::check::<MapFile>("er/full");
    assert_eq!(msb.routes.of_kind("Other").map(|route| route.other_id).collect::<Vec<_>>(), [0, 1234]);
}

#[test]
fn finds_missing_references() {
    let mut msb = common::check::<MapFile>("er/full");
    let index = msb.parts.entries.iter().position(|part| part.name == "MapPieces b").unwrap();
    msb.parts.entries[index].model_name = Some("nothing".into());
    let region = msb.regions.entries.iter().position(|region| matches!(region.shape, Shape::Composite { .. })).unwrap();
    let Shape::Composite { children } = &mut msb.regions.entries[region].shape else { unreachable!() };
    children[0].region_name = Some("nowhere".into());

    let missing = msb.missing_references().unwrap();
    let found: Vec<_> = missing.iter().map(|missing| (missing.index, missing.name.as_str())).collect();
    assert_eq!(found, [(region, "nowhere"), (index, "nothing")]);
    let error = msb.to_bytes().unwrap_err().to_string();
    assert!(error.contains(&missing[0].to_string()), "{error}");
    assert_eq!(missing[1].to_string(), "\"MapPiece MapPieces b\" references \"nothing\", which does not exist");
}

#[test]
fn finds_names_in_any_case() {
    let mut msb = common::check::<MapFile>("er/full");
    let bytes = msb.to_bytes().unwrap();
    for part in &mut msb.parts.entries {
        part.model_name = part.model_name.as_ref().map(|name| name.to_uppercase());
    }
    assert!(msb.to_bytes().unwrap() != bytes, "the instance counts only include exact names");
    for part in &mut msb.parts.entries {
        part.model_name = part.model_name.as_ref().map(|name| name.replace(" B", " b"));
    }
    assert_eq!(msb.missing_references().unwrap(), []);
}

#[test]
fn edits_by_name() {
    let mut msb = common::check::<MapFile>("er/full");
    let param = msb.param_mut("Parts").unwrap();
    let index = (0..param.len()).find(|&i| param.entry(i).unwrap().name() == "Enemies b").unwrap();
    let copy = {
        let enemy = param.entry_mut(index).unwrap();
        sb_fields::set(enemy, "ThinkParamID", 12.into()).unwrap();
        sb_fields::set(enemy, "entitygroupids[3]", 99.into()).unwrap_err();
        sb_fields::set(enemy, "EntityGroupIDs[3]", 99.into()).unwrap();
        assert!(sb_fields::set(enemy, "UnkE3C", 40000.into()).is_err());
        enemy.set_name("copy".into());
        sb_fields::snapshot(enemy)
    };
    param.insert(0, &copy).unwrap();
    let enemies: Vec<_> = msb.parts.of_kind("Enemy").collect();
    assert_eq!((enemies.len(), enemies[0].entity_group_ids[3]), (3, 99));

    // Entries are written by kind, wherever they were added
    let written = MapFile::from_bytes(&msb.to_bytes().unwrap()).unwrap();
    let kinds: Vec<_> = written.parts.entries.iter().map(|part| part.kind_index()).collect();
    assert!(kinds.is_sorted());
    assert_eq!(written.parts.of_kind("Enemy").next().unwrap().name, "copy");

    let dummy = msb.parts.of_kind("Enemy").next().unwrap().change_kind(5);
    assert_eq!((dummy.kind().name, dummy.name.as_str(), dummy.entity_group_ids[3]), ("DummyEnemy", "copy", 99));
}

#[test]
fn damage_does_what_it_does_in_csharp() {
    common::check_damaged_like_csharp::<MapFile>("er", |_, _| false);
}

#[test]
fn describes_attributes() {
    let msb = MapFile::default();
    let attribute = |param: &str, kind: &str, field: &str, name: &str| {
        let param = msb.param(param).unwrap();
        let index = param.kinds().iter().position(|k| k.name == kind).unwrap();
        param.describe_kind(index).unwrap().field(field).unwrap().attribute(name).cloned()
    };
    let part = attribute("Parts", "Asset", "UnkT54PartName", "MSBReference").unwrap();
    assert_eq!(part.arg("ReferenceType"), Some("SoulsFormats.MSBE+Part"));
    let goods = attribute("Events", "PseudoMultiplayer", "ActivateGoodsID", "MSBParamReference").unwrap();
    assert_eq!(goods.arg("ParamName"), Some("EquipParamGoods"));
    assert!(attribute("Routes", "MufflingPortalLink", "PortalA", "MSBRegionIDReference").is_some());
    assert!(attribute("Parts", "ConnectCollision", "CollisionName", "NoRenderGroupInheritence").is_some());
    assert!(attribute("Parts", "Asset", "UnkModelMaskAndAnimID", "EldenRingAssetMask").is_some());
    assert_eq!(attribute("Parts", "Asset", "UnkT5C", "EldenRingAssetMask"), None);
}

#[test]
fn regroups_like_csharp() {
    let msb = MapFile::from_bytes(&common::fixture("er/shuffled.msb")).unwrap();
    assert!(msb.to_bytes().unwrap() == common::fixture("er/shuffled.saved.msb"));
}

/// C# cuts these off and writes a file that means something else.
#[test]
fn refuses_what_can_not_be_stored() {
    let mut msb = MapFile::default();
    msb.regions.entries.push(Region::new_of(0));
    msb.regions.entries[0].unk_a = vec![0; 0x8000];
    assert!(msb.to_bytes().is_err());
    msb.regions.entries[0].unk_a.pop();
    assert!(msb.to_bytes().is_ok());

    let mut msb = MapFile::default();
    msb.regions.entries = vec![Region::new_of(0); 0x8001];
    for (i, region) in msb.regions.entries.iter_mut().enumerate() {
        region.name = format!("region {i}");
    }
    let mut event = Event::new_of(6);
    let EventData::PatrolInfo(patrol) = &mut event.data else { unreachable!() };
    patrol.walk_region_names[3] = Some("region 32767".into());
    msb.events.entries.push(event);
    assert!(msb.to_bytes().is_ok());
    let EventData::PatrolInfo(patrol) = &mut msb.events.entries[0].data else { unreachable!() };
    patrol.walk_region_names[3] = Some("region 32768".into());
    assert!(msb.to_bytes().unwrap_err().to_string().contains("PatrolInfo Event: PatrolInfo"));
}
