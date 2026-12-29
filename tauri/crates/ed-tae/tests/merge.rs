//! Time Act Merge through the editor's real services.
#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-tae/merge", ed_tae::merge::register);
}

mod common;
use std::fs;

use common::World;
use ed_tae::merge::TaeMerger;
use ed_tae::tae_data::{TimeActEntry, TimeActSource};
use ed_tae::tae_edit::{history, TimeActViews};
use sb_containers::{BinderFile, Bnd4};
use sb_contract::services::full_mod_merger::{FullModMerger, MergeInput, ModFile};
use sb_contract::{ErrorCode, ProjectType, SaveScope};
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_project::vfs::ProjectFiles;
use sb_scripts::tae::{Animation, Event, EventGroup, Tae, TaeFormat};
use serde_json::{json, Value};

const NAME: &str = "c0000";
const FILE: &str = "a000";
const ROOT: &str = "chr/c0000.anibnd.dcx";
fn event(kind: i32, id: u8) -> Event {
    Event::new(kind as f32 / 10., 10., kind, 0, vec![id, 0, 0, 0])
}
fn group(id: i64) -> EventGroup {
    EventGroup { group_type: id, ..EventGroup::default() }
}
fn animation(id: i64, events: Vec<Event>) -> Animation {
    let mut a = Animation::new(id, Default::default(), format!("a000_{id:06}.hkx"));
    a.events = events;
    a
}
fn tae(events: Vec<Event>) -> Tae {
    let mut t = Tae::new(TaeFormat::DS3);
    t.animations.push(animation(20, events));
    t
}
fn binder(files: &[(i32, &Tae)], clips: &[(i32, &[u8])]) -> Vec<u8> {
    let mut binder = Bnd4 { version: "17B12F43".into(), ..Bnd4::default() };
    for &(id, tae) in files {
        let name = Some(format!(r"N:\FDP\data\INTERROOT_win64\chr\c0000\tae\a{id:03}.tae"));
        binder.files.push(BinderFile {
            id: 3_000_000 + id,
            name,
            bytes: tae.to_bytes().unwrap(),
            ..BinderFile::default()
        });
    }
    for &(id, bytes) in clips {
        let name = Some(format!(r"N:\FDP\data\INTERROOT_win64\chr\c0000\hkx\a000_{id:06}.hkx"));
        binder.files.push(BinderFile { id: 1_000_000_000 + id, name, bytes: bytes.to_vec(), ..BinderFile::default() });
    }
    binder.to_bytes().unwrap()
}
fn world(base: &Tae, mine: &Tae, other: &Tae) -> World {
    let files = [("game", base), ("project", mine), ("mod", other)]
        .map(|(dir, t)| (format!("{dir}/{ROOT}"), binder(&[(0, t)], &[])));
    World::new(ProjectType::DS3, &files.into_iter().collect()).opened()
}
fn state(w: &World) -> Value {
    w.call("tae/merge/state", json!({"view":0})).unwrap()
}
fn analyse(w: &World, clips: bool, removals: bool) -> Value {
    w.task("tae/merge/analyse",json!({"from":{"kind":"Folder","path":w.folder.join("mod/chr")},"view":0,"clips":clips,"removals":removals,"conflicts":"AskEach"})).unwrap();
    state(w)
}
fn apply(w: &World, plan: &Value) -> Value {
    w.task("tae/merge/apply", json!({"view":0,"run":plan["run"]})).unwrap()
}
fn rows(w: &World, plan: &Value) -> Vec<Value> {
    let group = &plan["groups"][0]["id"];
    let args = json!({"view":0,"run":plan["run"],"group":group,"filter":"All"});
    let list = w.call("list/open", json!({"source":"tae/merge","args":args})).unwrap()["list"].clone();
    let result = w.call("list/window", json!({"list":list,"first":0,"count":100})).unwrap();
    w.call("list/close", json!({"list":list})).unwrap();
    result["rows"].as_array().unwrap().clone()
}
fn choose(w: &World, plan: &Value, label: &str, choice: &str) {
    let list = rows(w, plan);
    let row =
        list.iter().find(|r| r["cells"][2].as_str().unwrap().contains(label)).unwrap_or_else(|| panic!("{list:?}"));
    w.call("tae/merge/choose", json!({"view":0,"run":plan["run"],"items":[row["id"]],"choice":choice})).unwrap();
}
fn source<R>(w: &World, read: impl FnOnce(&TimeActSource) -> R) -> R {
    let uid = w.source(NAME);
    w.read(|_, banks| read(banks.source(uid).unwrap()))
}
fn entry(w: &World, name: &str) -> TimeActEntry {
    source(w, |s| s.entries().iter().find(|e| e.file.name == name).unwrap().clone())
}
fn current(w: &World) -> Tae {
    entry(w, FILE).time_act.unwrap().to_file()
}
fn undo(w: &World) {
    assert!(w.edit(|p| p.undo(history(0))).is_some())
}
fn redo(w: &World) {
    assert!(w.edit(|p| p.redo(history(0))).is_some())
}

