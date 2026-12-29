//! Views, what they keep, and what happens to a model when it is loaded, saved, reverted and closed. That files are read and
//! written as by the C# is in `model_core_bank.rs` and `model_core_files.rs`.

mod world;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

use ed_model::model_core::*;
use ed_model::model_edits::{DeleteObjects, DuplicateObjects, EditFields, FieldEdit};
use sb_assets::flver::flver2::Flver2;
use sb_containers::binder::{Bnd4, FileFlags};
use sb_containers::BinderFile;
use sb_contract::event::ViewChange;
use sb_contract::list::SelectMode;
use sb_contract::*;
use sb_edit::Edit;
use sb_io::{SoulsFile, Vector3};
use sb_mapfiles::clm2::Clm2;
use sb_mapfiles::edge::{Edge, EdgeEntry};
use world::*;

/// Gives the first material another name.
fn rename(world: &World, view: u32, name: &str) {
    try_rename(world, view, shown(world, view).unwrap(), name).unwrap();
}

fn try_rename(world: &World, view: u32, model: DocId, name: &str) -> Result<Changes> {
    world.try_edit(|project| {
        let material = bank(project).open(model)?.objects(ObjectKind::Material)[0];
        let edit = FieldEdit::set_field(material, "Name", name.to_owned());
        let edit = EditFields::new(project, model, vec![edit])?.unwrap();
        project.execute(history(view), Box::new(edit))
    })
}

fn shown(world: &World, view: u32) -> Option<DocId> {
    world.view(view, |view| view.model())
}

fn material(world: &World, view: u32) -> String {
    let model = shown(world, view).unwrap();
    world.doc(model, |doc| doc.flver().materials[0].name.clone())
}

fn is_open(world: &World, model: DocId) -> bool {
    world.read(|project| bank(project).doc(model).is_some() && project.documents().is_open(model))
}

fn undo(world: &World, view: u32) -> bool {
    world.edit(|project| project.undo(history(view))).is_some()
}

/// The names of the models that a view keeps.
fn kept(world: &World, view: u32) -> Vec<String> {
    world.read(|project| {
        let view = project.parts.get::<ModelViews>().unwrap().get(view).unwrap();
        view.parked().iter().map(|parked| bank(project).doc(parked.model).unwrap().name.clone()).collect()
    })
}

/// Saves, and gives the files that were written.
fn written(world: &World, scope: SaveScope) -> Vec<String> {
    let report = world.save(scope);
    assert!(report.failed.is_empty(), "{report:?}");
    report.saved
}

/// A file of the project, if it was saved.
fn saved(world: &World, name: &str) -> Option<Vec<(String, Flver2)>> {
    let data = std::fs::read(world.folder.join(format!("project/chr/{name}.chrbnd.dcx"))).ok()?;
    let files = Bnd4::from_bytes(&data).unwrap().files.into_iter();
    Some(files.map(|file| (file.name.unwrap(), Flver2::from_bytes(&file.bytes).unwrap())).collect())
}

#[test]
fn files_are_in_the_first_list_that_has_them() {
    let world = World::characters();
    let lists = |name: &str| {
        let has = |list: &ModelList| world.read(|project| bank(project).list(*list).any(|file| file.name == name));
        ModelList::ALL.into_iter().filter(has).collect::<Vec<_>>()
    };
    // Those that the game has, wherever they are
    assert_eq!(lists("c1000"), [ModelList::Characters]);
    assert_eq!(lists("c1010"), [ModelList::Characters]);
    assert_eq!(lists("c1002"), []);
    let file = world.file("c1000");
    assert_eq!(models_in(&world.cx(), file).unwrap(), ["c1000"]);
    assert_eq!(models_in(&world.cx(), 9999).unwrap_err().code, ErrorCode::NotFound);
    assert!(world.read(|project| bank(project).docs().next().is_none()));
}

#[test]
fn a_model_is_as_in_its_file() {
    let (world, model) = World::with_model();
    world.doc(model, |doc| {
        assert_eq!(**doc.flver(), Flver2::from_bytes(&world::model().to_bytes().unwrap()).unwrap());
        assert_eq!((&*doc.name, doc.objects(ObjectKind::Mesh).len()), ("c1000", 2));
        let all: Vec<_> = doc.all_objects().collect();
        assert_eq!(all.len(), 2 + 7 + 3 + 2 + 1);
        for object in all {
            let (kind, index) = doc.place(object).unwrap();
            assert_eq!(doc.objects(kind)[index], object);
            assert!(doc.object(object).is_some(), "{kind:?}");
        }
        let [first, second] = doc.objects(ObjectKind::Mesh) else { panic!() };
        assert_eq!((doc.mesh_source(*first), doc.mesh_source(*second)), (Some(0), Some(1)));

        let nodes = doc.objects(ObjectKind::Node);
        let dummies = doc.objects(ObjectKind::Dummy);
        let tree = Tree::of(doc);
        let of = |kind| doc.objects(kind).to_vec();
        let rest = [of(ObjectKind::Mesh), of(ObjectKind::Skeletons)].concat();
        assert_eq!(tree.roots, [of(ObjectKind::Material), vec![nodes[0], nodes[6]], rest].concat());
        assert_eq!(tree.children(nodes[0]), [nodes[1], nodes[4], dummies[0], dummies[1]]);
        assert_eq!(tree.children(nodes[1]), [nodes[2], nodes[5]]);
        assert_eq!(tree.path(dummies[2]), [nodes[0], nodes[1], nodes[2], dummies[2]]);
        assert_eq!(parent(doc, nodes[3]), Some(nodes[2]));
        assert_eq!(parent(doc, nodes[0]), None);
    });
    assert!(!world.is_unsaved(model));
    // Loaded again, it is read from its file again
    let again = world.show(0, "c1000").unwrap().unwrap();
    assert!(is_open(&world, again) && !is_open(&world, model));
    // One that the game is known to have, but not here
    let missing = world.show(0, "c1030").unwrap_err();
    assert_ne!(missing.code, ErrorCode::Internal);
    // The view is empty then, and not stuck
    assert!(world.view(0, |view| view.model().is_none() && view.loading().is_none()));
    assert!(!is_open(&world, again));
}

