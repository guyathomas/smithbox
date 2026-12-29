//! Loading and saving when something goes wrong or changes meanwhile, and which bytes a file of a binder gets.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;

use common::{content, project, signature, World};
use ed_material::bank::{unload, MaterialEditor, VanillaMaterials};
use ed_material::edit::{history, EditMaterials};
use ed_material::material::{check, Change, EntryField, EntryList, Field, FieldValue, Finding, Severity, Value};
use parking_lot::Mutex;
use sb_assets::{matbin, Matbin};
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4, DcxType};
use sb_contract::*;
use sb_edit::{automatic_save, Edit};
use sb_io::SoulsFile;
use sb_project::vfs::ProjectFiles;
use sb_resources::material_definitions::MaterialPreview;
use serde_json::json;

const MATBINS: &str = "project/material/allmaterial.matbinbnd.dcx";
const MTDS: &str = "project/mtd/allmaterialbnd.mtdbnd.dcx";
const FOLDER: &str = r"N:\GR\data\INTERROOT_win64\material\matbin\";

/// A material of the project's own binder. The one of the expansion has the same names.
fn matbin(world: &World, name: &str) -> u32 {
    world.file(&format!("{FOLDER}{name}.matbin"))
}

fn rename(world: &World, file: u32, name: &str) {
    world.run("material/file/rename", json!({ "view": 0, "file": file, "name": name }));
}

fn delete(world: &World, file: u32) {
    world.run("material/file/delete", json!({ "view": 0, "file": file }));
}

fn set_shader(world: &World, file: u32, path: &str) {
    assert!(!world.set(file, json!({ "kind": "Set", "path": "ShaderPath", "text": [path] })).unwrap().is_null());
}

/// Runs before each write of the project, with the path of the file.
fn hook(world: &World, run: impl Fn(&str) -> Result<()> + Send + Sync + 'static) {
    world.read(|project, _| {
        let files = project.parts.get::<ProjectFiles>().unwrap();
        files.before_write(move |written| written.iter().try_for_each(|(path, _)| run(path.as_str())));
    });
}

fn disk(world: &World, path: &str) -> Vec<u8> {
    fs::read(world.folder.join(path)).unwrap()
}

fn binder(world: &World, path: &str) -> Bnd4 {
    Bnd4::from_bytes(&content(&disk(world, path)).1).unwrap()
}

/// The files of a binder on the disk: the short names with the bytes.
fn on_disk(world: &World, path: &str) -> Vec<(String, Vec<u8>)> {
    let name = |file: &BinderFile| file.name.as_deref().unwrap().rsplit('\\').next().unwrap().to_owned();
    binder(world, path).files.into_iter().map(|file| (name(&file), file.bytes)).collect()
}

fn bytes_of(world: &World, name: &str) -> Vec<u8> {
    on_disk(world, MATBINS).into_iter().find(|(file, _)| file == name).unwrap_or_else(|| panic!("no {name}")).1
}

/// Changes the binder on the disk as another program does.
fn change_disk(world: &World, path: &str, change: impl FnOnce(&mut Vec<BinderFile>)) {
    let mut binder = binder(world, path);
    change(&mut binder.files);
    world.put(path, &sb_containers::compress(&binder.to_bytes().unwrap(), DcxType::DcxDflt10000_44_9).unwrap());
}

fn matbin_with(shader: &str) -> Vec<u8> {
    let param = matbin::Param { name: "p".to_owned(), value: matbin::ParamValue::Int(1), key: 7 };
    Matbin { shader_path: shader.to_owned(), params: vec![param], ..Matbin::default() }.to_bytes().unwrap()
}

/// A project of Elden Ring with one binder with these files.
fn world_with(files: Vec<(&str, Vec<u8>)>) -> World {
    let mut binder = Bnd4::default();
    let file = |(id, (name, bytes)): (usize, (&str, Vec<u8>))| {
        BinderFile::new(FileFlags::FLAG1, id as i32, Some(format!("{FOLDER}{name}")), bytes)
    };
    binder.files = files.into_iter().enumerate().map(file).collect();
    let data = sb_containers::compress(&binder.to_bytes().unwrap(), DcxType::DcxDflt10000_44_9).unwrap();
    World::new(ProjectType::ER, &BTreeMap::from([(MATBINS.to_owned(), data)]))
}