fn archive(bytes: &[u8]) -> Bnd4 {
    sb_containers::read_file::<Bnd4>(bytes).unwrap().0
}

fn must_conflict(w: &World, bytes: &[u8]) {
    let path = w.folder.join(format!("project/{ROOT}"));
    fs::write(&path, bytes).unwrap();
    let report = w.save(SaveScope::All);
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(w.unsaved(), [NAME]);
}

#[test]
fn saving_a_merge_checks_only_the_time_acts_it_changes_and_tracks_undo() {
    let base = tae(vec![event(1, 1)]);
    let incoming = tae(vec![event(1, 2)]);
    let external = tae(vec![event(1, 3)]);
    let w = world(&base, &base, &incoming);
    apply(&w, &analyse(&w, false, false));
    let path = w.folder.join(format!("project/{ROOT}"));
    let added = binder(&[(0, &base), (1, &external)], &[]);
    must_conflict(&w, &binder(&[(0, &external)], &[]));
    must_conflict(&w, &binder(&[(1, &base)], &[]));
    must_conflict(&w, &binder(&[(0, &base), (0, &external)], &[]));
    let mut unrelated = archive(&added);
    unrelated.files[0].name = Some("other.bin".into());
    must_conflict(&w, &unrelated.to_bytes().unwrap());
    let mut emptied = archive(&added);
    emptied.files[0].bytes.clear();
    must_conflict(&w, &emptied.to_bytes().unwrap());

    fs::write(&path, added).unwrap();
    let check = |act: &Tae| {
        assert!(w.save(SaveScope::All).failed.is_empty());
        let saved = archive(&fs::read(&path).unwrap());
        assert_eq!(saved.files.len(), 2);
        assert_eq!(saved.files[0].bytes, act.to_bytes().unwrap());
        assert_eq!(saved.files[1].bytes, external.to_bytes().unwrap());
    };
    check(&incoming);
    undo(&w);
    check(&base);
    redo(&w);
    check(&incoming);
}

#[test]
fn a_competing_save_is_preserved_and_the_retry_keeps_its_added_members() {
    let base = tae(vec![event(1, 1)]);
    let incoming = tae(vec![event(1, 2)]);
    let external = tae(vec![event(1, 3)]);
    let w = world(&base, &base, &incoming);
    apply(&w, &analyse(&w, false, false));
    let path = w.folder.join(format!("project/{ROOT}"));
    let competing = binder(&[(0, &base), (1, &external)], &[]);
    let files = w.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let (target, bytes) = (path.clone(), competing.clone());
    files.before_write(move |_| {
        fs::write(&target, &bytes).unwrap();
        Ok(())
    });
    let report = w.save(SaveScope::All);
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(w.unsaved(), [NAME]);
    assert_eq!(fs::read(&path).unwrap(), competing);

    files.before_write(|_| Ok(()));
    assert!(w.save(SaveScope::All).failed.is_empty());
    let saved = archive(&fs::read(&path).unwrap());
    assert_eq!(saved.files[0].bytes, incoming.to_bytes().unwrap());
    assert_eq!(saved.files[1].bytes, external.to_bytes().unwrap());
}

