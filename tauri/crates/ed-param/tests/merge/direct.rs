use super::*;

fn query(id: &Json) -> Json {
    json!({ "id": id, "search": "", "first": 0, "count": 20, "unresolved": false })
}

#[test]
fn merge_exports_on_the_game_keeps_unknown_data_and_imports_in_one_step() {
    let world = World::of(&new(), &new());
    let reg = |weight, sell| {
        let rows = [(100, weight, sell), (200, 2., 20), (200, 2.5, 26), (250, 7., 7), (300, 3., 33)];
        regulation(NEW, &[("EquipParamAccessory", accessories(NEW, &rows))])
    };
    let one = world.write("one.bin", &reg(20., 12));
    let two = world.write("two.bin", &reg(13., 777));
    let args = json!({"kind":"Direct","sources":[one,two],"includeProject":false,"autoUpgrade":false,"strategy":"StopOnConflict"});
    let id = world.run("param/merge/analyse", args.clone()).unwrap();
    let state = world.call("param/merge/state", query(&id)).unwrap();
    assert_eq!(state["unresolved"], 1);
    assert_eq!(state["rows"][0]["conflict"]["field"], "weight");
    assert_eq!(state["rows"][0]["conflict"]["vanilla"], "9");
    let import = json!({"id":id});
    assert!(world.run("param/merge/import", import.clone()).is_err());
    let review = json!({"id":id,"name":world.folder.join("out.bin"),"regulation":true});
    assert!(world.run("param/merge/review-export", review.clone()).is_err());
    let manual = json!({"id":id,"index":0,"resolution":{"kind":"Manual","value":"16.5"}});
    world.call("param/merge/choose", json!({"id":id,"index":0,"resolution":{"kind":"UseEarlier"}})).unwrap();
    let ticket = world.run("param/merge/review-export", review).unwrap();
    world.call("param/merge/choose", manual).unwrap();
    let obsolete =
        json!({"id":id,"name":world.folder.join("out.bin"),"regulation":true,"overwrite":false,"review":ticket["id"]});
    assert!(world.run("param/merge/export", obsolete).is_err());
    assert!(!world.folder.join("out.bin").exists());
    assert_eq!(world.call("param/merge/state", query(&id)).unwrap()["unresolved"], 0);
    let export = |name: &str| {
        world.run(
            "param/merge/export",
            json!({"id":id,"name":world.folder.join(name),"regulation":true,"overwrite":true}),
        )
    };
    assert!(export("one.bin").is_err());
    assert!(export("game/regulation.bin").is_err());
    export("export/regulation.bin").unwrap();
    let bytes = world.file("export/regulation.bin");
    let context = world.read(|project, _| Context::of(project).unwrap());
    let merged = Regulation::read(&bytes, &context).unwrap();
    let base = Regulation::read(&new(), &context).unwrap();
    assert_eq!(base.files["EquipMtrlSetParam"], merged.files["EquipMtrlSetParam"]);
    assert_eq!(base.files["EquipParamGoods"], merged.files["EquipParamGoods"]);
    let values = |p: &Param| ["weight", "sellValue"].map(|f| p.value(0, p.column(f).unwrap()).unwrap());
    let changed = [Value::F32(16.5), Value::I32(777)];
    assert_eq!(values(&merged.params["EquipParamAccessory"]), changed);
    let project_values = || world.read(|_, banks| values(banks.primary.get("EquipParamAccessory").unwrap().param()));
    let before = project_values();
    assert_ne!(before, changed);
    let counts = world.run("param/merge/import", import.clone()).unwrap();
    assert_eq!(counts["changed"], 1);
    assert_eq!(project_values(), changed);
    assert!(world.run("param/merge/import", import).is_err());
    world.call("edit/undo", json!({"editor":"param","view":0})).unwrap();
    assert_eq!(project_values(), before);
    let again = world.run("param/merge/analyse", args).unwrap();
    world.rename("EquipParamAccessory");
    assert_eq!(world.call("param/merge/state", query(&again)).unwrap()["stale"], true);
    assert!(world.run("param/merge/import", json!({"id":again})).is_err());
    let previous = world.file("export/regulation.bin");
    let stale =
        json!({"id":again,"name":world.folder.join("export/regulation.bin"),"regulation":true,"overwrite":true});
    assert!(world.run("param/merge/export", stale).is_err());
    assert_eq!(world.file("export/regulation.bin"), previous);
}