#[test]
fn a_bone_that_is_under_itself_is_at_the_top_of_the_tree() {
    let mut circle = model();
    circle.nodes[1].parent_index = 3;
    circle.nodes[6].parent_index = 99;
    circle.dummies[1].parent_bone_index = -1;
    let world = World::new(&[("chr/c1000.chrbnd.dcx", binder(&[("c1000", circle)]))]);
    let model = world.show(0, "c1000").unwrap().unwrap();
    world.doc(model, |doc| {
        let nodes = doc.objects(ObjectKind::Node);
        let tree = Tree::of(doc);
        let loose = doc.objects(ObjectKind::Dummy)[1];
        let is_placed = |object: &u32| nodes.contains(object) || doc.index(ObjectKind::Dummy, *object).is_some();
        let roots: Vec<_> = tree.roots.iter().copied().filter(is_placed).collect();
        assert_eq!(roots, [nodes[0], nodes[1], nodes[6], loose]);
        assert_eq!(tree.path(nodes[3]), [nodes[1], nodes[2], nodes[3]]);
        let all: usize = nodes.iter().map(|node| tree.children(*node).len()).sum();
        assert_eq!(all + roots.len(), 7 + 3);
    });
}

/// C# only remembers that there is one, and doesn't list it (`ModelContainer.Load`).
#[test]
fn a_collision_that_cant_be_read_is_no_object() {
    let mut files = Bnd4::from_bytes(&binder(&[("o000100", model())])).unwrap();
    files.files.push(BinderFile::new(FileFlags::FLAG1, 300, Some("o000100.hkx".to_owned()), vec![1; 40]));
    let world = World::new(&[("obj/o000100.objbnd.dcx", files.to_bytes().unwrap())]);
    let model = world.show(0, "o000100").unwrap().unwrap();
    world.doc(model, |doc| {
        assert!(doc.collision().is_some_and(|collision| collision.document.is_none()));
        assert!(doc.objects(ObjectKind::Collision).is_empty());
        assert_eq!(Tree::of(doc).roots.len(), 2 + 2 + 2 + 1);
    });
}

#[test]
fn a_view_keeps_the_history_of_the_model_before() {
    let (world, first) = World::with_model();
    let mesh = world.objects(first, ObjectKind::Mesh)[1];
    world.edit(|project| ModelViews::select(project, 0, &[mesh], SelectMode::Replace));
    rename(&world, 0, "One");
    rename(&world, 0, "Two");
    assert!(undo(&world, 0));

    let second = world.show(0, "c1010").unwrap().unwrap();
    assert!(world.view(0, |view| view.selection().is_empty()));
    assert_eq!((kept(&world, 0), is_open(&world, first)), (vec!["c1000".to_owned()], true));
    assert!(!undo(&world, 0), "the steps of the other model aren't in the history");
    assert_eq!(world.read(|project| project.parts.get::<ModelViews>().unwrap().keeping(first)), Some(0));

    // Without steps, the second model isn't kept
    assert_eq!(show_model(&world.cx(), 0, world.file("c1000"), "C1000").unwrap(), Some(first));
    assert!(!is_open(&world, second));
    assert!(kept(&world, 0).is_empty());
    assert_eq!(world.view(0, |view| view.selection().to_vec()), [mesh]);
    assert_eq!(material(&world, 0), "One");
    world.edit(|project| project.redo(history(0)));
    assert_eq!(material(&world, 0), "Two");
    assert!(undo(&world, 0) && undo(&world, 0) && !undo(&world, 0));
    assert_eq!(material(&world, 0), "Cloth");

    // The same model again drops its history, and keeps the edits
    rename(&world, 0, "Three");
    assert_eq!(world.show(0, "c1000").unwrap(), Some(first));
    assert!(!undo(&world, 0));
    assert_eq!(material(&world, 0), "Three");
}

#[test]
fn a_tool_keeps_the_model_selection_and_history_when_editing_again() {
    let (world, first) = World::with_model();
    let mesh = world.objects(first, ObjectKind::Mesh)[1];
    world.edit(|project| ModelViews::select(project, 0, &[mesh], SelectMode::Replace));
    rename(&world, 0, "One");
    let shown = show_model_while(&world.cx(), 0, world.file("c1000"), "C1000", |_| Ok(())).unwrap();
    assert_eq!(shown, Some(first));
    assert_eq!(world.view(0, |view| view.selection().to_vec()), [mesh]);
    assert_eq!(material(&world, 0), "One");
    assert!(undo(&world, 0));
    assert_eq!(material(&world, 0), "Cloth");
}

#[test]
fn views_keep_as_many_models_as_the_settings_say() {
    let (world, first) = World::with_model();
    world.set(|settings| settings.ModelEditor_History_Parked_Limit = 1);
    rename(&world, 0, "One");
    let second = world.show(0, "c1010").unwrap().unwrap();
    rename(&world, 0, "Two");
    // Both have edits that aren't saved, so the older one goes, but not its edits
    world.show(0, "c1020").unwrap();
    assert_eq!(kept(&world, 0), ["c1010"]);
    assert!(is_open(&world, first) && world.is_unsaved(first));

    // Saved ones go first
    world.set(|settings| settings.ModelEditor_History_Parked_Limit = 2);
    world.show(0, "c1000").unwrap();
    rename(&world, 0, "Three");
    world.show(0, "c1010").unwrap();
    assert_eq!(written(&world, SaveScope::Current { view: 0 }), ["chr/c1010.chrbnd.dcx"]);
    world.show(0, "c1020").unwrap();
    assert_eq!(kept(&world, 0), ["c1000", "c1010"]);
    rename(&world, 0, "Four");
    world.set(|settings| settings.ModelEditor_History_Parked_Limit = 1);
    world.show(0, "c1020").unwrap();
    assert_eq!(kept(&world, 0), ["c1000"]);
    assert!(!is_open(&world, second));

    world.edit(|project| ModelViews::forget_parked(project, first));
    assert!(kept(&world, 0).is_empty() && is_open(&world, first));
    world.set(|settings| settings.ModelEditor_History_Parked_Limit = 0);
    rename(&world, 0, "Five");
    world.show(0, "c1000").unwrap();
    assert!(kept(&world, 0).is_empty());
    assert_eq!(material(&world, 0), "Three");
}