#[test]
fn a_removed_member_is_checked_and_undo_restores_it_without_removing_newcomers() {
    let base = tae(vec![event(1, 1)]);
    let removed = tae(vec![event(2, 2)]);
    let external = tae(vec![event(3, 3)]);
    let original = binder(&[(0, &base), (1, &removed)], &[]);
    let files = [
        (format!("game/{ROOT}"), original.clone()),
        (format!("project/{ROOT}"), original),
        (format!("mod/{ROOT}"), binder(&[(0, &base)], &[])),
    ];
    let w = World::new(ProjectType::DS3, &files.into_iter().collect()).opened();
    apply(&w, &analyse(&w, false, true));
    must_conflict(&w, &binder(&[(0, &base), (1, &external)], &[]));

    let path = w.folder.join(format!("project/{ROOT}"));
    fs::write(&path, binder(&[(0, &external), (1, &removed), (2, &external)], &[])).unwrap();
    assert!(w.save(SaveScope::All).failed.is_empty());
    let saved = archive(&fs::read(&path).unwrap());
    assert_eq!(saved.files.iter().map(|f| f.id).collect::<Vec<_>>(), [3_000_000, 3_000_002]);
    assert!(saved.files.iter().all(|f| f.bytes == external.to_bytes().unwrap()));
    undo(&w);
    assert!(w.save(SaveScope::All).failed.is_empty());
    let restored = archive(&fs::read(&path).unwrap());
    assert_eq!(restored.files.len(), 3);
    assert_eq!(restored.files[1].bytes, removed.to_bytes().unwrap());
    assert_eq!(restored.files[2].bytes, external.to_bytes().unwrap());
}

#[test]
fn merging_clips_protects_modified_and_new_members_at_the_time_of_saving() {
    let base = tae(vec![event(1, 1)]);
    let local = |clips: &[(i32, &[u8])]| binder(&[(0, &base)], clips);
    let files = [
        (format!("game/{ROOT}"), local(&[(20, b"original")])),
        (format!("project/{ROOT}"), local(&[(20, b"original")])),
        (format!("mod/{ROOT}"), local(&[(20, b"new"), (30, b"added")])),
    ];
    let w = World::new(ProjectType::DS3, &files.into_iter().collect()).opened();
    let plan = analyse(&w, true, false);
    let path = w.folder.join(format!("project/{ROOT}"));
    let changed = local(&[(20, b"their change")]);
    fs::write(&path, &changed).unwrap();
    apply(&w, &plan);
    must_conflict(&w, &changed);
    must_conflict(&w, &local(&[]));
    must_conflict(&w, &local(&[(20, b"original"), (30, b"their addition")]));
    let mut renamed = archive(&local(&[(20, b"original")]));
    renamed.files[1].name = Some("different.hkx".into());
    must_conflict(&w, &renamed.to_bytes().unwrap());

    fs::write(&path, local(&[(20, b"original"), (40, b"unrelated")])).unwrap();
    assert!(w.save(SaveScope::All).failed.is_empty());
    let saved = archive(&fs::read(&path).unwrap());
    assert_eq!(saved.files[1].bytes, b"new");
    assert_eq!(saved.files[2].bytes, b"added");
    assert_eq!(saved.files[3].bytes, b"unrelated");
}

