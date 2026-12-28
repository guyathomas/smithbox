use super::*;
use ed_map::companion::legacy::{self, Data, Snapshot};
use sb_containers::{read_file, write_file, BinderFile, Bnd3, DcxType};
use sb_fields::ObjectValue;
use sb_io::{SoulsFile, Vector3};
use sb_msb::MsbParam;
use sb_nav::{ngp::NgpVersion, Mcg, Mcp, Ngp, Nvm};
use sb_navmesh::nav_nvm::{self, Profile};

fn insert(list: &mut dyn MsbParam, kind: &str, fields: &[(&str, Value)]) {
    let index = list.kinds().iter().position(|k| k.name == kind).unwrap();
    let mut item = ObjectValue::new(list.describe_kind(index).unwrap());
    for (field, value) in fields {
        sb_fields::set(&mut item, field, value.clone()).unwrap();
    }
    list.insert(list.len(), &item).unwrap();
}

fn capture(world: &World) -> Snapshot {
    world.map(MAP, |p, map| Snapshot::capture(p, map.id()).unwrap().unwrap())
}

fn binder(profile: Profile) -> Bnd3 {
    let mut binder =
        Bnd3 { big_endian: profile.big_endian(), bit_big_endian: profile.big_endian(), ..Default::default() };
    let file = Nvm { big_endian: profile.big_endian(), vertices: vec![Vector3::UNIT_X], ..Default::default() };
    binder.files.push(BinderFile::new(Default::default(), 10, Some("n0000B0A10.nvm".into()), file.to_bytes().unwrap()));
    binder.files.push(BinderFile::new(Default::default(), 11, Some("unused".into()), vec![1, 2, 3]));
    binder
}

#[test]
fn ds1r_keeps_compression_preserves_neighbours_and_detects_stale_map_edits() {
    let profile = Profile::Ds1r;
    let mut msb = MapFile::new(ProjectType::DS1R).unwrap();
    insert(
        msb.parts_mut(),
        "Navmesh",
        &[
            ("Name", "n0000B0_0000".into()),
            ("ModelName", "n0000B0".into()),
            ("Position", Vector3::new(1., 2., 3.).into()),
        ],
    );
    msb.rebuild_models(MAP);
    let pack = DcxType::DcxDflt10000_24_9;
    let path = profile.binder_path(MAP);
    let world = World::new(
        ProjectType::DS1R,
        &[MAP],
        vec![
            (format!("map/MapStudio/{MAP}.msb"), msb.to_bytes().unwrap()),
            (path.clone(), write_file(&binder(profile), pack).unwrap()),
            (profile.mcp_path(MAP), Mcp::default().to_bytes().unwrap()),
            (profile.mcg_path(MAP), Mcg::default().to_bytes().unwrap()),
        ],
    );
    let before = capture(&world);
    let Data::Nvm(mut edited) = before.placed() else { panic!() };
    assert_eq!(edited.rooms[0].file.as_deref(), Some("n0000B0A10"));
    assert_eq!(edited.rooms[0].part.world.translation(), Vector3::new(1., 2., 3.));
    assert!(edited.rooms[0].part.object.is_some());
    edited.files["n0000B0A10"].vertices.push(Vector3::UNIT_Y);
    edited.files.insert("n0001B0A10".into(), Nvm::default());
    edited.mcp.as_mut().unwrap().unk04 = 42;
    edited.mcg.as_mut().unwrap().unk18 = 25;
    let changed = Data::Nvm(edited);
    world.edit(|p| {
        before.replace(p, changed.clone(), Description::new("change files"))?;
        assert!(before.replace(p, changed, Description::new("stale")).is_err());
        Ok(())
    });
    let original_binder = world.bytes(&path);
    let original_mcp = world.bytes(&profile.mcp_path(MAP));
    world.outside_change_conflicts(&profile.mcg_path(MAP));
    assert_eq!(world.bytes(&path), original_binder);
    assert_eq!(world.bytes(&profile.mcp_path(MAP)), original_mcp);
    world.save();
    let (new, compression) = read_file::<Bnd3>(&world.bytes(&path)).unwrap();
    assert_eq!(compression, pack);
    assert_eq!(new.files.iter().find(|f| f.name.as_deref() == Some("unused")).unwrap().bytes, [1, 2, 3]);
    let files = nav_nvm::read_binder(&new, &Default::default()).unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].1.vertices, [Vector3::UNIT_X, Vector3::UNIT_Y]);
    assert_eq!(Mcp::from_bytes(&world.bytes(&profile.mcp_path(MAP))).unwrap().unk04, 42);
    assert_eq!(Mcg::from_bytes(&world.bytes(&profile.mcg_path(MAP))).unwrap().unk18, 25);
    let Some(Data::Nvm(vanilla)) = legacy::vanilla(&world.cx(), MAP).unwrap() else { panic!() };
    assert_eq!(vanilla.files.len(), 1);
    assert!(vanilla.rooms[0].part.object.is_none());
    world.undo();
    world.save();
    let (restored, _) = read_file::<Bnd3>(&world.bytes(&path)).unwrap();
    assert_eq!(restored.files, binder(profile).files);
    let stale = capture(&world);
    world.set(MAP, EntityKind::Part, "Position", Vector3::ZERO);
    assert!(!world.map(MAP, |p, _| stale.matches(p)));
}