#[test]
fn a_model_is_only_in_one_view() {
    let (world, first) = World::with_model();
    rename(&world, 0, "One");
    let other = world.edit(ModelViews::open);
    assert_eq!(world.read(|project| project.parts.get::<ModelViews>().unwrap().active()), other);
    let refused = world.show(other, "c1000").unwrap_err();
    assert_eq!(refused.code, ErrorCode::Refused);
    assert_eq!(refused.message, world.text("MODEL_View_Model_Open_In_Other_View", &[&"c1000", &0]));

    // One that is only kept moves, without its history
    world.show(0, "c1010").unwrap();
    assert_eq!(world.show(other, "c1000").unwrap(), Some(first));
    assert!(kept(&world, 0).is_empty());
    assert_eq!(material(&world, other), "One");
    assert!(!undo(&world, other));

    // Every view has its own history
    rename(&world, other, "Two");
    assert!(!undo(&world, 0));
    world.events();
    world.edit(|project| ModelViews::close(project, other));
    let closed = world.events().into_iter().any(
        |event| matches!(event, Event::ViewChanged(change) if change.view == other && change.change == ViewChange::Closed),
    );
    assert!(closed);
    // The edits stay, and are in the list of what isn't saved
    assert!(is_open(&world, first));
    let unsaved = world.read(|project| ModelEditor.unsaved(project));
    assert_eq!(unsaved.iter().map(|file| (&*file.name, file.doc)).collect::<Vec<_>>(), [("c1000", Some(first))]);
    assert_eq!(world.try_edit(|project| ModelViews::close(project, 0)).unwrap_err().code, ErrorCode::Refused);
    // The next one takes the free number
    assert_eq!(world.edit(ModelViews::open), other);
}

#[test]
fn a_view_only_takes_the_model_it_was_told_last() {
    let (world, first) = World::with_model();
    rename(&world, 0, "One");
    // One load is overtaken by another while its files are read: the many threads end in some order
    let cx = world.cx();
    let files = [world.file("c1010"), world.file("c1020")];
    std::thread::scope(|scope| {
        let loads: Vec<_> = (0..8)
            .map(|turn| {
                let name = ["c1010", "c1020"][turn % 2];
                let (cx, file) = (&cx, files[turn % 2]);
                scope.spawn(move || show_model(cx, 0, file, name).unwrap())
            })
            .collect();
        for load in loads {
            load.join().unwrap();
        }
    });
    let shown = shown(&world, 0).unwrap();
    assert!(world.view(0, |view| view.loading().is_none()));
    // What nobody shows was closed again
    world.read(|project| {
        let open: Vec<_> = bank(project).docs().map(|doc| doc.id).collect();
        assert_eq!(open, [first, shown]);
    });
    assert_eq!(kept(&world, 0), ["c1000"]);
}

#[test]
fn a_load_that_is_cancelled_ends() {
    let world = World::characters();
    let file = world.file("c1000");
    let held = world.hold("/chr/c1000.chrbnd.dcx");
    let args = serde_json::json!({ "view": 0, "file": file, "name": "c1000" });
    let task: TaskId = world.call("model/view/load", args).unwrap();
    world.wait_for_load(0);
    world.host.shared.tasks().cancel(task).unwrap();
    drop(held);
    assert_eq!(world.host.shared.tasks().wait(task).err().unwrap().code, ErrorCode::Cancelled);
    assert!(world.view(0, |view| view.loading().is_none() && view.model().is_none()));
    let view = world.edit(ModelViews::open);
    assert!(world.show(view, "c1000").unwrap().is_some());
}

/// C# unloads the model first, so that it can't be edited or saved. The same goes for a revert, but nothing holds the files of
/// the game here.
#[test]
fn a_model_that_is_read_again_is_not_edited_or_saved() {
    let (world, model) = World::with_model();
    rename(&world, 0, "One");
    for is_cancelled in [true, false] {
        let held = world.hold("/chr/c1000.chrbnd.dcx");
        let task: TaskId = world.call("model/view/reload", serde_json::json!({ "view": 0 })).unwrap();
        world.wait_for_load(0);
        assert_eq!(try_rename(&world, 0, model, "Late").unwrap_err().code, ErrorCode::Refused);
        assert_eq!(world.try_edit(|project| project.undo(history(0))).unwrap_err().code, ErrorCode::Refused);
        let refused = ModelEditor.save(&world.cx(), SaveScope::Current { view: 0 }).unwrap_err();
        assert_eq!(refused.message, world.text("MODEL_Data_Save_While_Loading", &[&"c1000"]));
        assert!(written(&world, SaveScope::All).is_empty());
        assert_eq!(revert_to_vanilla(&world.cx(), 0).unwrap_err().code, ErrorCode::Refused);
        assert_eq!(shown(&world, 0), Some(model));

        if is_cancelled {
            world.host.shared.tasks().cancel(task).unwrap();
        }
        drop(held);
        let end = world.host.shared.tasks().wait(task);
        assert_eq!(end.err().map(|error| error.code), is_cancelled.then_some(ErrorCode::Cancelled));
        assert!(world.view(0, |view| view.loading().is_none()));
        // After a cancel the edit and its step are still there
        let expected = if is_cancelled { "One" } else { "Cloth" };
        assert_eq!((shown(&world, 0), &*material(&world, 0)), (Some(model), expected));
        assert_eq!(undo(&world, 0), is_cancelled);
        if is_cancelled {
            world.edit(|project| project.redo(history(0)));
        }
    }
}

