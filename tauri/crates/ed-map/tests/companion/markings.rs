use super::*;
use ed_map::companion::{
    mfr,
    sekiro::{self, Marks},
};
use sb_containers::{read_file, write_file, BinderFile, Bnd4, Bxf4, DcxType};
use sb_io::{SoulsFile, Vector3};
use sb_mapfiles::{edge::EdgeEntry, mfr::Entry, wall::CellType, Edge, Mfr, NoJumpWall, Wall};
use sb_settings::ParamSaveCompressionType;
use std::collections::HashMap;

fn setup(game: ProjectType, files: Vec<(String, Vec<u8>)>) -> (World, DocId) {
    let world = World::new(game, &[MAP], files);
    world.host.shared.update::<Settings, _>(|s| {
        s.param_editor.ParamEditor_CompressionOverride = ParamSaveCompressionType::DCX_DFLT_11000_44_9
    });
    let map = world.map(MAP, |_, m| m.id());
    (world, map)
}

#[test]
fn moves_forbidden_regions_into_their_cells_then_restores_the_exact_original_stream() {
    let path = format!("map/m10/{MAP}/{MAP}.mfr.dcx");
    let mut file = Mfr { entries: vec![Entry::default()], ..Default::default() };
    file.update_cells();
    let bytes = write_file(&file, DcxType::DcxDflt10000_44_9).unwrap();
    let wall_path = format!("map/m10/{MAP}/{MAP}.mpw.dcx");
    let wall = include_bytes!("../../../sb-mapfiles/tests/fixtures/mpw/full.bin");
    let wall_bytes = sb_containers::compress(wall, DcxType::DcxDflt10000_44_9).unwrap();
    let files = vec![(path.clone(), bytes.clone()), (wall_path.clone(), wall_bytes.clone())];
    let (world, map) = setup(ProjectType::ER, files);
    assert!(world.map(MAP, |_, m| m.files().iter().any(|f| f.kind == FileKind::MPW)));
    world.edit(|p| {
        assert_eq!(mfr::get(p, map)?.as_deref(), Some(&file));
        assert!(mfr::replace(p, map, file.clone(), Description::new("no change"))?.is_none());
        file.entries[0].center = Vector3::new(14., 23., 58.);
        assert!(mfr::replace(p, map, file.clone(), Description::new("move"))?.is_some());
        assert!(mfr::modified(p, map)?);
        Ok(())
    });
    world.undo();
    assert!(!world.map(MAP, |p, _| mfr::modified(p, map).unwrap()));
    assert!(world.edit(|p| p.redo(history(0))).is_some());
    world.save();
    assert_eq!(world.bytes(&wall_path), wall_bytes);
    let previous = file.entries[0].cell;
    file.update_cells();
    assert_ne!(previous, file.entries[0].cell);
    assert_eq!(read_file::<Mfr>(&world.bytes(&path)).unwrap(), (file, DcxType::DcxDflt11000_44_9));
    world.undo();
    world.outside_change_conflicts(&path);
    world.save();
    assert_eq!(world.bytes(&path), bytes);
    assert_eq!(world.bytes(&wall_path), wall_bytes);
    assert!(!world.map(MAP, |p, _| mfr::modified(p, map).unwrap()));
}

#[test]
fn a_new_forbidden_region_file_is_create_only_even_after_the_file_check() {
    let path = format!("map/m10/{MAP}/{MAP}.mfr.dcx");
    let (world, map) = setup(ProjectType::ER, vec![]);
    let file = Mfr { entries: vec![Entry::default()], ..Default::default() };
    world.edit(|p| mfr::replace(p, map, file, Description::new("create")));
    let target = world.folder.join("project").join(&path);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    world.edit(|p| {
        p.parts.get::<ProjectModel>()?.files.before_write(move |files| {
            if files[0].0.has_extension(".mfr.dcx") {
                fs::write(&target, b"other writer").unwrap();
            }
            Ok(())
        });
        Ok(())
    });
    let report = save_maps(&world.cx(), None).unwrap();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(world.bytes(&path), b"other writer");
}