fn shaders(world: &World, path: &str) -> Vec<(String, String)> {
    let read = |bytes: &[u8]| Matbin::from_bytes(bytes).unwrap().shader_path;
    on_disk(world, path).into_iter().map(|(name, bytes)| (name, read(&bytes))).collect()
}

fn pairs<const N: usize>(pairs: [(&str, &str); N]) -> Vec<(String, String)> {
    pairs.map(|(name, shader)| (name.to_owned(), shader.to_owned())).into()
}

#[test]
fn renderer_uses_the_last_preview_until_a_capture_or_save_publishes_the_change() {
    use ed_material::material::MaterialSource;
    use sb_resources::material_definitions::Definitions;

    let world = project("er");
    let file = world.read(|_, bank| bank.file_named(MaterialSource::Matbin, "Glow").unwrap());
    let edited = || world.read(|_, bank| bank.definition("Glow").unwrap().shader_name);
    let rendered = || world.read(|p, _| MaterialEditor.find(p, "Glow").unwrap().shader_name);
    let flush = |capture| world.edit(|p| Ok(MaterialPreview::flush(p, capture))).unwrap();
    let original = rendered();
    set_shader(&world, file, r"N:\shader\Live.spx");
    assert_eq!(edited(), "Live");
    assert_eq!(rendered(), original);
    assert!(flush(true).contains("glow"));
    assert_eq!(rendered(), "Live");

    world.settings(|s| s.material_editor.MaterialEditor_Live_Preview = false);
    set_shader(&world, file, r"N:\shader\Deferred.spx");
    assert_eq!(edited(), "Deferred");
    assert!(flush(true).is_empty());
    assert_eq!(rendered(), "Live");
    assert!(world.save().failed.is_empty());
    assert_eq!(rendered(), "Deferred");
    assert!(flush(false).contains("glow"));
    assert_eq!(rendered(), "Deferred");
}