#[test]
fn merged_clips_check_each_split_copy_and_retry_after_a_partial_save() {
    let base = tae(vec![event(1, 1)]);
    let main = binder(&[(0, &base)], &[(20, b"original")]);
    let split = "chr/c0000_a00_hi.anibnd.dcx";
    let copy = binder(&[], &[(20, b"split original")]);
    let files = [
        (format!("game/{ROOT}"), main.clone()),
        (format!("project/{ROOT}"), main),
        (format!("game/{split}"), copy.clone()),
        (format!("project/{split}"), copy.clone()),
        (format!("mod/{ROOT}"), binder(&[(0, &base)], &[(20, b"new")])),
    ];
    let w = World::new(ProjectType::DS3, &files.into_iter().collect()).opened();
    let plan = analyse(&w, true, false);
    apply(&w, &plan);
    source(&w, |s| assert_eq!(s.pending()[&20].binders.len(), 2));
    let main = w.folder.join(format!("project/{ROOT}"));
    let split = w.folder.join(format!("project/{split}"));
    let changed = binder(&[], &[(20, b"external")]);
    fs::write(&split, &changed).unwrap();
    let report = w.save(SaveScope::All);
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(w.unsaved(), [NAME]);
    assert_eq!(fs::read(&split).unwrap(), changed);
    assert_eq!(archive(&fs::read(&main).unwrap()).files[1].bytes, b"new");
    fs::write(&split, copy).unwrap();
    assert!(w.save(SaveScope::All).failed.is_empty());
    assert!(w.unsaved().is_empty());
    assert_eq!(archive(&fs::read(&split).unwrap()).files[0].bytes, b"new");
}

#[test]
fn recovery_uses_only_the_original_time_act_slots_and_keeps_other_live_changes() {
    let base = tae(vec![event(1, 1)]);
    let incoming = tae(vec![event(1, 2)]);
    let external = tae(vec![event(1, 3)]);
    let original = binder(&[(0, &base), (1, &base)], &[]);
    let files = [
        (format!("game/{ROOT}"), original.clone()),
        (format!("project/{ROOT}"), original),
        (format!("mod/{ROOT}"), binder(&[(0, &incoming)], &[])),
    ];
    let w = World::new(ProjectType::DS3, &files.into_iter().collect()).opened();
    apply(&w, &analyse(&w, false, true));
    let project = w.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let recovery = w.folder.join("recovery");
    project.redirect_writes(&recovery).unwrap();
    must_conflict(&w, &binder(&[(1, &external)], &[]));
    must_conflict(&w, &binder(&[(0, &external), (0, &external)], &[]));
    let current = binder(&[(0, &external), (1, &external), (2, &external)], &[]);
    let mut renamed = archive(&current);
    renamed.files[0].name = Some("moved/a000.tae".into());
    must_conflict(&w, &renamed.to_bytes().unwrap());
    renamed = archive(&current);
    renamed.files[1].name = Some("moved/a001.tae".into());
    must_conflict(&w, &renamed.to_bytes().unwrap());
    assert!(!recovery.join(ROOT).exists());

    let path = w.folder.join(format!("project/{ROOT}"));
    fs::write(&path, &current).unwrap();
    assert!(w.save(SaveScope::All).failed.is_empty());
    let saved = archive(&fs::read(recovery.join(ROOT)).unwrap());
    assert_eq!(saved.files.iter().map(|f| f.id).collect::<Vec<_>>(), [3_000_000, 3_000_002]);
    assert_eq!(saved.files[0].bytes, incoming.to_bytes().unwrap());
    assert_eq!(saved.files[1].bytes, external.to_bytes().unwrap());
    assert_eq!(fs::read(&path).unwrap(), current);
}

