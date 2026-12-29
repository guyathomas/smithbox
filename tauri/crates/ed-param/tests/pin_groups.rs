//! Real project directories and the JSON used by ParamPinGroups.cs.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_param::edit_core::ParamViews;
use sb_contract::*;
use sb_core::app_host::{self, Projects};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{english, ProjectFiles};
use sb_settings::Settings;
use serde_json::{json, Value as Json};

#[test]
fn bindings() {
    assert_bindings("ed-param/pin_groups", ed_param::pin_groups::register);
}

struct World {
    host: Arc<Host>,
    id: ProjectId,
    root: PathBuf,
}

impl World {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("pin-groups-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let root = std::env::temp_dir().join(name);
        for folder in ["project", "game"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        ed_param::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &root.join("settings"));
        let descriptor = Descriptor {
            project_guid: "pins".to_owned(),
            project_type: ProjectType::SDT,
            project_path: root.join("project").display().to_string(),
            data_path: root.join("game").display().to_string(),
            enable_param_editor: true,
            pinned_params: vec!["NpcParam".to_owned(), "防具".to_owned()],
            pinned_rows: [("EquipParamWeapon".to_owned(), vec![100, -1]), ("Empty".to_owned(), vec![])].into(),
            pinned_fields: [("NpcParam".to_owned(), vec!["weight".to_owned(), "sortId".to_owned()])].into(),
            ..Descriptor::default()
        };
        host.shared.update(|projects: &mut Projects| projects.list.push(Arc::new(descriptor.clone())));
        let id = host
            .add_project(|project| {
                let settings = project.shared.get::<Settings>();
                let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
                project.parts.insert(model.files.clone());
                project.parts.insert(model);
                project.parts.insert(ParamViews::default());
                Ok(())
            })
            .unwrap();
        Self { host, id, root }
    }

    fn group(&self, name: &str) -> PathBuf {
        self.root.join("project/.smithbox/Workflow/Pin Groups").join(name)
    }

    fn pins(&self) -> Arc<Descriptor> {
        TaskContext::detached(&self.host, Some(self.id)).read(app_host::descriptor).unwrap()
    }