#[test]
fn live_preview_flushes_edits_and_undo_for_capture_but_disabled_waits_for_a_successful_save() {
    let world = project("er");
    let file = matbin(&world, "Glow");
    let flush = |capture| {
        let names = world.edit(|p| Ok(MaterialPreview::flush(p, capture))).unwrap();
        names.into_iter().collect::<Vec<_>>()
    };
    let notifications = || {
        world
            .events()
            .into_iter()
            .filter_map(|event| match event {
                Event::MaterialsChanged(change) if change.project == world.id => Some(change.saved),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    set_shader(&world, file, "other");
    assert_eq!(notifications(), [false]);
    assert_eq!(flush(true), ["glow"]);
    assert!(flush(true).is_empty());
    rename(&world, file, "Torch");
    assert_eq!(flush(true), ["glow", "torch"]);
    world.undo();
    assert_eq!(flush(true), ["glow", "torch"]);
    notifications();

    world.settings(|s| s.material_editor.MaterialEditor_Live_Preview = false);
    set_shader(&world, file, "changed");
    assert!(notifications().is_empty());
    assert!(flush(true).is_empty());
    hook(&world, |_| Err(AppError::refused("in use")));
    assert_eq!(world.save().failed.len(), 1);
    assert!(notifications().is_empty());
    assert!(flush(true).is_empty());
    hook(&world, |_| Ok(()));
    assert_eq!(world.save().saved, ["material/allmaterial.matbinbnd.dcx"]);
    assert_eq!(notifications(), [true]);
    assert_eq!(flush(false), ["glow"]);
    assert!(flush(true).is_empty());
    assert!(world.save().saved.is_empty());
    assert!(notifications().is_empty());
}

#[test]
fn a_binder_with_an_error_is_not_saved() {
    let world = project("er");
    world.settings(|s| s.material_editor.MaterialEditor_Live_Preview = false);
    let mtd = world.file(r"N:\GR\data\INTERROOT_win64\mtd\c1000_Body.mtd");
    let edit = |file: u32, field: Field, value: FieldValue| {
        let action = EditMaterials::of("Edit", file, vec![Change::Set(field, value)]).unwrap();
        world.edit(|project| project.execute(history(0), Box::new(action)).map(drop)).unwrap();
    };
    edit(mtd, Field::Entry(EntryList::Params, 0, EntryField::Value), FieldValue::Value(Value::None));
    set_shader(&world, matbin(&world, "Glow"), "other");
    let before = world.files();

    let report = world.save();
    assert_eq!(report.saved, ["material/allmaterial.matbinbnd.dcx"]);
    let names = world.edit(|p| Ok(MaterialPreview::flush(p, true))).unwrap();
    assert_eq!(names.into_iter().collect::<Vec<_>>(), ["glow"]);
    let [failed] = &report.failed[..] else { panic!("{report:?}") };
    assert_eq!(failed.name, "mtd/allmaterialbnd.mtdbnd.dcx");
    assert_eq!(failed.error.code, ErrorCode::Refused);
    let expected = "Not saved: allmaterialbnd has materials with errors (c1000_Body). \
                    Fix them, or see Problems in the Tools window.";
    assert_eq!(failed.error.message, expected);
    // The error isn't one of the warnings
    let is_warning = |finding: &Finding| finding.severity == Severity::Warning;
    let warnings = |file| check(&world.material(file)).iter().filter(|finding| is_warning(finding)).count();
    let warnings = warnings(mtd) + warnings(matbin(&world, "Glow"));
    let expected = format!("Saved with {warnings} warnings in modified materials. See Problems in the Tools window.");
    assert_eq!(report.warnings, if warnings > 0 { vec![expected] } else { vec![] });
    assert_eq!(disk(&world, MTDS), before[MTDS]);
    assert_ne!(disk(&world, MATBINS), before[MATBINS]);
    assert_eq!(world.unsaved().len(), 1);

    // An error in a material that isn't written doesn't matter
    world.undo();
    world.undo();
    assert!(world.save().failed.is_empty());
    assert!(world.unsaved().is_empty());
}

#[test]
fn warnings_are_told_once_for_all_binders() {
    let world = project("er");
    set_shader(&world, matbin(&world, "Glow"), "");
    let glow = world.file(r"N:\GR\data\INTERROOT_win64\mtd\Glow.mtd");
    set_shader(&world, glow, "");
    let count = |file| check(&world.material(file)).len();
    let warnings = count(matbin(&world, "Glow")) + count(glow);
    let report = world.save();
    assert_eq!((report.saved.len(), report.failed.len()), (2, 0));
    let expected = format!("Saved with {warnings} warnings in modified materials. See Problems in the Tools window.");
    assert_eq!(report.warnings, [expected]);
}

#[test]
fn a_save_that_fails_leaves_the_files_and_the_marks() {
    let world = project("er");
    let glow = matbin(&world, "Glow");
    set_shader(&world, glow, "other");
    delete(&world, matbin(&world, "c1000_Body"));
    set_shader(&world, world.file(r"N:\GR\data\INTERROOT_win64\mtd\Glow.mtd"), "other");
    let (before, body) = (world.files(), bytes_of(&world, "c1000_Body.matbin"));
    let unsaved = world.unsaved();

    hook(&world, |path| if path.contains("matbin") { Err(AppError::refused("in use")) } else { Ok(()) });
    let report = world.save();
    assert_eq!(report.saved, ["mtd/allmaterialbnd.mtdbnd.dcx"]);
    assert_eq!(report.failed[0].error.message, "in use");
    assert_eq!(disk(&world, MATBINS), before[MATBINS]);
    assert_eq!(world.unsaved(), unsaved[..1]);
    assert!(unsaved[0].ends_with(&format!("{FOLDER}Glow.matbin")), "{unsaved:?}");

    // The deleted one is still found on the disk when it comes back
    world.undo();
    world.undo();
    hook(&world, |_| Ok(()));
    assert!(world.save().failed.is_empty());
    assert_eq!(common::read(&bytes_of(&world, "Glow.matbin")).shader_path(), "other");
    assert_eq!(bytes_of(&world, "c1000_Body.matbin"), body);
}

#[test]
fn an_edit_during_a_save_stays_unsaved() {
    let world = project("er");
    world.settings(|s| s.material_editor.MaterialEditor_Live_Preview = false);
    let (glow, rock, body) = (matbin(&world, "Glow"), matbin(&world, "M[AMSN]_Rock"), matbin(&world, "c1000_Body"));
    set_shader(&world, glow, "first");
    let saved = signature(&world.material(glow));
    let original = signature(&world.material(rock));

    let (host, id) = (Arc::downgrade(&world.host), world.id);
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    hook(&world, move |_| {
        if count.fetch_add(1, Relaxed) > 0 {
            return Ok(());
        }
        let host = host.upgrade().unwrap();
        let edit = |name: &str, args| host.call(Call { name: name.to_owned(), project: Some(id), args }).map(drop);
        host.edit_project(id, |project| {
            let set = |file, text: &str| {
                let change = Change::Set(Field::ShaderPath, FieldValue::Text(text.to_owned()));
                EditMaterials::of("Edit", file, vec![change]).unwrap()
            };
            project.execute(history(0), Box::new(set(glow, "second")))?;
            project.execute(history(0), Box::new(set(rock, "second"))).map(drop)
        })?;
        edit("material/file/rename", json!({ "view": 0, "file": rock, "name": "renamed" }))?;
        edit("material/file/delete", json!({ "view": 0, "file": body }))
    });
    assert!(world.save().failed.is_empty());

    // On the disk is what was there when the save began
    assert!(world.edit(|p| Ok(MaterialPreview::flush(p, true))).unwrap().is_empty());
    let written = |name: &str| signature(&common::read(&bytes_of(&world, name)));
    assert_eq!(written("Glow.matbin"), saved);
    assert_eq!(written("M[AMSN]_Rock.matbin"), original);
    assert!(on_disk(&world, MATBINS).iter().any(|(name, _)| name == "c1000_Body.matbin"));
    let unsaved = world.unsaved().join("\n");
    assert!(unsaved.contains("Glow") && unsaved.contains("renamed"), "{unsaved}");

    let body_bytes = bytes_of(&world, "c1000_Body.matbin");
    assert!(world.save().failed.is_empty());
    assert!(world.unsaved().is_empty());
    assert_eq!(world.material(rock).shader_path(), "second");
    assert_eq!(written("renamed.matbin"), signature(&world.material(rock)));
    assert!(!on_disk(&world, MATBINS).iter().any(|(name, _)| name == "c1000_Body.matbin"));

    // All of it back to the state that the first save wrote
    (0..4).for_each(|_| drop(world.undo()));
    assert!(world.save().failed.is_empty());
    assert_eq!(written("Glow.matbin"), saved);
    assert_eq!(written("M[AMSN]_Rock.matbin"), original);
    assert_eq!(written("c1000_Body.matbin"), signature(&common::read(&body_bytes)));
}

/// It is on the disk then, so nothing is unsaved when it comes back.
#[test]
fn a_file_that_is_deleted_during_a_save_comes_back_saved() {
    let world = project("er");
    let body = matbin(&world, "c1000_Body");
    set_shader(&world, matbin(&world, "Glow"), "other");
    let (host, id) = (Arc::downgrade(&world.host), world.id);
    let args = Mutex::new(Some(json!({ "view": 0, "file": body })));
    hook(&world, move |_| match args.lock().take() {
        Some(args) => {
            let call = Call { name: "material/file/delete".to_owned(), project: Some(id), args };
            host.upgrade().unwrap().call(call).map(drop)
        }
        None => Ok(()),
    });
    assert!(world.save().failed.is_empty());
    assert_eq!(world.unsaved().len(), 1);
    world.undo();
    assert!(world.unsaved().is_empty());
    assert!(world.read(|_, bank| !bank.find(body).unwrap().2.is_modified()));
}

#[test]
fn loading_waits_for_a_save() {
    let world = Arc::new(project("er"));
    set_shader(&world, matbin(&world, "Glow"), "other");
    let (host, id) = (Arc::downgrade(&world.host), world.id);
    let loading = Arc::new(Mutex::new(None));
    let started = loading.clone();
    hook(&world, move |_| {
        let cx = TaskContext::detached(&host.upgrade().unwrap(), Some(id));
        let thread = std::thread::spawn(move || MaterialEditor.load(&cx));
        // It would be done if it didn't wait
        for _ in 0..100 {
            std::thread::sleep(Duration::from_millis(5));
            if thread.is_finished() {
                break;
            }
        }
        *started.lock() = Some(thread);
        Ok(())
    });
    assert!(world.save().failed.is_empty());
    loading.lock().take().unwrap().join().unwrap().unwrap();
    assert_eq!(world.material(matbin(&world, "Glow")).shader_path(), "other");
}

#[test]
fn what_is_as_in_the_game_is_in_memory_once() {
    let world = project("er");
    world.read(|project, bank| {
        let vanilla = project.parts.get::<VanillaMaterials>().unwrap();
        let files = bank.binders().iter().flat_map(|binder| binder.files().iter().map(move |file| (binder, file)));
        let (mut once, mut twice) = (0, 0);
        for (binder, file) in files {
            let (Some(own), Some(game)) = (file.material(), vanilla.find(binder, file)) else { continue };
            assert_eq!(Arc::ptr_eq(own, game), own.is_same(game), "{}", file.key);
            *if own.is_same(game) { &mut once } else { &mut twice } += 1;
        }
        assert!(once > 0 && twice > 0);
    });
}

#[test]
fn closing_during_a_save() {
    let world = project("er");
    set_shader(&world, matbin(&world, "Glow"), "other");
    let (host, id) = (Arc::downgrade(&world.host), world.id);
    hook(&world, move |_| host.upgrade().unwrap().close_project(id, |_| Ok(())));
    // The file is written, and nothing is left that could be marked as saved
    let _ = MaterialEditor.save(&world.cx(), SaveScope::All);
    assert!(!world.host.is_open(world.id));
    assert_eq!(common::read(&bytes_of(&world, "Glow.matbin")).shader_path(), "other");
}

#[test]
fn loading_again_drops_what_is_unsaved() {
    let world = project("er");
    let glow = matbin(&world, "Glow");
    let before = signature(&world.material(glow));
    set_shader(&world, glow, "other");
    world.get("material/view/select-file", json!({ "view": 0, "file": glow }));
    world.events();
    world.load().unwrap();
    assert!(world.unsaved().is_empty());
    assert!(world.call("material/file", json!({ "file": glow })).is_err(), "the old ids are gone");
    let new = matbin(&world, "Glow");
    assert_ne!(new, glow);
    assert_eq!(signature(&world.material(new)), before);
    assert_eq!(world.get("material/view/state", json!({ "view": 0 }))["file"], new, "the same is selected");
    assert!(world.undo().is_null(), "the steps are gone");

    world.edit(unload).unwrap();
    for (name, args) in [("material/binders", json!(null)), ("material/view/state", json!({ "view": 0 }))] {
        assert!(world.call(name, args).is_err(), "{name}");
    }
}

#[test]
fn unmodified_materials_are_saved_only_when_allowed_and_asked() {
    let world = project("er");
    let glow = matbin(&world, "Glow");
    world.get("material/view/select-file", json!({ "view": 0, "file": glow }));
    let before = world.files();
    let nothing = |report: SaveReport| assert!(report.saved.is_empty() && report.failed.is_empty(), "{report:?}");
    nothing(world.save());
    world.settings(|settings| settings.material_editor.MaterialEditor_Allow_Unmodified_Save = true);
    nothing(automatic_save(|| world.save()));
    assert_eq!(world.files(), before);

    // Its bytes on the disk are other ones that mean the same: what isn't written anew keeps them
    let odd = [bytes_of(&world, "Glow.matbin"), vec![0; 16]].concat();
    let odd_rock = [bytes_of(&world, "M[AMSN]_Rock.matbin"), vec![0; 16]].concat();
    change_disk(&world, MATBINS, |files| {
        for file in files {
            match file.name.as_deref().unwrap().rsplit('\\').next().unwrap() {
                "Glow.matbin" => file.bytes = odd.clone(),
                "M[AMSN]_Rock.matbin" => file.bytes = odd_rock.clone(),
                _ => (),
            }
        }
    });
    let report = MaterialEditor.save(&world.cx(), SaveScope::Current { view: 0 }).unwrap();
    assert_eq!(report.saved, ["material/allmaterial.matbinbnd.dcx"]);
    assert_eq!(bytes_of(&world, "Glow.matbin"), world.material(glow).write().unwrap());
    assert_eq!(bytes_of(&world, "M[AMSN]_Rock.matbin"), odd_rock);
}

/// C# looks for the bytes of a file by the name it has now.
#[test]
fn a_file_with_the_name_of_another_keeps_its_own_bytes() {
    let files = vec![("a.matbin", matbin_with("A")), ("b.matbin", matbin_with("B")), ("c.matbin", matbin_with("C"))];
    let world = world_with(files);
    let [a, b, c] = ["a", "b", "c"].map(|name| matbin(&world, name));
    // The names go round
    rename(&world, a, "x");
    rename(&world, b, "a");
    rename(&world, c, "b");
    rename(&world, a, "c");
    assert!(world.save().failed.is_empty());
    assert_eq!(shaders(&world, MATBINS), pairs([("c.matbin", "A"), ("a.matbin", "B"), ("b.matbin", "C")]));
    (0..4).for_each(|_| drop(world.undo()));
    assert!(world.save().failed.is_empty());
    assert_eq!(shaders(&world, MATBINS), pairs([("a.matbin", "A"), ("b.matbin", "B"), ("c.matbin", "C")]));

    // Deleted, its name taken, saved, and back
    delete(&world, a);
    rename(&world, c, "a");
    assert!(world.save().failed.is_empty());
    assert_eq!(shaders(&world, MATBINS), pairs([("b.matbin", "B"), ("a.matbin", "C")]));
    world.undo();
    world.undo();
    assert_eq!(world.unsaved().len(), 2);
    assert!(world.save().failed.is_empty());
    assert_eq!(shaders(&world, MATBINS), pairs([("a.matbin", "A"), ("b.matbin", "B"), ("c.matbin", "C")]));
}

/// C# writes the bytes of the first one twice.
#[test]
fn files_with_the_same_name_keep_their_bytes() {
    let files = vec![("a.matbin", matbin_with("1")), ("a.matbin", matbin_with("2")), ("b.matbin", matbin_with("B"))];
    let world = world_with(files);
    let b = matbin(&world, "b");
    set_shader(&world, b, "new");
    assert!(world.save().failed.is_empty());
    assert_eq!(shaders(&world, MATBINS), pairs([("a.matbin", "1"), ("a.matbin", "2"), ("b.matbin", "new")]));
    // The first one goes, so that the second is the first now
    delete(&world, matbin(&world, "a"));
    for shader in ["", "again"] {
        set_shader(&world, b, shader);
        assert!(world.save().failed.is_empty());
        assert_eq!(shaders(&world, MATBINS), pairs([("a.matbin", "2"), ("b.matbin", shader)]));
    }
}

#[test]
fn files_of_other_programs_stay() {
    let world = project("er");
    let rock = matbin(&world, "M[AMSN]_Rock");
    let new = |name: &str, text: &[u8]| BinderFile {
        compression_type: DcxType::Zlib,
        ..BinderFile::new(FileFlags::FLAG1, 900, Some(format!("{FOLDER}{name}")), text.to_vec())
    };
    let theirs = matbin_with("theirs");
    change_disk(&world, MATBINS, |files| {
        files.insert(0, new("new.txt", b"new"));
        files.push(new("Glow2.matbin", &theirs));
        // One that this editor didn't touch, and one that isn't a material and goes
        let body = files.iter_mut().find(|file| file.name.as_deref().unwrap().ends_with("c1000_Body.matbin"));
        body.unwrap().bytes = theirs.clone();
        files.retain(|file| !file.name.as_deref().unwrap().ends_with("readme.txt"));
    });
    let names = world.read(|_, bank| {
        let binder = bank.binders().iter().find(|binder| binder.name == "allmaterial").unwrap();
        let names = binder.files().iter().map(|file| file.key.rsplit('\\').next().unwrap().to_owned());
        names.filter(|name| name != "readme.txt").collect::<Vec<_>>()
    });
    set_shader(&world, rock, "mine");
    for expected in ["mine", "again"] {
        set_shader(&world, rock, "");
        set_shader(&world, rock, expected);
        assert!(world.save().failed.is_empty());
        let written = binder(&world, MATBINS).files;
        let short = |file: &BinderFile| file.name.as_deref().unwrap().rsplit('\\').next().unwrap().to_owned();
        let wanted: Vec<_> = names.iter().cloned().chain(["new.txt".to_owned(), "Glow2.matbin".to_owned()]).collect();
        assert_eq!(written.iter().map(short).collect::<Vec<_>>(), wanted);
        assert!((0..).zip(&written).all(|(id, file)| file.id == id));
        assert_eq!(bytes_of(&world, "new.txt"), b"new");
        assert_eq!(bytes_of(&world, "Glow2.matbin"), theirs);
        assert_eq!(bytes_of(&world, "c1000_Body.matbin"), theirs);
        assert_eq!(common::read(&bytes_of(&world, "M[AMSN]_Rock.matbin")).shader_path(), expected);
    }

    // One that this editor deleted doesn't come back, and one that another program removed does
    delete(&world, rock);
    change_disk(&world, MATBINS, |files| files.retain(|file| !file.name.as_deref().unwrap().contains("Glow")));
    assert!(world.save().failed.is_empty());
    let written: Vec<_> = on_disk(&world, MATBINS).into_iter().map(|(name, _)| name).collect();
    assert!(!written.iter().any(|name| name.contains("Rock") || name == "Glow2.matbin"), "{written:?}");
    let glow = signature(&world.material(matbin(&world, "Glow")));
    assert_eq!(signature(&common::read(&bytes_of(&world, "Glow.matbin"))), glow);
}

#[test]
fn a_binder_that_vanished_or_broke() {
    let world = project("er");
    let glow = matbin(&world, "Glow");
    set_shader(&world, glow, "other");
    let before: Vec<_> = on_disk(&world, MATBINS);
    // The game's is still there, without what was changed in the project before
    fs::remove_file(world.folder.join(MATBINS)).unwrap();
    assert!(world.save().failed.is_empty());
    for ((name, before), (new_name, new)) in before.iter().zip(on_disk(&world, MATBINS)) {
        assert_eq!(*name, new_name);
        match &name[..] {
            "Glow.matbin" => assert_eq!(common::read(&new).shader_path(), "other"),
            "broken.matbin" | "readme.txt" => (),
            _ => assert!(new == *before, "{name}"),
        }
    }

    let added = world.file(r"N:\GR\data\INTERROOT_win64\mtd\added.mtd");
    set_shader(&world, added, "other");
    let good = disk(&world, MTDS);
    for broken in [&b"nothing"[..], &good[..good.len() / 2], &[]] {
        world.put(MTDS, broken);
        let report = world.save();
        assert_eq!((report.saved.len(), report.failed.len()), (0, 1));
        let message = &report.failed[0].error.message;
        assert!(message.contains("/mtd/allmaterialbnd.mtdbnd.dcx"), "{message}");
        assert_eq!(disk(&world, MTDS), broken, "it stays as it is");
        assert_eq!(world.unsaved().len(), 1);
    }
    fs::remove_file(world.folder.join(MTDS)).unwrap();
    fs::remove_file(world.folder.join("game/mtd/allmaterialbnd.mtdbnd.dcx")).unwrap();
    let report = world.save();
    assert_eq!(report.failed[0].error.code, ErrorCode::NotFound);
    assert_eq!(world.unsaved().len(), 1);
    world.put(MTDS, &good);
    assert!(world.save().failed.is_empty());
    assert!(world.unsaved().is_empty());
}

#[test]
fn damaged_binders_do_not_hide_the_others() {
    let case = common::fixture("project_er.json");
    let files = common::files_of(&case);
    for broken in [&b"nothing"[..], &files[MATBINS][..files[MATBINS].len() / 2], &[], b"DCX\0", b"BND4"] {
        let mut files = files.clone();
        files.insert(MATBINS.to_owned(), broken.to_vec());
        let world = World::new(ProjectType::ER, &files);
        let names = world.read(|_, bank| bank.binders().iter().map(|binder| binder.name.clone()).collect::<Vec<_>>());
        assert_eq!(names, ["allmaterialbnd", "allmaterial_dlc01"]);
        assert_eq!(world.save().failed.len(), 0);
    }
    // Without any
    let world = World::new(ProjectType::ER, &BTreeMap::new());
    assert_eq!(world.get("material/binders", json!(null)), json!([]));
    world.get("material/view/state", json!({ "view": 0 }));
    assert!(world.unsaved().is_empty());
    assert!(world.save().saved.is_empty());
}
