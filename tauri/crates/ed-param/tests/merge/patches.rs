use super::*;

#[test]
fn patch_compatibility_follows_the_delta_patcher_game_filter_and_live_version() {
    let world = World::new("vanilla");
    let version = world.read(|_, banks| banks.primary.version());
    let old = DeltaPatch { param_version: 13001000, ..patch(Vec::new()) };
    assert_ne!(version, old.param_version);
    let other = DeltaPatch { project_type: ProjectType::ER.number(), param_version: version, ..patch(Vec::new()) };
    world.put("old.json", old.write().unwrap());
    world.put("other.json", other.write().unwrap());
    let list = || world.task::<Json>("param/merge/sources", Json::Null).unwrap();
    assert_eq!(list()["patches"], json!([{"name":"old","version":"1.30.0.1000","compatibility":"OtherVersion"}]));
    world.set(|s| s.ParamEditor_DeltaPatcher_Import_Display_All_Entries = true);
    let visible = list();
    assert_eq!(visible["patches"][1]["name"], "other");
    assert_eq!(visible["patches"][1]["compatibility"], "OtherGame");
}

#[test]
fn delta_export_checks_the_reviewed_patch_and_strategy_and_preserves_inputs() {
    let world = World::new("vanilla");
    let version = world.read(|_, banks| banks.primary.version());
    let patch = DeltaPatch { param_version: version, ..patch(Vec::new()) }.write().unwrap();
    for name in ["one.json", "two.json"] {
        world.put(name, &patch);
    }
    let args = json!({"kind":"Deltas","patches":["one","two"],"strategy":"StopOnConflict"});
    let id: Json = world.task("param/merge/analyse", args).unwrap();
    let review =
        |name: &str| world.task::<Json>("param/merge/review-export", json!({"id":id,"regulation":false,"name":name}));
    let export = |review: &Json, overwrite: bool| {
        world.task::<Json>(
            "param/merge/export",
            json!({"id":id,"regulation":false,"name":"merged","overwrite":overwrite,"review":review["id"]}),
        )
    };
    fs::rename(world.patches().join("one.json"), world.patches().join("moved.json")).unwrap();
    assert!(review("one").is_err());
    assert!(review("two").is_err());
    let fresh = review("merged").unwrap();
    assert_eq!(fresh["question"], Json::Null);
    world.put("merged.json", b"racing creator");
    assert!(export(&fresh, false).is_err());
    let old = review("merged").unwrap();
    assert!(old["question"].is_string());
    world.call::<Json>("param/merge/strategy", json!({"id":id,"strategy":"PreferLast"})).unwrap();
    assert!(export(&old, true).is_err());
    assert_eq!(fs::read(world.patches().join("merged.json")).unwrap(), b"racing creator");
    let accepted = review("merged").unwrap();
    export(&accepted, true).unwrap();
    assert!(export(&accepted, true).is_err());
    DeltaPatch::read(&fs::read(world.patches().join("merged.json")).unwrap()).unwrap();
    assert_eq!(fs::read(world.patches().join("two.json")).unwrap(), patch);
}

#[test]
fn merge_delta_commands_use_the_project_folder_and_reject_obsolete_choices() {
    let world = World::new("vanilla");
    let version = world.read(|_, banks| banks.primary.version());
    let delta = World::new("mine").export(ExportRows::Modified, false);
    let mut rows = delta.into_iter().filter(|delta| !delta.rows.is_empty());
    let (a, b) = (rows.next().unwrap(), rows.next().unwrap());
    let before = world.export(ExportRows::Modified, false);
    for (name, delta) in [("a", &a), ("b", &b)] {
        let patch = DeltaPatch { param_version: version, ..patch(vec![delta.clone()]) };
        world.put(&format!("{name}.json"), patch.write().unwrap());
    }
    let available: Json = world.task("param/merge/sources", Json::Null).unwrap();
    let version = ed_param::bank::version_text(version).unwrap_or_else(|| version.to_string());
    assert_eq!(
        available["patches"],
        json!([
            {"name":"a","version":version,"compatibility":"Compatible"},
            {"name":"b","version":version,"compatibility":"Compatible"}
        ])
    );
    let args = json!({"kind":"Deltas","patches":["a","b"],"strategy":"StopOnConflict"});
    let first: Json = world.task("param/merge/analyse", args.clone()).unwrap();
    let id: Json = world.task("param/merge/analyse", args).unwrap();
    assert!(world.task::<Json>("param/merge/import", json!({"id":first})).is_err());
    let output = json!({"id":id,"regulation":false,"name":"merged","overwrite":false});
    world.task::<Json>("param/merge/export", output.clone()).unwrap();
    assert!(world.task::<Json>("param/merge/export", output).is_err());
    let patch = DeltaPatch::read(&fs::read(world.patches().join("merged.json")).unwrap()).unwrap();
    assert_eq!(patch.params.len(), 2);
    world.task::<Json>("param/merge/import", json!({"id":id})).unwrap();
    let after = world.export(ExportRows::Modified, false);
    assert_ne!(before, after);
    world.edit(|project| project.undo(HISTORY).unwrap());
    assert_eq!(before, world.export(ExportRows::Modified, false));
}