#[test]
fn missing_forbidden_regions_can_be_created_undone_after_saving_and_redone() {
    let path = format!("map/m10/{MAP}/{MAP}.mfr.dcx");
    let (world, map) = setup(ProjectType::ER, vec![]);
    let file = Mfr { entries: vec![Entry::default()], ..Default::default() };
    world.edit(|p| mfr::replace(p, map, file, Description::new("create")));
    world.save();
    let bytes = world.bytes(&path);
    world.undo();
    world.outside_change_conflicts(&path);
    world.save();
    assert!(!world.folder.join("project").join(&path).exists());
    assert!(world.edit(|p| p.redo(history(0))).is_some());
    world.save();
    assert_eq!(world.bytes(&path), bytes);
}

fn pair(kind: &str, binder: Bxf4) -> Vec<(String, Vec<u8>)> {
    let (head, data) = binder.write().unwrap();
    let path = format!("map/{MAP}/{MAP}.{kind}");
    vec![(format!("{path}bhd"), head), (format!("{path}bdt"), data)]
}

fn read(world: &World, kind: &str) -> Bxf4 {
    let path = format!("map/{MAP}/{MAP}.{kind}");
    Bxf4::read(&world.bytes(&format!("{path}bhd")), &world.bytes(&format!("{path}bdt"))).unwrap()
}

fn file(id: i32, name: &str, bytes: Vec<u8>) -> BinderFile {
    BinderFile::new(Default::default(), id, Some(name.to_owned()), bytes)
}

const MODEL: &str = "h000500";

#[test]
fn both_members_of_a_new_edge_archive_are_checked_before_undo() {
    let (world, map) = setup(ProjectType::SDT, vec![]);
    let edge = Edge { id: 5, edges: vec![EdgeEntry::default()] };
    world.edit(|p| sekiro::replace_edge(p, map, MODEL, Some(edge), Description::new("create")));
    world.save();
    let header = format!("map/{MAP}/{MAP}.edgebhd");
    let data = format!("map/{MAP}/{MAP}.edgebdt");
    let pair = (world.bytes(&header), world.bytes(&data));
    world.undo();
    for path in [&header, &data] {
        world.outside_change_conflicts(path);
        assert_eq!((world.bytes(&header), world.bytes(&data)), pair);
    }
    world.save();
    assert!(read(&world, "edge").files.is_empty());
}

#[test]
fn a_new_edge_archive_cannot_replace_a_data_file_that_arrives_during_the_check() {
    let (world, map) = setup(ProjectType::SDT, vec![]);
    let edge = Edge { id: 5, edges: vec![EdgeEntry::default()] };
    world.edit(|p| sekiro::replace_edge(p, map, MODEL, Some(edge), Description::new("create")));
    let header = format!("map/{MAP}/{MAP}.edgebhd");
    let data = format!("map/{MAP}/{MAP}.edgebdt");
    let target = world.folder.join("project").join(&data);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    world.edit(|p| {
        p.parts.get::<ProjectModel>()?.files.before_write(move |files| {
            if files.iter().any(|(path, _)| path.has_extension(".edgebdt")) {
                fs::write(&target, b"external").unwrap();
            }
            Ok(())
        });
        Ok(())
    });
    let report = save_maps(&world.cx(), None).unwrap();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert!(!world.folder.join("project").join(&header).exists());
    assert_eq!(world.bytes(&data), b"external");
}

