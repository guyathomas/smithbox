use super::*;
use base64::prelude::{Engine, BASE64_STANDARD};
use ed_map::{
    companion::navigation::{self, Snapshot},
    havok_banks::nav_mesh_files,
};
use sb_havok::value::Record;
use sb_io::SoulsFile;
use sb_nav::{Nva, Nvc};
use sb_navmesh::nav_model::{nvc_path, NvcFile};

fn setup() -> (World, DocId) {
    let fixture: serde_json::Value = serde_json::from_str(include_str!("../fixtures/havok_banks/er.json")).unwrap();
    let folder = format!("map/m10/{MAP}/{MAP}");
    let binder = format!("{folder}.nvmhktbnd.dcx");
    let bytes = BASE64_STANDARD.decode(fixture["Files"][format!("game/{binder}")].as_str().unwrap()).unwrap();
    let nva = include_bytes!("../../../sb-nav/tests/fixtures/nva/EldenRing_3.bin");
    let world = World::new(ProjectType::ER, &[MAP], vec![(binder, bytes), (format!("{folder}.nva.dcx"), nva.to_vec())]);
    let map = world.map(MAP, |_, m| m.id());
    (world, map)
}

#[test]
fn navmesh_child_ids_follow_name_ids_through_nested_insertions_and_undo() {
    let (world, map) = setup();
    let before = Snapshot::read(&world.cx(), map).unwrap().unwrap();
    let original = before.data();
    assert_eq!(original.files.len(), 3);
    assert!(original.files.values().all(|f| f.binder_id.is_some()));
    let children = world.edit(|p| nav_mesh_files(p, map));
    let mut next = original.clone();
    let entries = &mut next.nva.navmeshes.as_mut().unwrap().entries;
    let mut new = entries[0].clone();
    new.name_id = 5_000_000;
    new.model_id = 50;
    entries.insert(0, new);
    let expected = next.nva.clone();
    let changed = world.edit(|p| before.replace(p, next, Description::new("add a model")));
    assert_eq!(changed.docs.len(), 1);
    let added = world.edit(|p| nav_mesh_files(p, map));
    assert_eq!(&added[1..], &children);
    assert!(!world.edit(|p| Ok(before.matches(p))));
    world.save();
    let path = format!("map/m10/{MAP}/{MAP}.nva.dcx");
    let saved = Nva::from_bytes(&world.bytes(&path)).unwrap();
    assert_eq!(saved.navmeshes, expected.navmeshes);
    let vanilla = navigation::vanilla(&world.cx(), MAP).unwrap().unwrap();
    assert_eq!(vanilla.nva, original.nva);
    world.undo();
    assert_eq!(world.edit(|p| nav_mesh_files(p, map)), children);
    assert!(world.edit(|p| p.redo(history(0))).is_some());
    assert_eq!(world.edit(|p| nav_mesh_files(p, map)), added);
}

#[test]
fn removing_and_readding_navigation_retains_child_ids_across_repeated_undo_redo() {
    let (world, map) = setup();
    let read = || Snapshot::read(&world.cx(), map).unwrap().unwrap();
    let children = || world.edit(|p| nav_mesh_files(p, map)).into_iter().map(|(id, _)| id).collect::<Vec<_>>();
    let before = read();
    let original = before.data();
    let first = children();
    let no_change = world.edit(|p| before.replace(p, original.clone(), Description::new("unchanged")));
    assert!(no_change.docs.is_empty());
    let mut fewer = original.clone();
    fewer.nva.navmeshes.as_mut().unwrap().entries.pop().unwrap();
    fewer.files.shift_remove_index(0).unwrap();
    world.edit(|p| before.replace(p, fewer.clone(), Description::new("remove")));
    let remaining = children();
    assert_eq!(remaining.len() + 1, first.len());
    assert!(remaining.iter().all(|id| first.contains(id)));

    // Two copies with the same name ID must not alias a child.
    let after = read();
    let mut more = after.data().clone();
    let entries = &mut more.nva.navmeshes.as_mut().unwrap().entries;
    let added = entries.len();
    entries.extend_from_within(..);
    let other = "m10_01_00_00";
    for name in [format!("{MAP}_{other}"), format!("{other}_{MAP}")] {
        more.nvcs.push(NvcFile { name, nvc: Nvc::default() });
    }
    world.edit(|p| after.replace(p, more.clone(), Description::new("add")));
    let last = children();
    assert_eq!(last.len(), remaining.len() + added);
    assert_eq!(last.iter().collect::<std::collections::HashSet<_>>().len(), last.len());
    let check = |expected: &sb_navmesh::nav_model::NavigationMap, ids: &[u32]| {
        let now = read();
        let current = now.data();
        assert_eq!(current.nva, expected.nva);
        assert_eq!(current.nvcs, expected.nvcs);
        assert!(current.files.keys().eq(expected.files.keys()));
        assert_eq!(children(), ids);
    };
    for _ in 0..2 {
        world.undo();
        check(&fewer, &remaining);
        world.undo();
        check(original, &first);
        assert!(world.edit(|p| p.redo(history(0))).is_some());
        check(&fewer, &remaining);
        assert!(world.edit(|p| p.redo(history(0))).is_some());
        check(&more, &last);
    }
}

#[test]
fn an_invalid_connection_rolls_back_havok_and_a_good_edit_is_one_step() {
    let (world, map) = setup();
    let before = Snapshot::read(&world.cx(), map).unwrap().unwrap();
    let original = before.data();
    let name = original.files.keys().next().unwrap();
    let mut next = original.clone();
    let mut document = (*next.files[name].document).clone();
    let root = document.root;
    let variants = document.objects.get_mut(root).unwrap().list_mut::<Record>("namedVariants").unwrap();
    variants[0].set("name", "changed").unwrap();
    next.files[name].document = Arc::new(document);
    next.nva.navmeshes.as_mut().unwrap().entries[0].model_id = 200;
    next.nvcs.push(NvcFile { name: "invalid".into(), nvc: Nvc::default() });
    world.edit(|p| {
        assert!(before.replace(p, next.clone(), Description::new("invalid connection")).is_err());
        Ok(())
    });
    let after = Snapshot::read(&world.cx(), map).unwrap().unwrap();
    assert!(Arc::ptr_eq(&after.data().files[name].document, &original.files[name].document));
    assert_eq!(after.data().nva, original.nva);
    let link = format!("{MAP}_m10_01_00_00");
    next.nvcs[0].name = link.clone();
    let changed = world.edit(|p| after.replace(p, next.clone(), Description::new("edit")));
    assert_eq!(changed.docs.len(), 3);
    let updated = Snapshot::read(&world.cx(), map).unwrap().unwrap();
    assert!(Arc::ptr_eq(&updated.data().files[name].document, &next.files[name].document));
    assert_eq!(updated.data().nva, next.nva);
    assert_eq!(updated.data().nvcs, next.nvcs);
    world.undo();
    let undone = Snapshot::read(&world.cx(), map).unwrap().unwrap();
    assert!(Arc::ptr_eq(&undone.data().files[name].document, &original.files[name].document));
    assert_eq!(undone.data().nva, original.nva);
    assert_eq!(undone.data().nvcs, original.nvcs);
    world.save();
    assert!(!world.folder.join("project").join(nvc_path(&link).trim_start_matches('/')).exists());
}
