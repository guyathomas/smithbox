//! Loading, saving and comparing whole projects.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ed_havok::bhv_backend::*;
use indexmap::IndexMap;
use parking_lot::Mutex;
use sb_containers::{read_file, write_file, Bnd4, DcxType};
use sb_contract::*;
use sb_edit::*;
use sb_io::SoulsFile;
use sb_project::vfs::ProjectFiles;
use sb_scripts::bhv::Bhv;
use serde::Deserialize;

use crate::world::{binder, file, fixture, from_base64, logged, Case, World, FOLDER};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ProjectCase {
    files: BTreeMap<String, String>,
    loaded: Vec<String>,
    binders: Vec<LoadedBinder>,
    statuses: Vec<String>,
    edited: Vec<String>,
    unsaved: Vec<String>,
    saved_log: Vec<String>,
    saved: BTreeMap<String, String>,
    statuses_after: Vec<String>,
    entry_missing: Vec<String>,
    is_still_unsaved: bool,
    file_missing: Vec<String>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LoadedBinder {
    name: String,
    path: String,
    files: Vec<String>,
    unreadable_files: Vec<String>,
    other_entry_count: usize,
}

/// A state more in a file such as `c0200 w001.bhv`.
fn add_state(world: &World, name: &str) {
    world.edit(|project| add_state_in(project, name));
}

fn add_state_in(project: &mut Project, name: &str) -> Result<()> {
    let file = file(project.parts.get::<BhvBank>()?, name).id;
    let change = BhvChange::new(project, BhvEdit::AddState { file })?.unwrap();
    project.execute(HISTORY, Box::new(change)).map(drop)
}

/// The name, ID, compression and content of an entry.
type Entry = (Option<String>, i32, DcxType, Vec<u8>);

/// The compression of a binder and its entries. Two programs don't compress alike.
fn content(data: &[u8]) -> (DcxType, Vec<Entry>) {
    let (binder, compression) = read_file::<Bnd4>(data).unwrap();
    let entries = binder.files.into_iter().map(|entry| {
        let (data, compression) = match sb_containers::is_dcx(&entry.bytes) {
            true => sb_containers::decompress(&entry.bytes).unwrap(),
            false => (entry.bytes, DcxType::None),
        };
        (entry.name, entry.id, compression, data)
    });
    (compression, entries.collect())
}

/// Waits until the game's files are read, which the first question starts.
fn statuses(world: &World) -> Vec<String> {
    let status = |project: &Project, bank: &BhvBank, doc| bank.status(project.parts.get().unwrap(), doc);
    let names = world.read(|_, bank| {
        let of_binder = |binder: &BhvBinder| {
            let name = binder.name.clone();
            binder.files().iter().map(|file| (format!("{name} {}", file.name()), file.id)).collect::<Vec<_>>()
        };
        bank.binders().iter().flat_map(of_binder).collect::<Vec<_>>()
    });
    let start = Instant::now();
    let known = |doc| loop {
        let status = world.read(|project, bank| status(project, bank, doc));
        if status != VanillaStatus::None || start.elapsed() > Duration::from_secs(3) {
            return status;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    names.into_iter().map(|(name, doc)| format!("{name} {:?}", known(doc))).collect()
}

fn files(world: &World) -> ProjectFiles {
    world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone())
}

#[test]
fn a_project_is_loaded_edited_and_saved_as_in_csharp() {
    let case: ProjectCase = fixture("project");
    let files = case.files.iter().map(|(path, data)| (path.clone(), from_base64(data))).collect();
    let world = World::new(&files);
    let log = logged(|| BhvEditor.load(&world.cx()).unwrap());
    // What is wrong with a file comes after what C# says about it
    let known: BTreeSet<_> = case.loaded.iter().collect();
    let without_reason = |line: &String| match known.iter().find(|known| line.starts_with(known.as_str())) {
        Some(known) => (*known).clone(),
        None => line.clone(),
    };
    let mut lines: Vec<_> = log.iter().map(without_reason).collect();
    lines.sort_unstable();
    assert_eq!(lines, case.loaded);
    let has_reason = |line: &&String| line.contains("failed to read") && !known.contains(line);
    assert_eq!(log.iter().filter(has_reason).count(), 3);

    let binders = world.read(|_, bank| {
        let of_file = |file: &BhvFile| format!("{} {} {}", file.entry_id(), file.name(), file.key());
        let of_binder = |binder: &BhvBinder| LoadedBinder {
            name: binder.name.clone(),
            path: binder.path.as_str().to_owned(),
            files: binder.files().iter().map(of_file).collect(),
            unreadable_files: binder.unreadable.clone(),
            other_entry_count: binder.other_entries,
        };
        bank.binders().iter().map(of_binder).collect::<Vec<_>>()
    });
    assert_eq!(binders, case.binders);
    assert_eq!(statuses(&world), case.statuses);
    assert_eq!(world.unsaved(), [""; 0]);

    case.edited.iter().for_each(|name| add_state(&world, name));
    assert_eq!(world.unsaved(), case.unsaved);
    let report = world.save(SaveScope::All);
    let saved: Vec<_> = report.saved.iter().map(|name| format!("Information: Saved file: {name}")).collect();
    assert_eq!((saved, report.failed.len(), report.warnings.len()), (case.saved_log, 0, 0));
    assert_eq!(world.unsaved(), [""; 0]);
    for (path, data) in &case.saved {
        assert_eq!(content(&world.get(path)), content(&from_base64(data)), "{path}");
    }
    let is_untouched = |path: &&String| !case.saved.contains_key(*path);
    for path in files.keys().filter(is_untouched) {
        assert_eq!(world.get(path), files[path], "{path}");
    }
    assert_eq!(statuses(&world), case.statuses_after);

    // The project's binder is another one now
    let right = from_base64(&fixture::<Case>("weapon_v12").bytes);
    world.put("project/chr/c0200.behbnd.dcx", &binder(&[("c0200\\w001.bhv", 7_000_621, &right)]));
    add_state(&world, "c0200 w002.bhv");
    let report = world.save(SaveScope::All);
    assert_eq!((report.saved.len(), &report.failed[0].name[..]), (0, "/chr/c0200.behbnd.dcx"));
    assert_eq!(report.failed[0].error.message, case.entry_missing[1]);
    assert_eq!(!world.unsaved().is_empty(), case.is_still_unsaved);
    assert_eq!(content(&world.get("project/chr/c0200.behbnd.dcx")).1[0].3, right);

    world.edit(|project| project.undo(HISTORY).map(drop));
    std::fs::remove_file(world.folder.join("project/chr/zz_test.behbnd.dcx")).unwrap();
    add_state(&world, "zz_test w001.bhv");
    let report = world.save(SaveScope::All);
    assert_eq!((report.saved.len(), report.failed.len()), (0, 1));
    assert_eq!(report.failed[0].error.message, case.file_missing[1]);
    assert_eq!(world.unsaved().len(), 1);
}

#[test]
fn enums_are_those_of_csharp() {
    let known: IndexMap<String, Vec<String>> = fixture("enums");
    let world = World::of(&[("c0000\\w001.bhv", 1, &bytes_of("empty_v12"))]);
    let enums = world.read(|_, bank| bank.enums().clone());
    for of in BhvEnum::ALL {
        let values = enums.values(of).unwrap().iter().map(|(value, name)| format!("{value}={name}"));
        assert_eq!(values.collect::<Vec<_>>(), known[&format!("{of:?}Enum")], "{of:?}");
    }
    assert_eq!(enums.name(BhvEnum::ActionType, 0), known["ActionTypeEnum"][0].strip_prefix("0="));
    assert_eq!(enums.name(BhvEnum::ActionType, -7), None);
}

fn bytes_of(name: &str) -> Vec<u8> {
    from_base64(&fixture::<Case>(name).bytes)
}

/// Edits while the files are written are not in them, and stay unsaved.
#[test]
fn an_edit_during_a_save_is_saved_with_the_next_one() {
    let world = World::of(&[("c0000\\w001.bhv", 1, &bytes_of("weapon_v12"))]);
    add_state(&world, "c0000 w001.bhv");
    let (host, id, edited) = (world.host.clone(), world.id, Arc::new(Mutex::new(false)));
    files(&world).before_write(move |_| {
        if !std::mem::replace(&mut *edited.lock(), true) {
            host.edit_project(id, |project| add_state_in(project, "c0000 w001.bhv"))?;
        }
        Ok(())
    });
    let states = || content(&world.get("project/chr/c0000.behbnd.dcx")).1[0].3.clone();
    let count = |data: Vec<u8>| Bhv::from_bytes(&data).unwrap().states.len();
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    assert_eq!((count(states()), world.unsaved().len()), (6, 1));
    assert_eq!(world.save(SaveScope::All).saved.len(), 1);
    assert_eq!((count(states()), world.unsaved().len()), (7, 0));
    assert_eq!(world.save(SaveScope::All), SaveReport::default());
}

#[test]
fn a_save_that_fails_leaves_the_file_unsaved() {
    let world = World::of(&[("c0000\\w001.bhv", 1, &bytes_of("weapon_v12"))]);
    add_state(&world, "c0000 w001.bhv");
    files(&world).before_write(|_| Err(AppError::refused("no")));
    let report = world.save(SaveScope::All);
    assert_eq!((report.saved.len(), report.failed.len(), world.unsaved().len()), (0, 1, 1));
}

/// `BehaviorEditor_Allow_Unmodified_Save` is for the file that is shown, and only when the user saves it.
#[test]
fn an_unmodified_file_is_saved_when_that_is_allowed() {
    let bytes = bytes_of("weapon_v12");
    let world = World::of(&[("c0000\\w001.bhv", 1, &bytes), ("c0000\\w002.bhv", 2, &bytes)]);
    let current = SaveScope::Current { view: 0 };
    let shown = world.doc("c0000 w002.bhv");
    world.edit(|project| {
        project.parts.get_mut::<BhvBank>()?.shown = Some(shown);
        Ok(())
    });
    assert_eq!(world.save(current), SaveReport::default());
    world.set(|settings| settings.BehaviorEditor_Allow_Unmodified_Save = true);
    assert_eq!(world.save(SaveScope::All), SaveReport::default());
    assert_eq!(automatic_save(|| world.save(current)), SaveReport::default());
    assert_eq!(world.save(current).saved, ["/chr/c0000.behbnd.dcx"]);
    let (game, project) = (world.get("game/chr/c0000.behbnd.dcx"), world.get("project/chr/c0000.behbnd.dcx"));
    assert_eq!(content(&project), content(&game));
    assert_eq!(world.unsaved(), [""; 0]);
}

/// C# writes both into the first of them.
#[test]
fn two_entries_with_one_name_stay_apart() {
    let (first, second) = (bytes_of("weapon_v12"), bytes_of("weapon_v10"));
    let world = World::of(&[("w001.bhv", 1, &first), ("w001.bhv", 1, &first[..50]), ("w001.bhv", 1, &second)]);
    let docs = world.read(|_, bank| bank.files().map(|file| file.id).collect::<Vec<_>>());
    assert_eq!(docs.len(), 2);
    world.edit(|project| {
        let change = BhvChange::new(project, BhvEdit::AddState { file: docs[1] })?.unwrap();
        project.execute(HISTORY, Box::new(change)).map(drop)
    });
    assert_eq!(world.unsaved(), [format!("/chr/c0000.behbnd.dcx : {FOLDER}w001.bhv (3)")]);
    assert_eq!(world.save(SaveScope::All).failed.len(), 0);
    let entries = content(&world.get("project/chr/c0000.behbnd.dcx")).1;
    assert_eq!((&entries[0].3, &entries[1].3[..]), (&first, &first[..50]));
    assert_eq!(Bhv::from_bytes(&entries[2].3).unwrap().states.len(), 6);
    assert!(statuses(&world).contains(&"c0000 w001.bhv Unchanged".to_owned()));
    assert!(statuses(&world).contains(&"c0000 w001.bhv Modified".to_owned()));
}

#[test]
fn nothing_is_said_about_a_binder_the_game_has_damaged() {
    let bytes = bytes_of("weapon_v12");
    let world = World::new(&BTreeMap::from([
        ("game/chr/c0000.behbnd.dcx".to_owned(), vec![1, 2, 3]),
        ("project/chr/c0000.behbnd.dcx".to_owned(), binder(&[("w001.bhv", 1, &bytes)])),
    ]));
    BhvEditor.load(&world.cx()).unwrap();
    let doc = world.doc("c0000 w001.bhv");
    let status = || world.read(|project, bank| bank.status(project.parts.get().unwrap(), doc));
    let version = || world.read(|project, bank| bank.status_version(project.parts.get().unwrap()));
    let of_binder =
        || world.read(|project, bank| project.parts.get::<ProjectFiles>().unwrap().status(&bank.binders()[0].path));
    let start = Instant::now();
    while of_binder() != VanillaStatus::Modified {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(5));
    }
    let before = version();
    assert_eq!(status(), VanillaStatus::None);
    while version() == before {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(status(), VanillaStatus::None);
}

#[test]
fn loading_again_and_unloading_close_the_files() {
    let world = World::of(&[("w001.bhv", 1, &bytes_of("weapon_v12"))]);
    add_state(&world, "c0000 w001.bhv");
    let old = world.doc("c0000 w001.bhv");
    BhvEditor.load(&world.cx()).unwrap();
    let new = world.doc("c0000 w001.bhv");
    assert_ne!(old, new);
    assert_eq!((world.unsaved().len(), world.edit(|project| Ok(project.steps(HISTORY).undo.len()))), (0, 0));
    world.edit(|project| {
        let error = BhvChange::new(project, BhvEdit::AddState { file: old }).map(|_| ()).unwrap_err();
        assert_eq!(error.code, ErrorCode::NotFound);
        BhvEditor.mark_unsaved(project);
        assert!(project.documents().is_unsaved(new));
        BhvEditor.unload(project);
        assert!(!project.documents().is_open(new));
        assert!(project.parts.get::<BhvBank>().is_err());
        assert!(BhvEditor.unsaved(project).is_empty());
        BhvEditor.unload(project);
        Ok(())
    });
}

#[test]
fn a_link_names_a_file_and_a_state() {
    let bytes = bytes_of("weapon_v12");
    let world = World::of(&[("c0000\\w001.bhv", 1, &bytes), ("c0000\\W002.bhv", 2, &bytes)]);
    world.read(|_, bank| {
        let linked = |command: &str| {
            let found = bank.linked(&command.split('/').collect::<Vec<_>>());
            found.map(|(file, state)| (file.name().to_owned(), state.and_then(|state| file.place(state))))
        };
        let second = |state| Some(("W002.bhv".to_owned(), state));
        assert_eq!(linked("select/C0000/w002.BHV"), second(None));
        assert_eq!(linked("select/c0000/w002.bhv/3"), second(Some(BhvPlace::State { state: 3 })));
        for outside in ["5", "-1", "x", ""] {
            assert_eq!(linked(&format!("select/c0000/w002.bhv/{outside}")), second(None));
        }
        for unknown in ["select/c0001/w002.bhv", "select/c0000/w003.bhv", "select/c0000", "open/c0000/w002.bhv"] {
            assert_eq!(linked(unknown), None);
        }
    });
}

#[test]
fn only_armored_core_has_these_behaviors() {
    let available = |project_type, enable_behavior_editor| {
        BhvEditor.available(&Descriptor { project_type, enable_behavior_editor, ..Descriptor::default() })
    };
    assert_eq!(available(ProjectType::AC6, true), Availability::Available);
    assert_eq!(available(ProjectType::AC6, false), Availability::Off);
    assert_eq!(available(ProjectType::ER, true), Availability::Unsupported);
}

/// A `.bhv` can be compressed inside of its binder, and stays so.
#[test]
fn a_compressed_entry_stays_compressed() {
    let (bhv, _) = read_file::<Bhv>(&bytes_of("base_v12")).unwrap();
    let packed = write_file(&bhv, DcxType::DcxDflt11000_44_9_15).unwrap();
    let world = World::of(&[("w001.bhv", 1, &packed)]);
    add_state(&world, "c0000 w001.bhv");
    world.save(SaveScope::All);
    let entries = content(&world.get("project/chr/c0000.behbnd.dcx")).1;
    assert_eq!(entries[0].2, DcxType::DcxDflt11000_44_9_15);
    assert_eq!(Bhv::from_bytes(&entries[0].3).unwrap().states.len(), bhv.states.len() + 1);
}