#[test]
fn recovery_keeps_unrelated_files_and_requires_the_same_animation_clip_in_each_binder() {
    let base = tae(vec![event(1, 1)]);
    let main = binder(&[(0, &base)], &[(20, b"original")]);
    let split = "chr/c0000_a00_hi.anibnd.dcx";
    let copy = binder(&[], &[(20, b"split original")]);
    let files = [
        (format!("game/{ROOT}"), main.clone()),
        (format!("project/{ROOT}"), main),
        (format!("game/{split}"), copy.clone()),
        (format!("project/{split}"), copy),
        (format!("mod/{ROOT}"), binder(&[(0, &base)], &[(20, b"new"), (30, b"added")])),
    ];
    let w = World::new(ProjectType::DS3, &files.into_iter().collect()).opened();
    apply(&w, &analyse(&w, true, false));
    let project = w.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let recovery = w.folder.join("recovery");
    project.redirect_writes(&recovery).unwrap();
    let paired = w.folder.join(format!("project/{split}"));
    let other = binder(&[], &[(20, b"external"), (40, b"unrelated")]);
    fs::write(&paired, &other).unwrap();
    let current = binder(&[(0, &base)], &[(20, b"changed")]);
    must_conflict(&w, &binder(&[(0, &base)], &[(20, b"changed"), (30, b"competing")]));
    must_conflict(&w, &binder(&[(0, &base)], &[]));
    must_conflict(&w, &binder(&[(0, &base)], &[(20, b"changed"), (20, b"duplicate")]));
    let mut renamed = archive(&current);
    renamed.files[1].name = Some("other/a000_000020.hkx".into());
    must_conflict(&w, &renamed.to_bytes().unwrap());
    let path = w.folder.join(format!("project/{ROOT}"));
    fs::write(&path, &current).unwrap();
    assert!(w.save(SaveScope::All).failed.is_empty());
    let saved = archive(&fs::read(recovery.join(ROOT)).unwrap());
    assert_eq!(saved.files[1].bytes, b"new");
    let second = archive(&fs::read(recovery.join(split)).unwrap());
    assert_eq!(second.files[0].bytes, b"new");
    assert_eq!(second.files.last().unwrap().bytes, b"unrelated");
    assert_eq!(fs::read(path).unwrap(), current);
    assert_eq!(fs::read(paired).unwrap(), other);
}

#[test]
fn a_new_time_act_can_fill_its_own_empty_slot() {
    let base = tae(vec![event(1, 1)]);
    let added = tae(vec![event(2, 2)]);
    let incoming = binder(&[(0, &base), (1, &added)], &[]);
    let mut slot = archive(&incoming);
    slot.files[1].bytes.clear();
    let local = slot.to_bytes().unwrap();
    let files = [
        (format!("game/{ROOT}"), local.clone()),
        (format!("project/{ROOT}"), local.clone()),
        (format!("mod/{ROOT}"), incoming),
    ];
    let w = World::new(ProjectType::DS3, &files.into_iter().collect()).opened();
    apply(&w, &analyse(&w, false, false));
    source(&w, |s| assert_eq!(s.entries().len(), 2));
    slot.files[1].name = Some("other.bin".into());
    must_conflict(&w, &slot.to_bytes().unwrap());
    must_conflict(&w, &binder(&[(0, &base), (1, &base)], &[]));

    let path = w.folder.join(format!("project/{ROOT}"));
    fs::write(&path, &local).unwrap();
    assert!(w.save(SaveScope::All).failed.is_empty());
    let saved = archive(&fs::read(&path).unwrap());
    assert_eq!(saved.files.len(), 2);
    assert_eq!(saved.files[1].bytes, added.to_bytes().unwrap());
}