/// Its history isn't the one that waits for the reload. The user gave up what was there before, and not this.
#[test]
fn an_edit_of_another_view_ends_a_reload() {
    let (world, model) = World::with_model();
    rename(&world, 0, "One");
    let other = world.edit(ModelViews::open);
    let held = world.hold("/chr/c1000.chrbnd.dcx");
    let task: TaskId = world.call("model/view/reload", serde_json::json!({ "view": 0 })).unwrap();
    world.wait_for_load(0);
    try_rename(&world, other, model, "Late").unwrap();
    drop(held);
    assert_eq!(world.host.shared.tasks().wait(task).err().unwrap().code, ErrorCode::Conflict);
    assert!(world.view(0, |view| view.loading().is_none()));
    assert_eq!((shown(&world, 0), &*material(&world, 0)), (Some(model), "Late"));
    assert!(undo(&world, other) && undo(&world, 0));
}

/// The new views begin with nothing, and an old load is none of theirs.
#[test]
fn a_load_ends_when_the_editor_is_loaded_again() {
    let world = World::characters();
    let begin = |name: &str| -> TaskId {
        let args = serde_json::json!({ "view": 0, "file": world.file(name), "name": name });
        let task = world.call("model/view/load", args).unwrap();
        world.wait_for_load(0);
        task
    };
    let held = world.hold("/chr/c1000.chrbnd.dcx");
    let old = begin("c1000");
    ModelEditor.load(&world.cx()).unwrap();
    let held_too = world.hold("/chr/c1010.chrbnd.dcx");
    let new = begin("c1010");
    drop(held);
    // Its file is in no list anymore
    let _ = world.host.shared.tasks().wait(old);
    assert!(world.view(0, |view| view.loading().is_some_and(|loading| loading.name == "c1010")));
    drop(held_too);
    world.host.shared.tasks().wait(new).unwrap();
    let model = shown(&world, 0).unwrap();
    assert_eq!(world.doc(model, |doc| doc.name.clone()), "c1010");
}

/// Panics at the first error in the log.
struct PanicAtError(AtomicBool);

