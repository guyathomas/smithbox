#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/lists", ed_maptools::lists::register);
}

mod support;
use sb_assets::{Enfl, EnflEntry};
use sb_containers::{binder::FileFlags, BinderFile, Bnd4};
use sb_contract::{ProjectType, SaveScope, TaskContext};
use sb_io::SoulsFile;
use sb_mapfiles::Aith;
use sb_msb::ac6::{
    parts::{Part, PartData},
    MapFile,
};
use sb_msb::Entry;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use support::{World, MAP, OTHER};

fn write(root: &Path, path: &str, bytes: impl AsRef<[u8]>) {
    let file = root.join(path.trim_start_matches('/'));
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, bytes).unwrap();
}

fn open(w: &World, kind: &str, path: &str) -> Value {
    w.call("map/lists/open", json!({"kind":kind,"path":path}))
}
fn show(w: &World, doc: &Value) -> Value {
    w.call("map/lists/show", json!({"doc":doc,"count":100,"raw":true}))
}
fn stamp(w: &World, doc: &Value) -> Value {
    json!({"doc":doc,"version":show(w,doc)["version"]})
}
fn edit(w: &World, doc: &Value, change: Value) {
    w.call("map/lists/edit", json!({"view":0,"target":stamp(w,doc),"change":change}));
}

#[test]
fn locator_paths_and_load_list_history_are_shared_with_the_editor() {
    let path = "/other/default.loadlist";
    let w = World::with_project(ProjectType::ER, |root| write(root, path, b"map:/alpha   #note\r\n#map:/beta\r\n"));
    let files = || w.call("map/lists/files", json!({"kind":"Load"}));
    assert_eq!(files()[0]["path"], path);
    for invalid in ["/other/missing.loadlist", "/map/mapstudio/m10_00_00_00.msb.dcx", "../project.json"] {
        assert!(w.try_call("map/lists/open", json!({"kind":"Load","path":invalid})).is_err());
    }
    let doc = open(&w, "Load", path);
    assert_eq!(doc, open(&w, "Load", path));
    assert_eq!(show(&w, &doc)["default_path"], "map:/MapStudio/");
    let old = stamp(&w, &doc);
    edit(&w, &doc, json!({"Enable":{"row":1,"enabled":true}}));
    assert_eq!(show(&w, &doc)["rows"][1]["path"], "map:/beta");
    assert_eq!(files()[0]["dirty"], true);
    assert!(w
        .try_call("map/lists/edit", json!({"view":0,"target":old,"change":{"Remove":{"row":0,"map":null}}}))
        .is_err());
    assert!(w.try_call("map/lists/save", old).is_err());
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(files()[0]["dirty"], false);
    w.call("edit/redo", json!({"editor":"map","view":0}));
    let disk = w.folder.join("project/other/default.loadlist");
    w.call("map/save", json!({"maps":[MAP]}));
    assert_eq!(fs::read(&disk).unwrap(), b"map:/alpha   #note\r\n#map:/beta\r\n");
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let report = w.host.shared.editor("map").unwrap().save(&cx, SaveScope::All).unwrap();
    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(fs::read(&disk).unwrap(), b"map:/alpha   #note\r\nmap:/beta\r\n");
    assert_eq!(files()[0]["dirty"], false);
    edit(&w, &doc, json!({"Raw":{"value":"#test\nmap:/gamma"}}));
    w.call("map/lists/revert", stamp(&w, &doc));
    assert_eq!(show(&w, &doc)["text"], "map:/alpha   #note\nmap:/beta\n");
    assert!(!show(&w, &doc)["dirty"].as_bool().unwrap());
}