#[test]
fn a_changed_nvm_member_blocks_only_the_edits_that_touch_it() {
    let profile = Profile::Ds1;
    let path = profile.binder_path(MAP);
    let mut current = binder(profile);
    let world = World::new(ProjectType::DS1, &[MAP], vec![(path.clone(), current.to_bytes().unwrap())]);
    let snapshot = capture(&world);
    let Data::Nvm(mut next) = snapshot.placed() else { panic!() };
    next.files["n0000B0A10"].vertices.push(Vector3::UNIT_Y);
    world.edit(|p| snapshot.replace(p, Data::Nvm(next), Description::new("move")));
    let target = world.folder.join("project").join(path.trim_start_matches('/'));
    current.files[0].bytes.push(42);
    current.files[1].bytes = vec![4, 5, 6];
    let external = current.to_bytes().unwrap();
    fs::write(&target, &external).unwrap();
    let report = save_maps(&world.cx(), None).unwrap();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(world.bytes(&path), external);
    current.files[0].bytes.pop();
    fs::write(&target, current.to_bytes().unwrap()).unwrap();
    world.save();
    let written = Bnd3::from_bytes(&world.bytes(&path)).unwrap();
    assert_eq!(Nvm::from_bytes(&written.files[0].bytes).unwrap().vertices, [Vector3::UNIT_X, Vector3::UNIT_Y]);
    assert_eq!(written.files[1].bytes, [4, 5, 6]);
}

#[test]
fn undo_after_a_failed_graph_save_restores_the_binder_and_backs_up_the_new_companion() {
    let profile = Profile::Ds1;
    let path = profile.binder_path(MAP);
    let original = binder(profile).to_bytes().unwrap();
    let world = World::new(ProjectType::DS1, &[MAP], vec![(path.clone(), original.clone())]);
    let snapshot = capture(&world);
    let Data::Nvm(mut next) = snapshot.placed() else { panic!() };
    next.files["n0000B0A10"].vertices.push(Vector3::UNIT_Y);
    next.mcp = Some(Mcp::default());
    next.mcg = Some(Mcg::default());
    world.edit(|p| {
        p.parts.get::<ProjectModel>()?.files.before_write(|files| {
            if files[0].0.has_extension(".mcg") {
                return Err(AppError::conflict("The second graph changed"));
            }
            Ok(())
        });
        snapshot.replace(p, Data::Nvm(next), Description::new("create graphs"))
    });
    let report = save_maps(&world.cx(), None).unwrap();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    let graph = |name: String| world.folder.join("project").join(name.trim_start_matches('/'));
    assert_ne!(world.bytes(&path), original);
    assert!(graph(profile.mcp_path(MAP)).is_file());
    assert!(!graph(profile.mcg_path(MAP)).exists());
    world.undo();
    world.save();
    assert_eq!(world.bytes(&path), original);
    assert!(!graph(profile.mcp_path(MAP)).exists());
    assert!(!graph(profile.mcg_path(MAP)).exists());
}

#[test]
fn changing_either_new_graph_file_blocks_both_removals_and_binder_changes() {
    let profile = Profile::Ds1;
    let binder = profile.binder_path(MAP);
    let world = World::new(ProjectType::DS1, &[MAP], vec![(binder.clone(), self::binder(profile).to_bytes().unwrap())]);
    let snapshot = capture(&world);
    let Data::Nvm(mut next) = snapshot.placed() else { panic!() };
    next.files["n0000B0A10"].vertices.push(Vector3::UNIT_Y);
    next.mcp = Some(Mcp::default());
    next.mcg = Some(Mcg::default());
    world.edit(|p| snapshot.replace(p, Data::Nvm(next), Description::new("create graphs")));
    world.save();
    let written = world.bytes(&binder);
    let mcp = profile.mcp_path(MAP);
    let mcg = profile.mcg_path(MAP);
    let pair = (world.bytes(&mcp), world.bytes(&mcg));
    world.undo();
    for path in [&mcp, &mcg] {
        world.outside_change_conflicts(path);
        assert_eq!((world.bytes(&mcp), world.bytes(&mcg)), pair);
        assert_eq!(world.bytes(&binder), written);
    }
    world.save();
    for path in [&mcp, &mcg] {
        assert!(!world.folder.join("project").join(path.trim_start_matches('/')).exists())
    }
}

