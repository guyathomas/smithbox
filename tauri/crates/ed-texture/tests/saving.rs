//! Loading and saving when something goes wrong or changes meanwhile, and copies of containers.

mod common;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

use common::{binder, content, tpf, World};
use ed_texture::bank::{pending_file, SavedWithTextures};
use sb_assets::Tpf;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4, DcxType};
use sb_contract::*;
use sb_io::SoulsFile;
use sb_project::vfs::ProjectFiles;
use serde_json::json;

const PATH: &str = "/chr/c9990.texbnd.dcx";
const DISK: &str = "project/chr/c9990.texbnd.dcx";
const OTHER: &str = "/chr/c9991.texbnd.dcx";

fn files() -> BTreeMap<String, Vec<u8>> {
    let first = binder(&[("c9990", tpf(&["a", "b"])), ("AM_C9990_d", tpf(&["c"])), ("other", tpf(&["d"]))]);
    let second = binder(&[("c9991", tpf(&["a"]))]);
    [(DISK, first), ("project/chr/c9991.texbnd.dcx", second)].map(|(path, data)| (path.to_owned(), data)).into()
}

fn world() -> World {
    World::new(ProjectType::ER, &files())
}

fn read(world: &World, path: &str) -> Bnd4 {
    Bnd4::from_bytes(&content(&world.disk(path)).1).unwrap()
}

/// The stems of the TPFs on the disk with the names of their textures.
fn on_disk(world: &World, path: &str) -> Vec<(String, Vec<String>)> {
    let names = |file: &BinderFile| {
        let name = file.name.as_deref().unwrap().rsplit('\\').next().unwrap().to_owned();
        let tpf = Tpf::from_bytes(&file.bytes).map(|tpf| tpf.textures).unwrap_or_default();
        (name, tpf.into_iter().map(|texture| texture.name).collect())
    };
    read(world, path).files.iter().map(names).collect()
}

fn change_disk(world: &World, change: impl FnOnce(&mut Vec<BinderFile>)) {
    let mut binder = read(world, DISK);
    change(&mut binder.files);
    let data = sb_containers::compress(&binder.to_bytes().unwrap(), DcxType::DcxDflt11000_44_9).unwrap();
    world.put(DISK, &data);
}

fn hook(world: &World, run: impl Fn(&str) -> Result<()> + Send + Sync + 'static) {
    world.read(|project, _| {
        let files = project.parts.get::<ProjectFiles>().unwrap();
        files.before_write(move |written| written.iter().try_for_each(|(path, _)| run(path.as_str())));
    });
}

fn rename(world: &World, path: &str, tpf: usize, name: &str) {
    let texture = world.tpf(path, tpf).1[0];
    assert!(!world.set(texture, "Name", name).unwrap().is_null());
}

#[test]
fn only_edited_files_are_written_anew() {
    let world = world();
    world.open(PATH);
    // Another program changes one, adds one and puts something else beside them
    let changed = tpf(&["changed"]).to_bytes().unwrap();
    let new = |name: &str, bytes: Vec<u8>| BinderFile::new(FileFlags::FLAG1, 50, Some(name.to_owned()), bytes);
    change_disk(&world, |files| {
        files[2].bytes = changed.clone();
        files.push(new(r"N:\GR\foreign.tpf", tpf(&["f"]).to_bytes().unwrap()));
        files.push(new(r"N:\GR\notes.txt", vec![1, 2, 3]));
    });
    rename(&world, PATH, 0, "renamed");
    world.get("texture/tpf/delete", json!({ "view": 0, "tpf": world.tpf(PATH, 1).0 }));
    assert!(world.save().failed.is_empty());
    let expected = [
        ("c9990.tpf", vec!["renamed", "b"]),
        ("other.tpf", vec!["changed"]),
        ("foreign.tpf", vec!["f"]),
        ("notes.txt", vec![]),
    ];
    let expected =
        expected.map(|(name, textures)| (name.to_owned(), textures.into_iter().map(str::to_owned).collect()));
    assert_eq!(on_disk(&world, DISK), expected);

    // The deleted one is still known after the save
    world.undo();
    world.undo();
    assert_eq!(world.unsaved().len(), 1);
    assert!(world.save().failed.is_empty());
    let names: Vec<_> = on_disk(&world, DISK).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["c9990.tpf", "AM_C9990_d.tpf", "other.tpf", "foreign.tpf", "notes.txt"]);
    assert_eq!(on_disk(&world, DISK)[1].1, ["c"]);
}

#[test]
fn a_container_that_cannot_be_written_stays_unsaved() {
    let world = world();
    world.open(OTHER);
    rename(&world, OTHER, 0, "x");
    world.open(PATH);
    rename(&world, PATH, 0, "x");
    let before = world.files();
    hook(&world, |path| if path.contains("c9990") { Err(AppError::refused("in use")) } else { Ok(()) });
    let report = world.save();
    assert_eq!((report.saved.len(), report.failed.len()), (1, 1));
    assert_eq!(report.failed[0].error.message, "in use");
    assert_eq!(world.unsaved().len(), 1);
    assert_eq!(world.disk(DISK), before[DISK]);
    hook(&world, |_| Ok(()));
    assert!(world.save().failed.is_empty());
    assert_eq!(on_disk(&world, DISK)[0].1, ["x", "b"]);
}