#[test]
fn collision_edge_deletion_new_id_and_object_edge_lookup() {
    let edge = Edge { id: 5, edges: vec![EdgeEntry::default()] };
    let mut binder = Bxf4::default();
    let original = write_file(&edge, DcxType::DcxDflt10000_44_9).unwrap();
    binder.files.push(file(0, &format!("edges/{MAP}_000500.edge.dcx"), original.clone()));
    binder.files.push(file(17, "other", vec![1, 2]));
    let mut files = pair("edge", binder);
    let mut object = Bnd4::default();
    object.files.push(file(1, "o001000.edge", edge.to_bytes().unwrap()));
    files.push(("obj/o001000.objbnd.dcx".into(), object.to_bytes().unwrap()));
    let (world, map) = setup(ProjectType::SDT, files);
    assert_eq!(sekiro::object_edge(&world.cx(), "o001000").unwrap().as_deref(), Some(&edge));
    world.edit(|p| {
        assert_eq!(sekiro::edge(p, map, MODEL)?.as_deref(), Some(&edge));
        assert!(sekiro::replace_edge(p, map, MODEL, Some(edge.clone()), Description::new("no change"))?.is_none());
        assert!(sekiro::replace_edge(p, map, MODEL, None, Description::new("drop"))?.is_some());
        assert!(sekiro::edge_modified(p, map, MODEL)?);
        Ok(())
    });
    world.save();
    assert_eq!(read(&world, "edge").files.len(), 1);
    world.undo();
    world.save();
    let binder = read(&world, "edge");
    assert_eq!(binder.files[1].name, Some(format!("edges/{MAP}_000500.edge.dcx")));
    assert_eq!(binder.files[1].id, 18);
    assert_eq!(binder.files[1].bytes, original);
    assert_eq!(binder.files[0].bytes, [1, 2]);
}

#[test]
fn wall_and_no_jump_follow_rebuilt_shape_keys_and_undo_together() {
    let (world, map) = setup(ProjectType::SDT, vec![]);
    let mut marks = Marks::default();
    for key in [11, 3, 6] {
        marks.set_triangle(key, Some(sekiro::triangle(MODEL, key, CellType::Wall).unwrap()));
        marks.set_no_jump(key, true);
    }
    assert_eq!(marks.no_jump, [3, 6, 11]);
    world.edit(|p| marks.clone().replace(p, map, MODEL, Description::new("mark")));
    world.save();
    let binder = read(&world, "wall");
    assert!(!binder.unicode);
    assert_eq!(binder.version, "07D7R6");
    assert_eq!(binder.files.len(), 2);
    let wall = read_file::<Wall>(&binder.files[0].bytes).unwrap().0;
    assert_eq!(wall.id, 500);
    assert_eq!(wall.triangles, marks.triangles);
    assert_eq!(read_file::<NoJumpWall>(&binder.files[1].bytes).unwrap().0.shape_keys, marks.no_jump);
    let mut moved = marks.remap(&HashMap::from([(11, 4), (3, 9)]));
    assert_eq!(moved.no_jump, [4, 9]);
    assert_eq!(moved.triangles[0].shape_key, 4);
    moved.no_jump.clear();
    world.edit(|p| moved.replace(p, map, MODEL, Description::new("remap")));
    world.save();
    let updated = read(&world, "wall");
    assert_eq!(updated.files.len(), 1);
    let wall = read_file::<Wall>(&updated.files[0].bytes).unwrap().0;
    assert_eq!(wall.triangles.len(), 2);
    world.undo();
    world.save();
    assert_eq!(world.edit(|p| Marks::get(p, map, MODEL)), marks);
    assert_eq!(read(&world, "wall").files.len(), 2);
}

#[test]
fn bad_edges_cannot_be_overwritten_as_empty_files() {
    let mut binder = Bxf4::default();
    binder.files.push(file(0, &format!("{MAP}_000500.edge.dcx"), vec![1, 2, 3]));
    let damaged = pair("edge", binder);
    let (world, map) = setup(ProjectType::SDT, damaged.clone());
    world.edit(|p| {
        assert!(sekiro::replace_edge(p, map, MODEL, Some(Edge::default()), Description::new("replace")).is_err());
        Ok(())
    });
    world.save();
    for (path, bytes) in damaged {
        assert_eq!(world.bytes(&path), bytes);
    }
}
