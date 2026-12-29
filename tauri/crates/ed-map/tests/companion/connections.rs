use super::*;
use ed_map::companion::nvc;
use sb_containers::{read_file, write_file, DcxType};
use sb_nav::Nvc;
use sb_navmesh::nav_model::{nvc_path, NvcFile};
use sb_settings::ParamSaveCompressionType;

const A: &str = "m60_33_41_00";
const B: &str = "m60_33_42_00";

fn connection() -> NvcFile {
    NvcFile { name: format!("{A}_{B}"), nvc: Nvc { map_uid: 9, opposite_map_uid: 42, ..Default::default() } }
}

fn doc(world: &World, name: &str) -> DocId {
    world.map(name, |_, m| {
        let mut docs = m.files().iter().filter(|f| f.kind == FileKind::NVC);
        let doc = docs.next().unwrap().doc;
        assert!(docs.next().is_none());
        doc
    })
}

fn held(world: &World, name: &str) -> Arc<NvcFile> {
    world.map(name, |p, m| nvc::current(p, m.id()).unwrap()[0].clone())
}

fn replace(world: &World, name: &str, file: NvcFile) {
    let map = world.map(name, |_, m| m.id());
    assert!(world.edit(|p| nvc::replace(p, map, file, Description::new("stitch"))).is_some());
}

#[test]
fn both_tiles_share_a_document_and_the_same_edited_value_across_reload() {
    let file = connection();
    let path = nvc_path(&file.name);
    let original = write_file(&file.nvc, DcxType::DcxDflt10000_44_9).unwrap();
    let world = World::new(ProjectType::ER, &[A, B], vec![(path.clone(), original.clone())]);
    let document = doc(&world, A);
    assert_eq!(document, doc(&world, B));
    assert!(Arc::ptr_eq(&held(&world, A), &held(&world, B)));
    let mut changed = file.clone();
    changed.nvc.opposite_map_uid = 22;
    replace(&world, A, changed.clone());
    assert_eq!(*held(&world, B), changed);
    let report = save_maps(&world.cx(), None).unwrap();
    assert_eq!(report.saved.iter().filter(|s| s.contains(".nvc")).count(), 1, "{report:?}");
    assert_eq!(read_file::<Nvc>(&world.bytes(&path)).unwrap().0, changed.nvc);
    world.undo();
    world.outside_change_conflicts(&path);
    let report = save_maps(&world.cx(), Some(&[B.to_owned()])).unwrap();
    assert!(report.failed.is_empty());
    assert_eq!(world.bytes(&path), original);
    assert_eq!(unload_maps(&world.cx(), &[A.to_owned()], Some(UnsavedAnswer::Discard)).unwrap(), Unloaded::Done);
    assert_eq!(held(&world, B).as_ref(), &file);
    replace(&world, B, changed.clone());
    world.open(A);
    assert_eq!(doc(&world, A), document);
    assert_eq!(held(&world, A).as_ref(), &changed);
}

#[test]
fn an_unsaved_connection_stays_with_the_remaining_tile_until_its_last_owner_closes() {
    // NavigationBank.OnUnloadMap keeps edited files while another loaded map still uses them.
    let file = connection();
    let path = nvc_path(&file.name);
    let original = write_file(&file.nvc, DcxType::DcxDflt10000_44_9).unwrap();
    let world = World::new(ProjectType::ER, &[A, B], vec![(path.clone(), original.clone())]);
    let close = |name: &str| {
        let result = unload_maps(&world.cx(), &[name.to_owned()], Some(UnsavedAnswer::Discard)).unwrap();
        assert_eq!(result, Unloaded::Done);
    };
    close(B);
    let mut changed = file.clone();
    changed.nvc.map_uid = 77;
    replace(&world, A, changed.clone());
    let shared = doc(&world, A);
    world.open(B);
    assert_eq!(doc(&world, B), shared);
    assert_eq!(held(&world, B).as_ref(), &changed);
    close(A);
    assert_eq!(held(&world, B).as_ref(), &changed);
    assert!(world.map(B, |p, _| p.documents().is_unsaved(shared)));
    world.undo();
    assert_eq!(held(&world, B).as_ref(), &file);
    assert!(!world.map(B, |p, _| p.documents().is_unsaved(shared)));
    assert!(world.edit(|p| p.redo(history(0))).is_some());
    world.save();
    let saved = world.bytes(&path);
    assert_ne!(saved, original);
    assert_eq!(read_file::<Nvc>(&saved).unwrap().0, changed.nvc);
    replace(&world, B, file);
    close(B);
    world.open(A);
    assert_eq!(held(&world, A).as_ref(), &changed);
    assert_eq!(world.bytes(&path), saved);
}

#[test]
fn a_new_connection_is_undoable_and_rediscovered_after_both_tiles_close() {
    let world = World::new(ProjectType::ER, &[A, B], vec![]);
    world.host.shared.update::<Settings, _>(|s| {
        s.param_editor.ParamEditor_CompressionOverride = ParamSaveCompressionType::DCX_DFLT_11000_44_9
    });
    let file = connection();
    let path = nvc_path(&file.name);
    let map = world.map(A, |_, m| m.id());
    world.edit(|p| {
        let mut wrong = file.clone();
        wrong.name = format!("{A}_../../invalid");
        assert!(nvc::replace(p, map, wrong, Description::new("bad")).is_err());
        assert!(nvc::current(p, map)?.is_empty());
        Ok(())
    });
    replace(&world, A, file.clone());
    assert_eq!(doc(&world, A), doc(&world, B));
    world.undo();
    assert!(world.edit(|p| nvc::current(p, map)).is_empty());
    assert!(world.edit(|p| p.redo(history(0))).is_some());
    world.save();
    assert_eq!(read_file::<Nvc>(&world.bytes(&path)).unwrap().0, file.nvc);
    world.undo();
    world.outside_change_conflicts(&path);
    let shared = doc(&world, B);
    assert!(world.map(B, |p, _| p.documents().is_unsaved(shared)));
    world.save();
    assert!(!world.folder.join("project").join(path.trim_start_matches('/')).exists());
    assert!(world.edit(|p| p.redo(history(0))).is_some());
    world.save();
    unload_all(&world.cx(), 0, Some(UnsavedAnswer::Discard)).unwrap();
    world.open(B);
    world.open(A);
    assert_eq!(doc(&world, A), doc(&world, B));
    assert_eq!(held(&world, A).as_ref(), &file);
}

#[test]
fn damaged_optional_files_are_not_treated_as_missing_or_overwritten() {
    let file = connection();
    let link = nvc_path(&file.name);
    let regions = format!("map/m60/{A}/{A}.mfr.dcx");
    let world =
        World::new(ProjectType::ER, &[A], vec![(link.clone(), vec![1, 2, 3]), (regions.clone(), vec![4, 5, 6])]);
    let map = world.map(A, |_, m| m.id());
    world.edit(|p| {
        assert!(nvc::replace(p, map, file, Description::new("stitch")).is_err());
        assert!(ed_map::companion::mfr::replace(p, map, Default::default(), Description::new("region")).is_err());
        Ok(())
    });
    world.save();
    assert_eq!(world.bytes(&link), [1, 2, 3]);
    assert_eq!(world.bytes(&regions), [4, 5, 6]);
}