#[test]
fn an_edit_during_a_save_stays_unsaved() {
    let world = world();
    world.open(PATH);
    rename(&world, PATH, 0, "first");
    let texture = world.tpf(PATH, 0).1[0];
    let (host, id, is_done) = (Arc::downgrade(&world.host), world.id, AtomicBool::new(false));
    hook(&world, move |_| {
        if is_done.swap(true, Relaxed) {
            return Ok(());
        }
        let args = json!({ "view": 0, "texture": texture });
        let call = Call { name: "texture/entry/duplicate".to_owned(), project: Some(id), args };
        host.upgrade().unwrap().call(call).map(drop)
    });
    world.events();
    assert!(world.save().failed.is_empty());
    assert_eq!(on_disk(&world, DISK)[0].1, ["first", "b"]);
    assert_eq!(world.unsaved().len(), 1);
    let saved = world.events().into_iter().filter_map(|event| match event {
        Event::TexturesSaved(saved) => Some(saved.files),
        _ => None,
    });
    assert_eq!(saved.collect::<Vec<_>>(), [[PATH]]);
    assert!(world.save().failed.is_empty());
    assert_eq!(on_disk(&world, DISK)[0].1, ["first", "first_copy", "b"]);
}

#[test]
fn other_editors_save_one_container() {
    let world = world();
    world.open(OTHER);
    rename(&world, OTHER, 0, "x");
    let doc = world.open(PATH);
    rename(&world, PATH, 0, "x");
    let report = sb_edit::save(&world.cx(), |project| Ok(vec![pending_file(project, doc)?])).unwrap();
    assert!(report.failed.is_empty());
    assert_eq!(on_disk(&world, DISK)[0].1, ["x", "b"]);
    assert_eq!(world.unsaved().len(), 1);
}

#[test]
fn unreadable_tpfs_are_kept() {
    let mut files = files();
    let mut broken = Bnd4::from_bytes(&content(&files[DISK]).1).unwrap();
    broken.files[1].bytes = b"TPF\0broken".to_vec();
    files.insert(DISK.to_owned(), broken.to_bytes().unwrap());
    let world = World::new(ProjectType::ER, &files);
    world.open(PATH);
    let state = world.get("texture/container/state", json!({ "path": PATH }));
    let unreadable: Vec<_> = state["tpfs"].as_array().unwrap().iter().map(|tpf| tpf["unreadable"] == true).collect();
    assert_eq!(unreadable, [false, true, false]);
    rename(&world, PATH, 0, "x");
    assert!(world.save().failed.is_empty());
    let saved = read(&world, DISK);
    assert_eq!(saved.files[1].bytes, b"TPF\0broken");
    assert_eq!(saved.files[2].bytes, broken.files[2].bytes);
}

#[test]
fn copies_go_into_the_project() {
    let data = files().remove(DISK).unwrap();
    // As the list of the game's files has it
    let world =
        World::new(ProjectType::ER, &BTreeMap::from([("game/chr/c2010_h.texbnd.dcx".to_owned(), data.clone())]));
    let path = "/chr/c2010_h.texbnd.dcx";
    world.open(path);
    let is_own = || world.get("texture/container/state", json!({ "path": path }))["isOwn"] == true;
    assert!(!is_own());
    world.get("texture/container/copy-to-project", json!({ "path": path }));
    assert!(is_own());
    assert_eq!(world.disk("project/chr/c2010_h.texbnd.dcx"), data);

    // Unsaved edits are in the copy, but the first one isn't saved with it
    rename(&world, path, 0, "x");
    let copy = json!({ "path": path, "name": "c9995" });
    assert_eq!(world.get("texture/container/copy-as", copy.clone()), "/chr/c9995.texbnd.dcx");
    assert_eq!(on_disk(&world, "project/chr/c9995.texbnd.dcx")[0].1, ["x", "b"]);
    assert_eq!(world.disk("project/chr/c2010_h.texbnd.dcx"), data);
    assert_eq!(world.unsaved().len(), 1);
    assert!(world.call("texture/container/copy-as", copy).is_err());
    world.open("/chr/c9995.texbnd.dcx");

    // One with edits is saved
    world.get("texture/container/copy-to-project", json!({ "path": path }));
    assert_eq!(on_disk(&world, "project/chr/c2010_h.texbnd.dcx")[0].1, ["x", "b"]);
    assert!(world.unsaved().is_empty());
    assert_eq!(world.disk("game/chr/c2010_h.texbnd.dcx"), data);
}

#[test]
fn files_in_a_copy_get_its_name() {
    let world = world();
    world.get("texture/container/copy-as", json!({ "path": PATH, "name": "c1" }));
    let names: Vec<_> = on_disk(&world, "project/chr/c1.texbnd.dcx").into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["c1.tpf", "AM_c1_d.tpf", "other.tpf"]);
}

/// Something else of the editor, such as the layouts.
struct Layouts(AtomicBool);

impl SavedWithTextures for Layouts {
    fn load(&self, _: &TaskContext) -> Result<()> {
        self.0.store(true, Relaxed);
        Ok(())
    }

    fn unsaved(&self, _: &Project) -> Vec<UnsavedFile> {
        Vec::new()
    }

    fn pending_files(&self, _: &Project) -> Result<Vec<sb_edit::PendingFile>> {
        Ok(vec![sb_edit::PendingFile::new("layout", Vec::new(), Vec::new(), |_| Ok(()))])
    }

    fn mark_unsaved(&self, _: &mut Project) {}
}

#[test]
fn other_parts_are_loaded_and_saved_too() {
    let layouts = Arc::new(Layouts(AtomicBool::new(false)));
    let service = layouts.clone();
    let world = World::with(ProjectType::ER, &files(), move |r| r.service::<dyn SavedWithTextures>(service));
    assert!(layouts.0.load(Relaxed));
    assert_eq!(world.save().saved, ["layout"]);
}