#[test]
fn timing_and_content_combine_without_losing_the_event_or_animation_identity() {
    let base = tae(vec![event(1, 1), event(2, 2)]);
    let mut mine = base.clone();
    mine.animations[0].events[0].start_time = 1.5;
    mine.animations[0].events[1].parameter_bytes[0] = 23;
    let mut other = base.clone();
    other.animations[0].events[0].parameter_bytes[0] = 12;
    other.animations[0].events[1].end_time = Event::INFINITE_END;
    other.animations[0].anim_file_name = "incoming.hkx".into();
    other.id = 42;
    let w = world(&base, &mine, &other);
    let before = entry(&w, FILE);
    let animation = &before.time_act.as_ref().unwrap().animations[0];
    let uid = animation.uid;
    let event = animation.events[1].uid;
    let source = w.source(NAME);
    w.edit(|p| {
        TimeActViews::select_source(p, 0, source)?;
        TimeActViews::select_animation(p, 0, Some(uid))
    });
    let plan = analyse(&w, false, false);
    assert_eq!(plan["unresolved"], 0, "{plan}");
    let results = rows(&w, &plan);
    assert_eq!(results.len(), 4);
    let row = results.iter().find(|r| r["cells"][2].as_str().unwrap().contains("(timing)")).unwrap();
    let args = json!({"view":0,"run":plan["run"],"group":plan["groups"][0]["id"],"filter":"All"});
    let list = w.call("list/open", json!({"source":"tae/merge","args":args})).unwrap()["list"].clone();
    w.call("list/select", json!({"list":list,"rows":{"kind":"One","id":row["id"]},"mode":"Replace"})).unwrap();
    w.call("list/close", json!({"list":list})).unwrap();
    w.read(|p, _| assert_eq!(p.parts.get::<TimeActViews>().unwrap().get(0).unwrap().events(), &[event]));
    apply(&w, &plan);
    let merged = current(&w);
    let first = &merged.animations[0];
    assert_eq!(merged.id, 42);
    assert_eq!(first.anim_file_name, "incoming.hkx");
    assert_eq!((first.events[0].start_time, first.events[0].parameter_bytes[0]), (1.5, 12));
    assert!(first.events[1].is_infinite_end());
    assert_eq!(first.events[1].parameter_bytes[0], 23);
    w.read(|p, banks| {
        let (_, e, a, _) = banks.find_event(event).unwrap();
        assert_eq!((e.uid, a.uid), (before.uid, uid));
        assert_eq!(p.parts.get::<TimeActViews>().unwrap().get(0).unwrap().animation(), Some(uid));
    });
    undo(&w);
    assert_eq!(entry(&w, FILE).time_act, before.time_act);
    redo(&w);
    assert_eq!(current(&w), merged);
}

#[test]
fn insertion_anchors_keep_local_additions_first_and_map_only_referenced_groups() {
    let base = tae(vec![event(1, 1), event(2, 2), event(3, 3)]);
    let mut mine = tae(vec![event(1, 1), event(7, 7), event(2, 2), event(3, 3)]);
    mine.animations[0].event_groups = vec![group(17)];
    mine.animations[0].events[1].group = Some(0);
    let mut other = tae(vec![event(1, 1), event(7, 7), event(7, 7), event(8, 8), event(2, 2)]);
    other.animations[0].event_groups = vec![group(18), group(19)];
    other.animations[0].events[2].group = Some(1);
    other.animations[0].events[3].group = Some(1);
    let w = world(&base, &mine, &other);
    let before = entry(&w, FILE);
    let plan = analyse(&w, false, true);
    assert_eq!(plan["unresolved"], 0, "{plan}");
    apply(&w, &plan);
    let merged = current(&w);
    let anim = &merged.animations[0];
    assert_eq!(anim.events.iter().map(|e| e.event_type).collect::<Vec<_>>(), [1, 7, 7, 8, 2]);
    assert_eq!(anim.event_groups.iter().map(|g| g.group_type).collect::<Vec<_>>(), [17, 19]);
    assert_eq!(anim.events.iter().map(|e| e.group).collect::<Vec<_>>(), [None, Some(0), Some(1), Some(1), None]);
    undo(&w);
    assert_eq!(entry(&w, FILE).time_act, before.time_act);
    redo(&w);
    assert_eq!(current(&w), merged);
}