impl tracing::Subscriber for PanicAtError {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        if *event.metadata().level() == tracing::Level::ERROR && !self.0.swap(true, Relaxed) {
            panic!("while a file is read");
        }
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

/// Nothing was changed yet, so the host mustn't hear of it while it has the project locked: it would mark every model unsaved.
#[test]
fn a_panic_while_a_file_is_read_ends_the_load() {
    let mut files = Bnd4::from_bytes(&binder(&[("c1000", model())])).unwrap();
    files.files.push(BinderFile::new(FileFlags::FLAG1, 700, Some("c1000.clm2".to_owned()), vec![1; 7]));
    let world = World::new(&[
        ("chr/c1000.chrbnd.dcx", files.to_bytes().unwrap()),
        ("chr/c1010.chrbnd.dcx", binder(&[("c1010", model())])),
    ]);
    let other = world.show(0, "c1010").unwrap().unwrap();
    let view = world.edit(ModelViews::open);
    let (cx, file) = (world.cx(), world.file("c1000"));
    let end = tracing::subscriber::with_default(PanicAtError(AtomicBool::new(false)), || {
        catch_unwind(AssertUnwindSafe(|| show_model(&cx, view, file, "c1000")))
    });
    assert!(end.is_err());
    assert!(world.view(view, |view| view.loading().is_none() && view.model().is_none()));
    assert!(!world.is_unsaved(other));
}

/// Another model that is chosen meanwhile is shown, and the edits of the first one stay.
#[test]
fn another_model_ends_a_reload() {
    let (world, first) = World::with_model();
    rename(&world, 0, "One");
    let held = world.hold("/chr/c1000.chrbnd.dcx");
    let cx = world.cx();
    let error = std::thread::scope(|scope| {
        let reload = scope.spawn(|| reload_from_disk(&cx, 0));
        world.wait_for_load(0);
        world.show(0, "c1010").unwrap();
        drop(held);
        reload.join().unwrap().unwrap_err()
    });
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(kept(&world, 0), ["c1000"]);
    assert_eq!(world.show(0, "c1000").unwrap(), Some(first));
    assert_eq!(material(&world, 0), "One");
    assert!(undo(&world, 0));
}

/// A link or tool can call it otherwise than its file does.
#[test]
fn a_model_is_open_once_by_whatever_name() {
    let (world, first) = World::with_model();
    let load = |view: u32, name: &str| show_model(&world.cx(), view, world.file("c1000"), name);
    rename(&world, 0, "One");
    assert_eq!(load(0, "c1000_l").unwrap(), Some(first));
    assert_eq!((&*material(&world, 0), kept(&world, 0).len()), ("One", 0));
    let read = flver_for_reading(&world.cx(), world.file("c1000"), "c1000_l").unwrap();
    assert_eq!(read.materials[0].name, "One");
    assert!(undo(&world, 0));

    let view = world.edit(ModelViews::open);
    let refused = load(view, "c1000_l").unwrap_err();
    assert_eq!(refused.message, world.text("MODEL_View_Model_Open_In_Other_View", &[&"c1000", &0]));
    assert!(world.view(view, |view| view.model().is_none() && view.loading().is_none()));
    assert_eq!(load_for_edit(&world.cx(), world.file("c1000"), "c1000_l").unwrap(), first);

    world.save(SaveScope::All);
    world.edit(|project| ModelViews::unload(project, 0));
    for name in ["C1000", "c1000_l"] {
        let model = load(view, name).unwrap().unwrap();
        assert_eq!(world.doc(model, |doc| doc.name.clone()), "c1000");
    }
    assert_eq!(world.read(|project| bank(project).docs().count()), 1);
}

/// It is put away until its file tells its name, and that costs no other model its place.
#[test]
fn the_shown_model_by_another_name_drops_no_history() {
    let world = World::characters();
    world.set(|settings| settings.ModelEditor_History_Parked_Limit = 1);
    world.show(0, "c1010").unwrap();
    rename(&world, 0, "Kept");
    let model = world.show(0, "c1000").unwrap();
    rename(&world, 0, "Shown");
    assert_eq!(show_model(&world.cx(), 0, world.file("c1000"), "c1000_l").unwrap(), model);
    assert_eq!(kept(&world, 0), ["c1010"]);

    // A load that fails keeps no more than others
    show_model(&world.cx(), 0, world.file("c1020"), "c1020").unwrap();
    assert_eq!(kept(&world, 0), ["c1000"]);
    rename(&world, 0, "Third");
    world.show(0, "c1030").unwrap_err();
    assert_eq!(kept(&world, 0), ["c1020"]);
}

/// Gives the first material of each model another name, in one step.
fn rename_all(world: &World, view: u32, models: &[DocId], name: &str) {
    world.edit(|project| {
        project.group(history(view), Description::new("All"), |project| {
            for model in models {
                let material = bank(project).open(*model)?.objects(ObjectKind::Material)[0];
                let edit = FieldEdit::set_field(material, "Name", name.to_owned());
                let edit = EditFields::new(project, *model, vec![edit])?.unwrap();
                project.execute(history(view), Box::new(edit))?;
            }
            Ok(())
        })
    });
}

/// A tool can make steps for models that no view shows.
#[test]
fn a_model_stays_open_as_long_as_a_step_needs_it() {
    let world = World::characters();
    let (shown_file, other_file) = (world.file("c1000"), world.file("c1010"));
    let begin = |name: &str| {
        let first = show_model(&world.cx(), 0, shown_file, "c1000").unwrap().unwrap();
        let second = load_for_edit(&world.cx(), other_file, "c1010").unwrap();
        rename_all(&world, 0, &[first, second], name);
        world.save(SaveScope::All);
        assert!(is_open(&world, second));
        second
    };
    let second = begin("One");
    world.edit(|project| ModelViews::unload(project, 0));
    assert!(!is_open(&world, second));

    let second = begin("Two");
    reload_from_disk(&world.cx(), 0).unwrap();
    assert!(!is_open(&world, second));

    // A kept history needs them, too
    let second = begin("Three");
    world.show(0, "c1020").unwrap();
    world.save(SaveScope::All);
    world.edit(|project| close_unused(project, second));
    assert!(is_open(&world, second));
    let first = world.show(0, "c1000").unwrap().unwrap();
    assert!(undo(&world, 0));
    world.save(SaveScope::All);
    world.show(0, "c1020").unwrap();
    world.edit(|project| ModelViews::forget_parked(project, first));
    assert!(!is_open(&world, first) && !is_open(&world, second));

    let view = world.edit(ModelViews::open);
    let third = world.show(view, "c1010").unwrap().unwrap();
    let hidden = load_for_edit(&world.cx(), shown_file, "c1000").unwrap();
    rename_all(&world, view, &[third, hidden], "Four");
    world.save(SaveScope::All);
    world.edit(|project| ModelViews::close(project, view));
    assert!(!is_open(&world, third) && !is_open(&world, hidden));

    // A step that is dropped when its history comes back, as another view read one of its models again
    world.show(0, "c1000").unwrap();
    let second = begin("Five");
    let first = shown(&world, 0).unwrap();
    let third = load_for_edit(&world.cx(), world.file("c1020"), "c1020").unwrap();
    rename_all(&world, 0, &[first, second, third], "Six");
    world.save(SaveScope::All);
    world.show(0, "c1030").unwrap_err();
    let view = world.edit(ModelViews::open);
    assert_eq!(world.show(view, "c1010").unwrap(), Some(second));
    reload_from_disk(&world.cx(), view).unwrap();
    assert!(is_open(&world, third));
    world.show(0, "c1000").unwrap();
    assert!(!is_open(&world, third));
}

/// When a new edit drops the steps to redo, nobody closes what only they needed. The next load does.
#[test]
fn a_model_that_nothing_needs_is_read_again() {
    let (world, first) = World::with_model();
    let second = load_for_edit(&world.cx(), world.file("c1010"), "c1010").unwrap();
    rename_all(&world, 0, &[first, second], "Both");
    assert!(undo(&world, 0));
    world.save(SaveScope::All);
    rename(&world, 0, "One");
    let mut other = model();
    other.materials[0].name = "Outside".to_owned();
    std::fs::write(world.folder.join("project/chr/c1010.chrbnd.dcx"), binder(&[("c1010", other)])).unwrap();
    world.show(0, "c1010").unwrap();
    assert_eq!(material(&world, 0), "Outside");
}

/// The model is read here before the save, and the binders with its collisions after it. By its other name the view doesn't
/// know that it is open.
#[test]
fn what_was_read_before_a_save_is_read_again() {
    let path = "asset/aeg/aeg001/aeg001_003.geombnd.dcx";
    let world = World::of(ProjectType::ER, &[(path, binder(&[("aeg001_003", model())]))], &[]);
    let file = world.file("aeg001_003");
    show_model(&world.cx(), 0, file, "aeg001_003").unwrap();
    let held = ["l", "h"].map(|end| world.hold(&format!("/asset/aeg/aeg001/aeg001_003_{end}.geomhkxbnd.dcx")));
    let cx = world.cx();
    let view = world.edit(ModelViews::open);
    std::thread::scope(|scope| {
        let load = scope.spawn(|| show_model(&cx, view, file, "aeg001_003_x"));
        world.wait_for_load(view);
        std::thread::sleep(Duration::from_millis(200));
        rename(&world, 0, "Saved");
        assert_eq!(written(&world, SaveScope::All), [path]);
        world.edit(|project| ModelViews::unload(project, 0));
        assert_eq!(world.read(|project| bank(project).docs().count()), 0);
        drop(held);
        assert!(load.join().unwrap().unwrap().is_some());
    });
    assert_eq!(material(&world, view), "Saved");
}

#[test]
fn a_reload_started_before_the_save_note_stays_clean() {
    use std::sync::mpsc::channel;
    let (world, model) = World::with_model();
    rename(&world, 0, "Written");
    assert_eq!(written(&world, SaveScope::All).len(), 1);
    let file = world.file("c1000");
    let (began, ready) = channel();
    let (release, wait) = channel();
    let cx = world.cx();
    std::thread::scope(|scope| {
        let saving = scope.spawn(|| {
            // Model bytes are already visible. Hold the save until the
            // reload starts, without holding the path reservation.
            sb_edit::save(&cx, |project| {
                bank(project).note_save(file);
                Ok(vec![sb_edit::PendingFile::new("models", vec![model], vec![], move |_| {
                    began.send(()).unwrap();
                    wait.recv_timeout(Duration::from_secs(60)).unwrap();
                    Ok(())
                })])
            })
        });
        ready.recv_timeout(Duration::from_secs(60)).unwrap();
        let reload = scope.spawn(|| reload_from_disk(&cx, 0));
        world.wait_for_load(0);
        assert!(!reload.is_finished());
        release.send(()).unwrap();
        assert!(saving.join().unwrap().unwrap().failed.is_empty());
        reload.join().unwrap().unwrap();
    });
    assert_eq!(material(&world, 0), "Written");
    assert!(!world.is_unsaved(model));
}

/// `LoadModel` clears the history of the view when nothing was shown, too.
#[test]
fn an_empty_view_has_no_steps_of_other_models() {
    let world = World::characters();
    let hidden = load_for_edit(&world.cx(), world.file("c1010"), "c1010").unwrap();
    rename_all(&world, 0, &[hidden], "Hidden");
    world.show(0, "c1000").unwrap();
    assert!(!undo(&world, 0) && world.is_unsaved(hidden));
}

#[test]
fn a_save_writes_the_unsaved_models() {
    let mut other = model();
    other.materials[0].name = "Other".to_owned();
    let world = World::new(&[
        ("chr/c1000.chrbnd.dcx", binder(&[("c1000", model()), ("c1001", other.clone())])),
        ("chr/c1010.chrbnd.dcx", binder(&[("c1010", model())])),
    ]);
    let first = world.show(0, "c1000").unwrap().unwrap();
    assert!(written(&world, SaveScope::All).is_empty());
    rename(&world, 0, "One");

    let view = world.edit(ModelViews::open);
    let file = world.file("c1000");
    let second = show_model(&world.cx(), view, file, "c1001").unwrap().unwrap();
    let meshes = world.objects(second, ObjectKind::Mesh);
    world.edit(|project| {
        let copy = DuplicateObjects::new(project, second, &meshes[..1])?.unwrap();
        project.execute(history(view), Box::new(copy))
    });
    // Only that of the view, though they are in the same file
    assert_eq!(written(&world, SaveScope::Current { view }), ["chr/c1000.chrbnd.dcx"]);
    assert_eq!((world.is_unsaved(first), world.is_unsaved(second)), (true, false));
    let files = saved(&world, "c1000").unwrap();
    assert_eq!((files.len(), &*files[0].1.materials[0].name, files[1].1.meshes.len()), (2, "Cloth", 3));
    // The copy has a place in the file now
    let copy = world.objects(second, ObjectKind::Mesh)[2];
    assert_eq!(world.doc(second, |doc| doc.mesh_source(copy)), Some(2));

    assert_eq!(written(&world, SaveScope::All), ["chr/c1000.chrbnd.dcx"]);
    let files = saved(&world, "c1000").unwrap();
    assert_eq!((&*files[0].1.materials[0].name, files[1].1.meshes.len()), ("One", 3));
    assert!(!world.is_unsaved(first));

    // The setting to write models without edits is for the one that is shown
    world.set(|settings| settings.ModelEditor_Allow_Unmodified_Save = true);
    world.edit(|project| ModelViews::unload(project, view));
    assert!(!is_open(&world, second));
    world.show(view, "c1010").unwrap();
    assert!(written(&world, SaveScope::All).is_empty());
    assert_eq!(written(&world, SaveScope::Current { view }), ["chr/c1010.chrbnd.dcx"]);

    // A model without a view is closed once it is saved
    world.set(|settings| settings.ModelEditor_Allow_Unmodified_Save = false);
    rename(&world, view, "Two");
    let third = shown(&world, view).unwrap();
    world.edit(|project| ModelViews::unload(project, view));
    assert!(is_open(&world, third));
    assert_eq!(written(&world, SaveScope::All), ["chr/c1010.chrbnd.dcx"]);
    assert!(!is_open(&world, third));
}

#[test]
fn a_model_goes_back_to_that_of_the_game_or_the_file() {
    let (world, model) = World::with_model();
    rename(&world, 0, "One");
    world.save(SaveScope::All);
    rename(&world, 0, "Two");
    let old = world.objects(model, ObjectKind::Material);

    reload_from_disk(&world.cx(), 0).unwrap();
    assert_eq!((shown(&world, 0), material(&world, 0)), (Some(model), "One".to_owned()));
    assert!(!world.is_unsaved(model) && !undo(&world, 0));
    assert!(world.doc(model, |doc| doc.place(old[0]).is_none()));
    let mesh = world.objects(model, ObjectKind::Mesh)[1];
    assert_eq!(world.doc(model, |doc| doc.mesh_source(mesh)), Some(1));

    revert_to_vanilla(&world.cx(), 0).unwrap();
    assert_eq!(material(&world, 0), "Cloth");
    assert!(world.is_unsaved(model) && !undo(&world, 0));
    // The viewport can't draw it from the stored file
    let mesh = world.objects(model, ObjectKind::Mesh)[1];
    assert_eq!(world.doc(model, |doc| doc.mesh_source(mesh)), None);
    world.save(SaveScope::All);
    assert_eq!(saved(&world, "c1000").unwrap()[0].1, Flver2::from_bytes(&world::model().to_bytes().unwrap()).unwrap());
    assert_eq!(world.doc(model, |doc| doc.mesh_source(mesh)), Some(1));

    let file = world.file("c1000");
    assert!(vanilla_flver(&world.cx(), file, "c1000").unwrap().is_some());
    world.edit(|project| ModelViews::unload(project, 0));
    assert_eq!(revert_to_vanilla(&world.cx(), 0).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn a_tool_opens_a_model_without_showing_it() {
    let world = World::characters();
    let file = world.file("c1000");
    let model = load_for_edit(&world.cx(), file, "c1000").unwrap();
    assert_eq!(load_for_edit(&world.cx(), file, "c1000").unwrap(), model);
    assert!(is_open(&world, model) && shown(&world, 0).is_none());
    world.edit(|project| close_unused(project, model));
    assert!(!is_open(&world, model));

    let model = load_for_edit(&world.cx(), file, "c1000").unwrap();
    let node = world.objects(model, ObjectKind::Node)[1];
    world.edit(|project| {
        let edit = FieldEdit::set_field(node, "Scale", Vector3::splat(2.0));
        let edit = EditFields::new(project, model, vec![edit])?.unwrap();
        project.execute(HistoryId { editor: EDITOR, view: 0 }, Box::new(edit))
    });
    world.edit(|project| close_unused(project, model));
    assert!(is_open(&world, model));
    // It reads what is edited, not the file
    let edited = flver_for_reading(&world.cx(), file, "c1000").unwrap();
    assert_eq!(edited.nodes[1].scale, Vector3::splat(2.0));
    // It can be shown, and the step is still there to undo
    assert_eq!(world.show(0, "c1000").unwrap(), Some(model));
    assert!(undo(&world, 0));
}

/// It opens the models one after the other before it changes them, and a view can load others of the same file.
#[test]
fn models_that_tools_opened_stay_open() {
    let world =
        World::new(&[("chr/c1000.chrbnd.dcx", binder(&["c1000", "c1001", "c1002"].map(|name| (name, model()))))]);
    let file = world.file("c1000");
    let held = world.hold("/chr/c1000.chrbnd.dcx");
    let cx = world.cx();
    let mut models: Vec<DocId> = std::thread::scope(|scope| {
        let loads = [0; 2].map(|_| scope.spawn(|| load_for_edit(&cx, file, "c1000").unwrap()));
        std::thread::sleep(Duration::from_millis(100));
        drop(held);
        loads.map(|load| load.join().unwrap()).to_vec()
    });
    assert_eq!(models[0], models[1]);
    models[1] = load_for_edit(&cx, file, "c1001").unwrap();
    show_model(&cx, 0, file, "c1002").unwrap();
    rename_all(&world, 0, &models, "Both");
}

#[test]
fn unloading_the_editor_closes_everything() {
    // Those of the metadata
    let count = |world: &World| world.read(|project| project.documents().ids().count());
    let others = count(&World::characters());
    let (world, model) = World::with_model();
    rename(&world, 0, "One");
    world.show(0, "c1010").unwrap();
    ModelEditor.load(&world.cx()).unwrap();
    assert!(!is_open(&world, model));
    assert_eq!(count(&world), others);
    world.show(0, "c1000").unwrap();
    assert_eq!(material(&world, 0), "Cloth");
    world.edit(|project| {
        ModelEditor.unload(project);
        Ok(())
    });
    assert!(world.read(|project| project.parts.get::<ModelBank>().is_err()));
    assert!(world.read(|project| ModelEditor.unsaved(project)).is_empty());
}

/// The binder is written although another file of the model can't be, and the next save has to know what is in it.
#[test]
fn a_file_that_goes_back_after_half_a_save_is_written() {
    let clm2 = |meshes: usize| Clm2 { meshes: vec![Default::default(); meshes] };
    let mut files = Bnd4::from_bytes(&binder(&[("odd", model())])).unwrap();
    let data = clm2(1).to_bytes().unwrap();
    files.files.push(BinderFile::new(FileFlags::FLAG1, 700, Some("odd.clm2".to_owned()), data));
    let path = "obj/o000100.objbnd.dcx";
    let world = World::new(&[(path, files.to_bytes().unwrap())]);
    let model = show_model(&world.cx(), 0, world.file("o000100"), "odd").unwrap().unwrap();
    let put = |file: ModelObject| {
        world.edit(|project| {
            let id = project.new_id();
            let doc = project.parts.get_mut::<ModelBank>()?.open_mut(model)?;
            if let Some(old) = doc.objects(file.kind()).first().copied() {
                doc.remove(old)?;
            }
            doc.insert(0, id, file)?;
            project.mark_unsaved(model);
            Ok(())
        });
    };
    let in_file = || {
        let file = Bnd4::from_bytes(&world.saved(path)).unwrap().files.pop().unwrap();
        Clm2::from_bytes(&file.bytes).unwrap().meshes.len()
    };
    // The viewport draws the meshes from the file as it is now, too
    let meshes = world.objects(model, ObjectKind::Mesh);
    world.edit(|project| {
        let delete = DeleteObjects::new(project, model, &meshes[..1])?.unwrap();
        project.execute(history(0), Box::new(delete))
    });
    let old = world.doc(model, |doc| doc.clm2().unwrap().clone());
    let mut new = old.clone();
    *new.data_mut() = clm2(2);
    put(ModelObject::Clm2(new));
    // The game's names of these files have the number of the object
    put(ModelObject::Edge(Sidecar::created(Edge { id: 1, edges: vec![EdgeEntry::default()] })));
    let report = world.save(SaveScope::All);
    assert_eq!((report.failed.len(), in_file(), world.is_unsaved(model)), (1, 2, true));
    assert_eq!(world.doc(model, |doc| doc.mesh_source(meshes[1])), Some(0));

    let edge = world.objects(model, ObjectKind::Edge)[0];
    world.edit(|project| project.parts.get_mut::<ModelBank>()?.open_mut(model)?.remove(edge));
    put(ModelObject::Clm2(old));
    assert_eq!(written(&world, SaveScope::All), [path]);
    assert_eq!(in_file(), 1);
}

#[test]
fn one_bad_edge_does_not_leave_other_models_in_the_binder_dirty() {
    let path = "obj/o000100.objbnd.dcx";
    let world = World::new(&[(path, binder(&[("o000100", model()), ("odd", model())]))]);
    let file = world.file("o000100");
    let first = show_model(&world.cx(), 0, file, "o000100").unwrap().unwrap();
    let view = world.edit(ModelViews::open);
    let second = show_model(&world.cx(), view, file, "odd").unwrap().unwrap();
    rename(&world, 0, "First");
    rename(&world, view, "Second");
    // A new EDGE needs an object number, and "odd" has none.
    let edge = world.edit(|project| {
        let id = project.new_id();
        let doc = project.parts.get_mut::<ModelBank>()?.open_mut(second)?;
        let file = Edge { id: 42, edges: vec![EdgeEntry::default()] };
        doc.insert(0, id, ModelObject::Edge(Sidecar::created(file)))?;
        project.mark_unsaved(second);
        Ok(id)
    });
    let report = world.save(SaveScope::All);
    assert_eq!(report.failed.len(), 1);
    assert!(!world.is_unsaved(first));
    assert!(world.is_unsaved(second));
    let saved = Bnd4::from_bytes(&world.saved(path)).unwrap();
    let model = Flver2::from_bytes(&saved.files[0].bytes).unwrap();
    assert_eq!(model.materials[0].name, "First");
    assert!(undo(&world, 0));
    assert!(world.is_unsaved(first));
    world.edit(|project| project.parts.get_mut::<ModelBank>()?.open_mut(second)?.remove(edge));
    assert_eq!(written(&world, SaveScope::All), [path]);
    assert!(!world.is_unsaved(first) && !world.is_unsaved(second));
}

#[test]
fn a_missing_sidecar_only_blocks_the_save_when_it_has_edits() {
    let path = "obj/o000100.objbnd.dcx";
    let mut files = Bnd4::from_bytes(&binder(&[("o000100", model())])).unwrap();
    let edge = Edge { id: 1, edges: vec![EdgeEntry::default()] }.to_bytes().unwrap();
    files.files.push(BinderFile::new(FileFlags::FLAG1, 1300, Some("e000100.edge".to_owned()), edge));
    let world = World::new(&[(path, files.to_bytes().unwrap())]);
    let model = show_model(&world.cx(), 0, world.file("o000100"), "o000100").unwrap().unwrap();
    let sidecar = files.files.pop().unwrap();
    let project = world.folder.join("project").join(path);
    std::fs::create_dir_all(project.parent().unwrap()).unwrap();
    std::fs::write(&project, files.to_bytes().unwrap()).unwrap();
    rename(&world, 0, "First");
    let report = world.save(SaveScope::All);
    assert!(report.failed.is_empty() && !world.is_unsaved(model));
    assert_eq!(report.warnings.len(), 1);

    let edge = world.objects(model, ObjectKind::Edge)[0];
    world.edit(|project| {
        let edit = EditFields::new(project, model, vec![FieldEdit::set_field(edge, "ID", 42)])?.unwrap();
        project.execute(history(0), Box::new(edit))
    });
    rename(&world, 0, "Second");
    let report = world.save(SaveScope::All);
    assert_eq!(report.failed.len(), 1);
    assert!(world.is_unsaved(model));
    let mut files = Bnd4::from_bytes(&world.saved(path)).unwrap();
    assert_eq!(Flver2::from_bytes(&files.files[0].bytes).unwrap().materials[0].name, "Second");
    files.files.push(sidecar);
    std::fs::write(project, files.to_bytes().unwrap()).unwrap();
    assert_eq!(written(&world, SaveScope::All), [path]);
    let saved = Bnd4::from_bytes(&world.saved(path)).unwrap();
    assert_eq!(Edge::from_bytes(&saved.files[1].bytes).unwrap().id, 42);
    assert!(!world.is_unsaved(model));
}

#[test]
fn models_that_share_a_file_keep_each_others_edits() {
    let mut files = Bnd4::from_bytes(&binder(&[("o000100", model()), ("o000100_1", model())])).unwrap();
    let edge = Edge { id: 1, edges: vec![EdgeEntry::default()] }.to_bytes().unwrap();
    files.files.push(BinderFile::new(FileFlags::FLAG1, 1300, Some("e000100.edge".to_owned()), edge));
    let path = "obj/o000100.objbnd.dcx";
    let world = World::new(&[(path, files.to_bytes().unwrap())]);
    let file = world.file("o000100");
    let first = show_model(&world.cx(), 0, file, "o000100").unwrap().unwrap();
    let view = world.edit(ModelViews::open);
    let second = show_model(&world.cx(), view, file, "o000100_1").unwrap().unwrap();
    let set_id = |view: u32, model: DocId, id: i32| {
        let edge = world.objects(model, ObjectKind::Edge)[0];
        world.edit(|project| {
            let edit = EditFields::new(project, model, vec![FieldEdit::set_field(edge, "ID", id)])?.unwrap();
            project.execute(history(view), Box::new(edit))
        });
    };
    let id = || {
        let data = std::fs::read(world.folder.join("project").join(path)).unwrap();
        let file = Bnd4::from_bytes(&data).unwrap().files.pop().unwrap();
        Edge::from_bytes(&file.bytes).unwrap().id
    };

    // Each has the EDGE file of the object, and only the first changes it
    set_id(0, first, 2);
    rename(&world, view, "Other");
    assert_eq!(written(&world, SaveScope::All), [path]);
    assert_eq!(id(), 2);
    rename(&world, view, "Another");
    assert_eq!(written(&world, SaveScope::All), [path]);
    assert_eq!(id(), 2);
    // Undoing what was saved is an edit too
    assert!(undo(&world, 0));
    assert_eq!(written(&world, SaveScope::All), [path]);
    assert_eq!(id(), 1);
    set_id(view, second, 3);
    set_id(0, first, 4);
    written(&world, SaveScope::Current { view });
    assert_eq!(id(), 3);
    written(&world, SaveScope::Current { view: 0 });
    assert_eq!(id(), 4);
}