#[test]
fn demons_souls_updates_loose_copies_and_creates_one_for_an_added_file() {
    let profile = Profile::Des;
    let binder = binder(profile);
    let path = profile.binder_path(MAP);
    let loose = profile.loose_path(MAP, "n0000B0A10");
    let world = World::new(
        ProjectType::DES,
        &[MAP],
        vec![(path.clone(), binder.to_bytes().unwrap()), (loose.clone(), binder.files[0].bytes.clone())],
    );
    let snapshot = capture(&world);
    let Data::Nvm(mut next) = snapshot.placed() else { panic!() };
    let extra = "n0001B0A10";
    next.files["n0000B0A10"].vertices.push(Vector3::UNIT_Y);
    next.files.insert(extra.into(), Nvm { big_endian: true, ..Default::default() });
    world.edit(|p| snapshot.replace(p, Data::Nvm(next), Description::new("add and move")));
    world.outside_change_conflicts(&loose);
    assert_eq!(world.bytes(&path), binder.to_bytes().unwrap());
    let extra_path = profile.loose_path(MAP, extra);
    let target = world.folder.join("project").join(extra_path.trim_start_matches('/'));
    fs::write(&target, b"other writer").unwrap();
    let report = save_maps(&world.cx(), None).unwrap();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(world.bytes(&extra_path), b"other writer");
    assert_eq!(world.bytes(&path), binder.to_bytes().unwrap());
    fs::rename(&target, target.with_extension("other")).unwrap();
    world.save();
    let written = Bnd3::from_bytes(&world.bytes(&path)).unwrap();
    assert_eq!(written.files[0].bytes, world.bytes(&loose));
    assert_eq!(written.files[1].bytes, world.bytes(&profile.loose_path(MAP, extra)));
    assert_eq!(written.files[2].bytes, binder.files[1].bytes);
    assert_eq!(written.files[2].name, binder.files[1].name);
    assert!(Nvm::from_bytes(&written.files[0].bytes).unwrap().big_endian);
}

#[test]
fn ds2_scholar_joins_ngp_to_msb_with_map_offset_and_keeps_vanilla_separate() {
    let mut msb = MapFile::new(ProjectType::DS2S).unwrap();
    let translation = Vector3::new(50., 0., 75.);
    insert(msb.events_mut(), "MapOffset", &[("Name", "offset".into()), ("Translation", translation.into())]);
    insert(msb.parts_mut(), "Navmesh", &[("Name", "mesh".into()), ("ModelName", "n10_0000_0000".into())]);
    msb.rebuild_models(MAP);
    let path = format!("map/{MAP}/{MAP}.ngp");
    let original = Ngp::default();
    let world = World::new(
        ProjectType::DS2S,
        &[MAP],
        vec![(format!("map/{MAP}/{MAP}.msb"), msb.to_bytes().unwrap()), (path.clone(), original.to_bytes().unwrap())],
    );
    let snapshot = capture(&world);
    let Data::Ngp(mut next) = snapshot.placed() else { panic!() };
    assert_eq!(next.parts[0].name, "mesh");
    assert_eq!(next.world.translation(), translation);
    next.ngp.map_id = 0x02ff_ffff;
    assert_eq!(next.profile, NgpVersion::Scholar);
    world.edit(|p| snapshot.replace(p, Data::Ngp(next), Description::new("NGP ID")));
    world.outside_change_conflicts(&path);
    world.save();
    let changed = Ngp::from_bytes(&world.bytes(&path)).unwrap();
    assert_eq!(changed.map_id, 0x02ff_ffff);
    let Some(Data::Ngp(vanilla)) = legacy::vanilla(&world.cx(), MAP).unwrap() else { panic!() };
    assert_eq!(vanilla.ngp, original);
    assert_eq!(vanilla.world.translation(), translation);
    world.undo();
    world.save();
    assert_eq!(Ngp::from_bytes(&world.bytes(&path)).unwrap(), original);
}