#[test]
fn a_direct_regulation_export_cannot_inherit_an_unreviewed_binder_entry() {
    use ed_param::delta_patcher::{DeltaPatch, DeltaPatches, PatchFolder};

    let original = new();
    let world = World::of(&original, &original);
    world
        .host
        .edit_project(world.id, |project| {
            project.parts.insert(DeltaPatches::in_folder(PatchFolder::at(world.folder.join("patches"))));
            Ok(())
        })
        .unwrap();
    let rows = [(100, 13., 12), (200, 2., 20), (200, 2.5, 26), (250, 7., 7), (300, 3., 33)];
    let source = world.write("source.bin", &regulation(NEW, &[("EquipParamAccessory", accessories(NEW, &rows))]));
    let args = json!({"kind":"Direct", "sources":[source], "includeProject":true,
        "autoUpgrade":false,"strategy":"PreferLast"});
    let id = world.run("param/merge/analyse", args).unwrap();
    world.write("out.bin", b"previous export");
    let target = world.folder.join("out.bin");
    let ticket = world.run("param/merge/review-export", json!({"id":id,"name":target,"regulation":true})).unwrap();

    let (mut binder, _) = decrypt_regulation(&original, Game::Er, &ReadOptions::default()).unwrap();
    binder.files.push(BinderFile {
        id: 999,
        name: Some("extra.bin".into()),
        bytes: b"not reviewed".to_vec(),
        ..BinderFile::default()
    });
    world.write("game/regulation.bin", &encrypted(&binder));
    let export = json!({"id":id,"name":target,"regulation":true,"overwrite":true,"review":ticket["id"]});
    assert_eq!(world.run("param/merge/export", export).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(world.file("out.bin"), b"previous export");

    // A delta contains only the reviewed edits and does not copy members of the game binder.
    let delta = json!({"id":id,"name":"reviewed","regulation":false,"overwrite":false});
    world.run("param/merge/export", delta).unwrap();
    let patch = DeltaPatch::read(&world.file("patches/reviewed.json")).unwrap();
    assert_eq!(patch.params[0].name, "EquipParamAccessory");

    // A regulation built from two delta patches also relies on the game's param bank.
    fs::copy(world.folder.join("patches/reviewed.json"), world.folder.join("patches/copy.json")).unwrap();
    let args = json!({"kind":"Deltas","patches":["reviewed","copy"],"strategy":"StopOnConflict"});
    let id = world.run("param/merge/analyse", args).unwrap();
    let review = |name: &str| {
        world.run("param/merge/review-export", json!({"id":id,"name":world.folder.join(name),"regulation":true}))
    };
    review("out.bin").unwrap();
    let system = "game/param/systemparam/systemparam.parambnd.dcx";
    assert_eq!(review(system).unwrap_err().code, ErrorCode::Invalid);
}

#[test]
fn a_reviewed_export_protects_source_names_and_only_replaces_the_reviewed_regulation() {
    let game_system = "game/param/systemparam/systemparam.parambnd.dcx";
    let project_system = "project/param/systemparam/systemparam.parambnd.dcx";
    let system = system();
    let world = World::with(
        ProjectType::ER,
        &[
            ("game/regulation.bin", &new()),
            ("project/regulation.bin", &new()),
            (game_system, &system),
            (project_system, &system),
        ],
    );
    let incoming = [(100, 13., 12), (200, 2., 20), (200, 2.5, 26), (250, 7., 7), (300, 3., 33)];
    let source = world.write("in.bin", &regulation(NEW, &[("EquipParamAccessory", accessories(NEW, &incoming))]));
    let args =
        json!({"kind":"Direct","sources":[source],"includeProject":true,"autoUpgrade":false,"strategy":"PreferLast"});
    let id = world.run("param/merge/analyse", args).unwrap();
    let review = |name: &str| {
        world.run("param/merge/review-export", json!({"id":id,"name":world.folder.join(name),"regulation":true}))
    };
    let export = |name: &str, review: &Json, overwrite: bool| {
        world.run(
            "param/merge/export",
            json!({"id":id,"name":world.folder.join(name),"regulation":true,"overwrite":overwrite,"review":review["id"]}),
        )
    };
    fs::rename(world.folder.join("in.bin"), world.folder.join("moved.bin")).unwrap();
    for path in ["in.bin", "IN.bin", "game/regulation.bin", "project/regulation.bin", game_system, project_system] {
        assert!(review(path).is_err(), "{path}");
        assert!(export(path, &Json::Null, true).is_err(), "{path}");
    }
    assert_eq!(world.file(game_system), system);
    assert_eq!(world.file(project_system), system);
    assert!(!world.folder.join("in.bin").exists());

    let name = "nested/output.bin";
    let fresh = review(name).unwrap();
    assert_eq!(fresh["question"], Json::Null);
    assert!(!world.folder.join("nested").exists());
    export(name, &fresh, false).unwrap();
    let expected = world.file(name);
    assert!(!expected.is_empty());
    assert!(export(name, &Json::Null, true).is_err());

    let absent = "nested/new.bin";
    let ticket = review(absent).unwrap();
    fs::rename(world.folder.join("nested"), world.folder.join("previous")).unwrap();
    fs::create_dir(world.folder.join("nested")).unwrap();
    assert!(export(absent, &ticket, false).is_err());
    assert!(!world.folder.join(absent).exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        let alias = world.folder.join("alias");
        symlink("previous", &alias).unwrap();
        let linked = "alias/new.bin";
        let ticket = review(linked).unwrap();
        fs::rename(&alias, world.folder.join("old-alias")).unwrap();
        symlink("nested", &alias).unwrap();
        assert!(export(linked, &ticket, false).is_err());
        assert!(!world.folder.join(linked).exists());
        assert!(!world.folder.join("previous/new.bin").exists());
    }

    world.write(name, b"before");
    let old = review(name).unwrap();
    assert!(old["question"].is_string());
    let file = fs::File::options().write(true).open(world.folder.join(name)).unwrap();
    let modified = file.metadata().unwrap().modified().unwrap();
    world.write(name, b"edited");
    file.set_modified(modified).unwrap();
    drop(file);
    assert!(export(name, &old, true).is_err());
    assert_eq!(world.file(name), b"edited");

    let wrong = review(name).unwrap();
    assert!(export("other.bin", &wrong, true).is_err());
    assert!(!world.folder.join("other.bin").exists());
    let earlier = review(name).unwrap();
    let current = review(name).unwrap();
    assert!(export(name, &earlier, true).is_err());
    export(name, &current, true).unwrap();
    assert_eq!(world.file(name), expected);
    assert!(export(name, &current, true).is_err());
}

#[test]
fn keeping_a_row_deleted_in_the_project_restores_its_vanilla_fields_on_import() {
    const PARAM: &str = "EquipParamAccessory";
    let project = [(200, 2., 20), (200, 2.5, 26), (250, 7., 7), (300, 3., 33)];
    let reg = |rows: Rows| regulation(NEW, &[(PARAM, accessories(NEW, rows))]);
    let world = World::of(&new(), &reg(&project));
    // Only the weight differs from vanilla. The retained row must also recover sellValue 12,
    // which is absent in the sparse delta and differs from the current first row's value of 20.
    let source = world.write("keep.bin", &reg(&[(100, 13., 12), project[0], project[1], project[2], project[3]]));
    let args = json!({"kind":"Direct", "sources":[source], "includeProject":true,
        "autoUpgrade":false,"strategy":"PreferLast"});
    let id = world.run("param/merge/analyse", args).unwrap();
    let state = world.call("param/merge/state", query(&id)).unwrap();
    assert_eq!(state["rows"][0]["conflict"]["kind"], "RowState");
    let output = "export/regulation.bin";
    world
        .run(
            "param/merge/export",
            json!({"id":id,"name":world.folder.join(output),"regulation":true,"overwrite":false}),
        )
        .unwrap();
    let context = world.read(|project, _| Context::of(project).unwrap());
    let merged = Regulation::read(&world.file(output), &context).unwrap();
    let fields = |param: &Param, row| {
        ["weight", "sellValue"].map(|field| param.value(row, param.column(field).unwrap()).unwrap())
    };
    let expected = fields(&merged.params[PARAM], 0);
    assert_eq!(expected, [Value::F32(13.), Value::I32(12)]);
    let values = || {
        world.read(|_, banks| {
            let doc = banks.primary.get(PARAM).unwrap();
            let row = doc.rows_with_id(100).next()?;
            Some(fields(doc.param(), row))
        })
    };
    assert_eq!(values(), None);
    let counts = world.run("param/merge/import", json!({"id": id})).unwrap();
    assert_eq!(counts["added"], 1);
    assert_eq!(values().as_ref(), Some(&expected));
    world.call("edit/undo", json!({"editor":"param","view":0})).unwrap();
    assert_eq!(values(), None);
    world.call("edit/redo", json!({"editor":"param","view":0})).unwrap();
    assert_eq!(values(), Some(expected));
}

#[test]
fn keeping_a_duplicate_occurrence_works_after_deleting_every_project_row() {
    const PARAM: &str = "EquipParamAccessory";
    let world = World::of(&new(), &new());
    let rows = world.read(|_, banks| banks.primary.get(PARAM).unwrap().rows().to_vec());
    world.call("param/row/delete", json!({"view":0,"rows":rows})).unwrap();
    let project = || world.read(|_, banks| rows_of(banks.primary.get(PARAM).unwrap().param()));
    assert!(project().is_empty());
    let incoming = [(100, 9., 12), (200, 2., 20), (200, 17., 26), (250, 7., 7), (300, 3., 33)];
    let source = world.write("keep-second.bin", &regulation(NEW, &[(PARAM, accessories(NEW, &incoming))]));
    let args = json!({"kind":"Direct", "sources":[source], "includeProject":true,
        "autoUpgrade":false,"strategy":"PreferLast"});
    let id = world.run("param/merge/analyse", args).unwrap();
    let counts = world.run("param/merge/import", json!({"id": id})).unwrap();
    assert_eq!(counts["added"], 1);
    assert_eq!(project(), [incoming[2]]);
    world.call("edit/undo", json!({"editor":"param","view":0})).unwrap();
    assert!(project().is_empty());
    world.call("edit/undo", json!({"editor":"param","view":0})).unwrap();
    assert_eq!(project(), [(100, 9., 12), (200, 2., 20), (200, 2.5, 26), (250, 7., 7), (300, 3., 33)]);
}

#[test]
fn direct_merge_needs_a_chain_and_upgrades_only_when_requested() {
    let world = World::of(&new(), &new());
    let source = world.write("older_mod.bin", &modded());
    let args = |auto| json!({"kind":"Direct","sources":[source],"includeProject":true,"autoUpgrade":auto,"strategy":"PreferLast"});
    assert!(world.run("param/merge/analyse", args(true)).is_err());
    world.make_diffs();
    assert!(world.run("param/merge/analyse", args(false)).is_err());
    let id = world.run("param/merge/analyse", args(true)).unwrap();
    let state = world.call("param/merge/state", query(&id)).unwrap();
    let original = world.file("project/regulation.bin");
    let export = json!({"id":id,"name":world.folder.join("project/regulation.bin"),"regulation":true,"overwrite":true});
    assert!(world.run("param/merge/export", export).is_err());
    assert_eq!(world.file("project/regulation.bin"), original);
    assert_eq!(state["sources"][1]["upgraded"], true);
    assert_eq!(state["unresolved"], 0);
    assert!(state["warnings"].as_array().unwrap().len() >= 2);
    world.run("param/merge/import", json!({"id":id})).unwrap();
    world.read(|_, banks| {
        let param = banks.primary.get("EquipParamAccessory").unwrap().param();
        assert_eq!(param.value(0, param.column("weight").unwrap()).unwrap(), Value::F32(5.));
        assert_eq!(param.value(0, param.column("sellValue").unwrap()).unwrap(), Value::I32(12));
        assert_eq!(param.value(2, param.column("sellValue").unwrap()).unwrap(), Value::I32(99));
        assert!(param.contains_row(400));
    });
}