    fn call(&self, command: &str, args: Json) -> Result<Json> {
        let name = format!("param/pin-groups/{command}");
        let answer = self.host.call(Call { name, project: Some(self.id), args })?;
        let answer = if command == "clear" {
            answer
        } else {
            let task: TaskId = serde_json::from_str(&answer.into_json()?).unwrap();
            self.host.shared.tasks().wait(task)?
        };
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    fn confirm(&self, review: &Json, action: &str) -> Result<Json> {
        self.call("confirm", json!({ "review": review, "action": action }))
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn folders_and_json_round_trip_each_kind_without_changing_the_others() {
    let world = World::new();
    let original = world.pins();
    for (kind, expected) in [
        ("Params", json!(["NpcParam", "防具"])),
        ("Rows", json!({"EquipParamWeapon":[100,-1], "Empty":[]})),
        ("Fields", json!({"NpcParam":["weight", "sortId"]})),
    ] {
        let list = || world.call("list", json!({"kind":kind})).unwrap();
        let path = world.group(&format!("{kind}/Bosses.v2.json"));
        assert_eq!(list(), json!([]));
        assert!(!path.parent().unwrap().exists());
        let group = json!({"kind":kind, "name":"Bosses.v2"});
        assert!(world.call("create", group.clone()).unwrap().is_null());
        assert_eq!(list(), json!(["Bosses.v2"]));
        let value: Json = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(value, json!({"Name":"Bosses.v2","Pins":expected}));
        world.call("clear", json!({"kind":kind})).unwrap();
        let view = world.call("preview", group.clone()).unwrap();
        assert!(view["problem"].is_null());
        match kind {
            "Params" => {
                assert!(world.pins().pinned_params.is_empty());
                assert_eq!(view["sections"], json!([{"param":null, "pins":["NpcParam","防具"]}]));
            }
            "Rows" => {
                assert!(world.pins().pinned_rows.is_empty());
                assert_eq!(view["sections"][0], json!({"param":"EquipParamWeapon", "pins":["100","-1"]}));
                assert_eq!(view["sections"][1], json!({"param":"Empty", "pins":[]}));
            }
            _ => {
                assert!(world.pins().pinned_fields.is_empty());
                assert_eq!(view["sections"][0], json!({"param":"NpcParam", "pins":["weight","sortId"]}));
            }
        }
        world.confirm(&view["review"], "Load").unwrap();
        let got = world.pins();
        assert_eq!(got.pinned_params, original.pinned_params);
        assert_eq!(got.pinned_rows, original.pinned_rows);
        assert_eq!(got.pinned_fields, original.pinned_fields);
        assert_eq!(world.confirm(&view["review"], "Delete").unwrap_err().code, ErrorCode::Conflict);
        let another = world.call("preview", group).unwrap();
        world.confirm(&another["review"], "Delete").unwrap();
        assert!(!path.exists());
        assert_eq!(list(), json!([]));
    }
}

#[test]
fn a_csharp_file_loads_by_its_filename_and_corrupt_groups_cannot_clear_pins() {
    let world = World::new();
    let path = world.root.join("project/.SmithBox/Workflow/Pin Groups/Rows/Renamed.JSON");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "\u{feff}{\"Name\":\"Original\",\"Pins\":{\"NpcParam\":[-2147483648,7,7]}}").unwrap();
    fs::write(path.with_extension("bak"), "unrelated").unwrap();
    fs::create_dir(path.with_file_name("sub.json")).unwrap();
    let group = json!({"kind":"Rows", "name":"Renamed"});
    assert_eq!(world.call("list", json!({"kind":"Rows"})).unwrap(), json!(["Renamed"]));
    let view = world.call("preview", group.clone()).unwrap();
    assert_eq!(view["name"], "Original");
    world.confirm(&view["review"], "Load").unwrap();
    assert_eq!(world.pins().pinned_rows["NpcParam"], [i32::MIN, 7, 7]);
    fs::write(&path, r#"{"Name":"Original","Pins":{"NpcParam":["bad"]}}"#).unwrap();
    let view = world.call("preview", group.clone()).unwrap();
    assert!(view["problem"].is_string());
    assert!(world.confirm(&view["review"], "Load").is_err());
    assert_eq!(world.pins().pinned_rows["NpcParam"], [i32::MIN, 7, 7]);
    let view = world.call("preview", group).unwrap();
    world.confirm(&view["review"], "Delete").unwrap();
    assert!(!path.exists());
    assert!(path.with_extension("bak").exists());
}

#[test]
fn confirmation_is_one_use_and_tied_to_the_file_and_current_pins() {
    let world = World::new();
    let group = json!({"kind":"Params", "name":"One"});
    let path = world.group("Params/One.json");
    let save = || world.call("create", group.clone()).unwrap();
    assert!(save().is_null());
    let original = fs::read(&path).unwrap();
    let prompt = save();
    let preview = || world.call("preview", group.clone()).unwrap()["review"].clone();
    let old = preview();
    world.call("clear", json!({"kind":"Params"})).unwrap();
    assert_eq!(world.confirm(&prompt, "Overwrite").unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(world.confirm(&old, "Load").unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(fs::read(&path).unwrap(), original);

    let (prompt, seen, remove) = (save(), preview(), preview());
    fs::write(&path, "new bytes").unwrap();
    for (ticket, action) in [(prompt, "Overwrite"), (seen, "Load"), (remove, "Delete")] {
        assert_eq!(world.confirm(&ticket, action).unwrap_err().code, ErrorCode::Conflict);
    }
    assert_eq!(fs::read(&path).unwrap(), b"new bytes");
    assert_eq!(world.confirm(&preview(), "Overwrite").unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(world.confirm(&save(), "Delete").unwrap_err().code, ErrorCode::Conflict);
    let prompt = save();
    world.confirm(&prompt, "Overwrite").unwrap();
    assert_eq!(world.confirm(&prompt, "Overwrite").unwrap_err().code, ErrorCode::Conflict);
    let written: Json = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(written, json!({"Name":"One", "Pins":[]}));
}

#[test]
fn unsafe_names_and_an_arriving_file_are_refused() {
    let world = World::new();
    let save = |name: &str| world.call("create", json!({"kind":"Fields", "name":name}));
    for name in ["", " ", "../escape", "a/b", "a\\b", "CON", "lpt2.any", "foo:", "x."] {
        assert_eq!(save(name).unwrap_err().code, ErrorCode::Invalid, "{name}");
    }
    let target = world.group("Fields/Racing.json");
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    let racing = target.clone();
    TaskContext::detached(&world.host, Some(world.id))
        .read(|project| {
            project.parts.get::<ProjectFiles>()?.before_write(move |_| {
                fs::write(&racing, "other writer").unwrap();
                Ok(())
            });
            Ok(())
        })
        .unwrap();
    assert_eq!(save("Racing").unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(fs::read(&target).unwrap(), b"other writer");
}

#[cfg(unix)]
#[test]
fn linked_folders_are_never_used_to_list_or_write() {
    let world = World::new();
    let directory = world.group("Params");
    fs::create_dir_all(directory.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(world.root.join("game"), directory).unwrap();
    assert!(world.call("list", json!({"kind":"Params"})).is_err());
    assert!(world.call("create", json!({"kind":"Params", "name":"Escaped"})).is_err());
    assert!(!world.root.join("game/Escaped.json").exists());
}