#[test]
fn different_groups_fall_back_to_an_explicit_body_choice_and_properties_stay_separate() {
    let mut base = tae(vec![event(1, 1)]);
    base.animations[0].event_groups.push(group(100));
    base.animations[0].events[0].group = Some(0);
    let mut mine = base.clone();
    mine.animations[0].event_groups[0].group_type = 101;
    let mut other = base.clone();
    other.animations[0].events[0].parameter_bytes[0] = 3;
    other.animations[0].anim_file_name = "theirs.hkx".into();
    let w = world(&base, &mine, &other);
    let plan = analyse(&w, false, true);
    assert_eq!(plan["unresolved"], 1, "{plan}");
    assert!(rows(&w, &plan).iter().any(|r| r["cells"][3] == "Groups_Changed"));
    choose(&w, &plan, "(events)", "Mine");
    apply(&w, &plan);
    let result = current(&w);
    let animation = &result.animations[0];
    assert_eq!(animation.event_groups[0].group_type, 101);
    assert_eq!(animation.events[0].parameter_bytes[0], 1);
    assert_eq!(animation.anim_file_name, "theirs.hkx");
}

#[test]
fn added_and_removed_time_acts_animations_and_pending_clips_share_one_undo() {
    let mut base = tae(vec![event(1, 1)]);
    base.animations.push(animation(30, vec![]));
    let mut other = tae(vec![event(1, 1)]);
    other.animations.insert(0, animation(10, vec![event(5, 5)]));
    let second = tae(vec![event(2, 2)]);
    let local = binder(&[(0, &base), (1, &second)], &[(20, b"old"), (30, b"keep")]);
    let incoming = binder(&[(0, &other), (2, &second)], &[(20, b"new"), (10, b"clip ten")]);
    let files = [
        (format!("game/{ROOT}"), local.clone()),
        (format!("project/{ROOT}"), local),
        (format!("mod/{ROOT}"), incoming),
    ];
    let w = World::new(ProjectType::DS3, &files.into_iter().collect());
    w.load();
    let plan = analyse(&w, false, true);
    assert!(!rows(&w, &plan).iter().any(|r| r["cells"][2].as_str().unwrap().contains("clip")));
    let plan = analyse(&w, true, true);
    assert_eq!(plan["unresolved"], 0, "{plan}");
    apply(&w, &plan);
    let check = || {
        source(&w, |s| {
            assert_eq!(s.entries().iter().map(|e| e.file.name.as_str()).collect::<Vec<_>>(), ["a000", "a002"]);
            assert_eq!(s.pending()[&20].bytes, b"new");
            assert_eq!(s.pending()[&10].bytes, b"clip ten");
            assert_eq!(s.pending().len(), 2);
            assert_eq!(s.pending()[&20].binders, std::slice::from_ref(&s.path));
        })
    };
    check();
    assert_eq!(current(&w).animations.iter().map(|a| a.id).collect::<Vec<_>>(), [10, 20]);
    undo(&w);
    source(&w, |s| {
        assert!(s.pending().is_empty());
        assert_eq!(s.entries()[1].file.name, "a001");
    });
    assert_eq!(current(&w).animations.iter().map(|a| a.id).collect::<Vec<_>>(), [20, 30]);
    redo(&w);
    check();
}

#[test]
fn loose_time_act_requires_a_selected_source_and_does_not_remove_siblings() {
    let base = tae(vec![event(1, 1)]);
    let other = tae(vec![event(1, 9)]);
    let files = [
        (format!("game/{ROOT}"), binder(&[(0, &base), (1, &base)], &[])),
        ("mod/a000.tae".into(), other.to_bytes().unwrap()),
    ];
    let w = World::new(ProjectType::DS3, &files.into_iter().collect()).opened();
    let args = json!({"view":0,"from":{"kind":"File","path":w.folder.join("mod/a000.tae")},"conflicts":"AskEach","removals":true});
    w.task("tae/merge/analyse", args.clone()).unwrap();
    assert!(state(&w)["notices"].to_string().contains("No_Selected_Source"));
    let uid = w.source(NAME);
    w.edit(|p| TimeActViews::select_source(p, 0, uid));
    w.task("tae/merge/analyse", args).unwrap();
    apply(&w, &state(&w));
    assert_eq!(current(&w).animations[0].events[0].parameter_bytes[0], 9);
    assert_eq!(source(&w, |s| s.entries().len()), 2);
}