#[test]
fn an_existing_list_keeps_external_edits_and_stays_dirty_until_retried() {
    use sb_project::vfs::{ProjectFiles, WriteCheck};

    let path = "/other/default.loadlist";
    let original = b"#map:/alpha\r\n";
    let external = b"#map:/bravo\r\n";
    let w = World::with_project(ProjectType::ER, |root| write(root, path, original));
    let doc = open(&w, "Load", path);
    edit(&w, &doc, json!({"Enable":{"row":0,"enabled":true}}));
    let disk = w.folder.join(format!("project{path}"));
    let check = || {
        let report = w.call("map/lists/save", stamp(&w, &doc));
        assert_eq!(report["failed"][0]["error"]["code"], "Conflict", "{report}");
        assert_eq!(fs::read(&disk).unwrap(), external);
        assert!(!disk.with_extension("loadlist.prev").exists());
        assert_eq!(show(&w, &doc)["dirty"], true);
    };
    // Changed since loading, even though the encoded length is unchanged.
    fs::write(&disk, external).unwrap();
    check();

    // Changed after comparing the original, while the file checker is running.
    fs::write(&disk, original).unwrap();
    let outside = disk.clone();
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let files = cx.read(|p| Ok(p.parts.get::<ProjectFiles>()?.clone())).unwrap();
    files.before_checked_write(move |_, check| {
        assert!(matches!(check, WriteCheck::Edit));
        fs::write(&outside, external)?;
        Ok(())
    });
    check();
    files.before_write(|_| Ok(()));
    fs::write(&disk, original).unwrap();
    assert_eq!(w.call("map/lists/save", stamp(&w, &doc))["failed"], json!([]));
    assert_eq!(fs::read(disk).unwrap(), b"map:/alpha\r\n");
    assert_eq!(show(&w, &doc)["dirty"], false);
}

#[test]
fn a_list_save_records_the_exact_written_revision_while_a_new_edit_remains_open() {
    use sb_project::vfs::ProjectFiles;
    use std::sync::{mpsc::channel, Mutex};
    use std::time::Duration;

    let path = "/other/default.loadlist";
    let w = World::with_project(ProjectType::ER, |root| write(root, path, b"#map:/alpha\r\n#map:/beta\r\n"));
    let doc = open(&w, "Load", path);
    edit(&w, &doc, json!({"Enable":{"row":0,"enabled":true}}));
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let files = cx.read(|p| Ok(p.parts.get::<ProjectFiles>()?.clone())).unwrap();
    let (entered, pending) = channel();
    let (resume, wait) = channel();
    let wait = Mutex::new(wait);
    let timeout = Duration::from_secs(60);
    files.before_write(move |_| {
        entered.send(()).unwrap();
        wait.lock().unwrap().recv_timeout(timeout).unwrap();
        Ok(())
    });
    std::thread::scope(|scope| {
        let saving = scope.spawn(|| w.call("map/lists/save", stamp(&w, &doc)));
        pending.recv_timeout(timeout).unwrap();
        edit(&w, &doc, json!({"Enable":{"row":1,"enabled":true}}));
        resume.send(()).unwrap();
        assert_eq!(saving.join().unwrap()["failed"], json!([]));
    });
    files.before_write(|_| Ok(()));
    let disk = w.folder.join(format!("project{path}"));
    assert_eq!(fs::read(&disk).unwrap(), b"map:/alpha\r\n#map:/beta\r\n");
    assert_eq!(show(&w, &doc)["dirty"], true);
    let group = json!({"kind":"Load","revisions":[stamp(&w,&doc)]});
    assert_eq!(w.call("map/lists/save-kind", group)["failed"], json!([]));
    assert_eq!(fs::read(disk).unwrap(), b"map:/alpha\r\nmap:/beta\r\n");
    assert_eq!(show(&w, &doc)["dirty"], false);
}

fn enfl(path: &str, value: i64) -> Vec<u8> {
    Enfl { strings: vec![path.into()], struct2s: vec![EnflEntry { unk1: value }], ..Default::default() }
        .to_bytes()
        .unwrap()
}