#[test]
fn external_edit_after_analysis_skips_only_the_stale_animation() {
    let base = tae(vec![event(1, 1)]);
    let mut other = tae(vec![event(1, 9)]);
    other.animations.push(animation(30, vec![event(4, 4)]));
    let w = world(&base, &base, &other);
    let plan = analyse(&w, false, false);
    let uid = entry(&w, FILE).time_act.unwrap().animations[0].uid;
    w.edit(|p| {
        let delete = ed_tae::tae_edit::actions::DeleteAnimations::new(p, 0, uid)?;
        p.execute(history(0), Box::new(delete))
    });
    let result = apply(&w, &plan);
    assert_eq!(result["messages"].as_array().unwrap().len(), 2, "{result}");
    assert_eq!(current(&w).animations.iter().map(|a| a.id).collect::<Vec<_>>(), [30]);
    undo(&w);
    assert!(current(&w).animations.is_empty());
    undo(&w);
    assert_eq!(current(&w).animations[0].id, 20);
}

#[test]
fn unmatched_character_sources_and_split_binders_are_new_files_only() {
    let base = tae(vec![event(1, 1)]);
    let main = binder(&[(0, &base)], &[]);
    let split = binder(&[], &[(10, b"addition")]);
    let files = [
        (format!("game/{ROOT}"), main.clone()),
        ("mod/chr/c1234.anibnd.dcx".into(), main.clone()),
        ("mod/chr/c1234_a00_hi.anibnd.dcx".into(), split.clone()),
    ];
    let w = World::new(ProjectType::DS3, &files.into_iter().collect()).opened();
    let plan = analyse(&w, true, false);
    assert_eq!(plan["extras"].as_array().unwrap().len(), 2, "{plan}");
    let args = json!({"view":0,"run":plan["run"],"paths":plan["extras"]});
    w.task("tae/merge/add-files", args.clone()).unwrap();
    let source = w.source("c1234");
    ed_tae::tae_data::open_source(&w.cx(), source).unwrap();
    assert_eq!(w.read(|_, banks| banks.source(source).unwrap().entries().len()), 1);
    assert_eq!(std::fs::read(w.folder.join("project/chr/c1234.anibnd.dcx")).unwrap(), main);
    assert_eq!(std::fs::read(w.folder.join("project/chr/c1234_a00_hi.anibnd.dcx")).unwrap(), split);
    assert!(state(&w)["extras"].as_array().unwrap().is_empty());
    assert_eq!(w.task("tae/merge/add-files", args).unwrap()["messages"].as_array().unwrap().len(), 3);
}

#[test]
fn full_mod_handles_each_conflict_preserves_omissions_and_rejects_duplicate_ids() {
    let w = World::new(ProjectType::DS3, &Default::default());
    let base = tae(vec![event(1, 1), event(2, 2), event(3, 3)]);
    let mine = tae(vec![event(1, 11), event(2, 22), event(3, 3)]);
    let mut other = tae(vec![event(1, 12), event(2, 23)]);
    let base = base.to_bytes().unwrap();
    let mine = mine.to_bytes().unwrap();
    let merge = |other: &Tae| {
        let bytes = other.to_bytes().unwrap();
        let mods = [ModFile { name: "A", bytes: &mine }, ModFile { name: "B", bytes: &bytes }];
        let input = MergeInput { path: "a000.tae", vanilla: Some(&base), mods: &mods };
        TaeMerger.merge_with(&w.cx(), input, &mut |conflict| conflict.path.contains("event 2 "))
    };
    let result = merge(&other).unwrap();
    assert_eq!(result.conflicts.len(), 2);
    let merged = Tae::from_bytes(&result.bytes).unwrap();
    assert_eq!(merged.animations[0].events.iter().map(|e| e.parameter_bytes[0]).collect::<Vec<_>>(), [11, 23, 3]);
    other.animations.push(animation(20, vec![]));
    assert!(merge(&other).unwrap_err().message.contains("Duplicate_Animation"));
}