#[test]
fn entry_file_import_uses_original_spelling_lossless_values_and_open_lists_first() {
    let path = "/map/entryfilelist/e10000999.entryfilelist";
    let other = "/map/entryfilelist/e1044500010.entryfilelist";
    let w = World::with_project(ProjectType::ER, |root| {
        write(root, path, enfl("map:/alpha", 1));
        write(root, "/map/entryfilelist/e10001000.entryfilelist", enfl("map:/beta", 2));
        write(root, other, enfl("map:/BETA", i64::MIN + 7));
    });
    w.open(&[MAP]);
    let doc = open(&w, "Entry", path);
    assert_eq!(show(&w, &doc)["owner"]["default"], true);
    let source = open(&w, "Entry", other);
    assert_eq!(show(&w, &source)["owner"]["map"], OTHER);
    let import = |name: &str, blank: bool| {
        w.try_call("map/lists/import", json!({"view":0,"target":stamp(&w,&doc),"path":name,"blank":blank}))
    };
    assert!(import("map:/ALPHA", true).is_err());
    assert!(import("map:/missing", false).is_err());
    assert_eq!(import("MAP:/beta", false).unwrap(), "e1044500010.entryfilelist");
    assert_eq!(show(&w, &doc)["rows"][1]["path"], "map:/BETA");
    assert_eq!(show(&w, &doc)["rows"][1]["value"], (i64::MIN + 7).to_string());
    import("map:/new", true).unwrap();
    let create = |name: &str| w.try_call("map/lists/create", json!({"Entry":{"source":stamp(&w,&doc),"name":name}}));
    for bad in ["../hello", "foo", "e", "i12_3_4", "e10000999"] {
        assert!(create(bad).is_err(), "{bad}")
    }
    let new = create("i10000123").unwrap();
    let target = w.folder.join("project/map/entryfilelist/i10000123.entryfilelist");
    assert!(!target.exists());
    assert!(create("i10000123").is_err());
    let report = w.call("map/lists/save", stamp(&w, &new));
    assert_eq!(report["failed"], json!([]));
    let saved = Enfl::from_bytes(&fs::read(&target).unwrap()).unwrap();
    let values: std::collections::HashMap<_, _> =
        saved.strings.into_iter().zip(saved.struct2s.into_iter().map(|e| e.unk1)).collect();
    assert_eq!(values["map:/BETA"], i64::MIN + 7);
    assert_eq!(values["map:/new"], 0);
    let doomed = create("i10000456").unwrap();
    let path = w.folder.join("project/map/entryfilelist/i10000456.entryfilelist");
    fs::write(&path, b"another editor").unwrap();
    let report = w.call("map/lists/save", stamp(&w, &doomed));
    assert_eq!(report["failed"].as_array().unwrap().len(), 1);
    assert_eq!(fs::read(&path).unwrap(), b"another editor");
    w.call("map/lists/revert", stamp(&w, &doomed));
    assert!(w.try_call("map/lists/show", json!({"doc":doomed,"count":1})).is_err());
}

#[test]
fn a_list_created_by_another_writer_during_save_is_not_replaced() {
    use sb_project::vfs::ProjectFiles;
    use std::io::Write;

    let source = "/map/entryfilelist/e10000999.entryfilelist";
    let target = "/map/entryfilelist/i10000456.entryfilelist";
    let original = enfl("map:/alpha", 1);
    let w = World::with_project(ProjectType::ER, |root| write(root, source, &original));
    let doc = open(&w, "Entry", source);
    let new = w.call("map/lists/create", json!({"Entry":{"source":stamp(&w,&doc),"name":"i10000456"}}));
    let path = w.folder.join(format!("project{target}"));
    let outside = path.clone();
    let cx = TaskContext::detached(&w.host, Some(w.id));
    cx.read(|project| {
        project.parts.get::<ProjectFiles>()?.before_write(move |writes| {
            assert_eq!(writes.len(), 1);
            assert_eq!(writes[0].0.as_str(), target);
            // The name passed the initial check and the new list is already encoded.
            std::thread::scope(|scope| {
                scope.spawn(|| fs::File::create_new(&outside)?.write_all(b"other writer")).join().unwrap()
            })?;
            Ok(())
        });
        Ok(())
    })
    .unwrap();
    let report = w.call("map/lists/save-kind", json!({"kind":"Entry","revisions":[stamp(&w,&new)]}));
    assert_eq!(report["failed"].as_array().unwrap().len(), 1);
    assert_eq!(fs::read(path).unwrap(), b"other writer");
    assert_eq!(fs::read(w.folder.join(format!("project{source}"))).unwrap(), original);
    let retained = show(&w, &new);
    assert_eq!(retained["dirty"], true);
    assert_eq!(retained["new"], true);
    assert_eq!(retained["rows"][0]["path"], "map:/alpha");
}

fn ac6_map() -> Vec<u8> {
    let mut msb = MapFile::default();
    for (i, (class, token)) in [("Enemy", 5), ("Enemy", -1), ("Enemy", 5), ("DummyEnemy", 6)].into_iter().enumerate() {
        let mut part = Part::new_of(Part::KINDS.iter().position(|k| k.name == class).unwrap());
        part.name = format!("c1000_{i:04}");
        match &mut part.data {
            PartData::Enemy(e) | PartData::DummyEnemy(e) => e.parts_token_param_id = token,
            _ => unreachable!(),
        }
        msb.parts.entries.push(part);
    }
    msb.to_bytes().unwrap()
}

#[test]
fn ac6_generators_use_open_maps_and_do_not_count_dummy_enemies_for_threads() {
    let path = "/map/partstokenidlist/list.ptidlbnd";
    let threads = "/map/aithreadinfo/0012.aith.dcx";
    let w = World::with_project(ProjectType::AC6, |root| {
        let mut bnd = Bnd4::default();
        bnd.files.push(BinderFile::new(FileFlags::FLAG1, 0, Some(format!(r"X:\{MAP}.ptidl")), b"1\n".to_vec()));
        write(root, path, bnd.to_bytes().unwrap());
        write(root, threads, Aith::default().to_bytes().unwrap());
        write(root, &format!("/map/mapstudio/{MAP}.msb.dcx"), ac6_map());
    });
    let token = open(&w, "Tokens", path);
    let doc = open(&w, "Threads", threads);
    edit(&w, &doc, json!({"AddMap":{"map":MAP,"block":54}}));
    let generate = json!({"Generate":{"map":null}});
    assert!(w.try_call("map/lists/edit", json!({"view":0,"target":stamp(&w,&doc),"change":generate})).is_err());
    assert_eq!(w.call("map/lists/save", stamp(&w, &doc))["failed"].as_array().unwrap().len(), 1);
    w.open(&[MAP]);
    edit(&w, &token, json!({"RemoveMap":{"map":MAP}}));
    edit(&w, &token, json!({"AddMap":{"map":MAP,"block":0}}));
    assert_eq!(show(&w, &token)["maps"][0]["matches"], true);
    edit(&w, &token, json!({"AddToken":{"map":MAP,"at":1,"id":77}}));
    let modified = show(&w, &token);
    assert_eq!(modified["rows"][1]["id"], 77);
    assert_eq!(modified["rows"][1]["param_loaded"], false);
    assert_eq!(modified["maps"][0]["matches"], false);
    edit(&w, &token, json!({"Generate":{"map":MAP}}));
    let page = show(&w, &token);
    assert_eq!(page["maps"][0]["matches"], true);
    assert_eq!(
        page["rows"].as_array().unwrap().iter().map(|v| v["id"].as_i64().unwrap()).collect::<Vec<_>>(),
        [5, 5, 6]
    );
    assert_eq!(page["rows"][2]["enemy"]["name"], "c1000_0003");
    edit(&w, &doc, generate);
    assert_eq!(show(&w, &doc)["maps"][0]["matches"], true);
    assert_eq!(show(&w, &doc)["total"], 3);
    edit(&w, &doc, json!({"Thread":{"row":1,"index":12,"slots":[4,5,11]}}));
    assert_eq!(show(&w, &doc)["maps"][0]["matches"], false);
    assert!(w
        .try_call(
            "map/lists/edit",
            json!({"view":0,"target":stamp(&w,&doc),"change":{"Thread":{"row":1,"index":0,"slots":[5,6,12]}}})
        )
        .is_err());
    for d in [&doc, &token] {
        assert_eq!(w.call("map/lists/save", stamp(&w, d))["failed"], json!([]))
    }
    let bytes = fs::read(w.folder.join("project/map/aithreadinfo/0012.aith.dcx")).unwrap();
    let saved = Aith::from_bytes(&bytes).unwrap();
    assert_eq!(saved.entries[1].block_index(), 54);
    assert_eq!(saved.entries[1].slot12, 11);
    let data = fs::read(w.folder.join("project/map/partstokenidlist/list.ptidlbnd")).unwrap();
    assert_eq!(Bnd4::from_bytes(&data).unwrap().files[0].bytes, b"5\n5\n6\n");
}

#[test]
fn undo_across_two_views_must_follow_the_edit_order() {
    let path = "/other/default.loadlist";
    let w = World::with_project(ProjectType::ER, |root| write(root, path, b"map:/a\n"));
    let doc = open(&w, "Load", path);
    edit(&w, &doc, json!({"Raw":{"value":"map:/first"}}));
    let other = w.call("map/open-view", Value::Null);
    w.call("map/lists/edit", json!({"view":other,"target":stamp(&w,&doc),"change":{"Raw":{"value":"map:/second"}}}));
    let undo = |view: Value| w.try_call("edit/undo", json!({"editor":"map","view":view}));
    assert!(undo(json!(0)).is_err());
    assert_eq!(show(&w, &doc)["text"], "map:/second");
    undo(other).unwrap();
    assert_eq!(show(&w, &doc)["text"], "map:/first");
    undo(json!(0)).unwrap();
    assert_eq!(show(&w, &doc)["text"], "map:/a\n");
}
