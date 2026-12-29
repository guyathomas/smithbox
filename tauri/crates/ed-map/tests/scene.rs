//! The map viewport as opened by the pages of the Map Editor.
#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-map/scene", ed_map::scene::register);
}

#[path = "../../sb-render/tests/common/editor.rs"]
mod editor;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_map::scene;
use ed_map::session::{MapSession, OpenMap};
use sb_contract::*;
use sb_fields::ObjectValue;
use sb_io::Vector3;
use sb_maps::meta::MapData;
use sb_maps::read::MapFile;
use sb_msb::MsbParam;
use sb_project::project_model::ProjectModel;
use sb_render::presenter::ViewportId;
use sb_settings::Settings;
use serde_json::{json, Value};

const MAP: &str = "m10_00_00_00";
struct World {
    host: Arc<Host>,
    project: ProjectId,
    folder: PathBuf,
}

fn insert(list: &mut dyn MsbParam, kind: &str, name: &str, values: &[(&str, sb_fields::Value)]) {
    let kind = list.kinds().iter().position(|item| item.name == kind).unwrap();
    let mut item = ObjectValue::new(list.describe_kind(kind).unwrap());
    sb_fields::set(&mut item, "Name", name.to_owned().into()).unwrap();
    for (path, value) in values {
        sb_fields::set(&mut item, path, value.clone()).unwrap();
    }
    list.insert(list.len(), &item).unwrap();
}

fn map_file() -> Vec<u8> {
    let mut map = MapFile::new(ProjectType::ER).unwrap();
    insert(
        map.parts_mut(),
        "Enemy",
        "enemy",
        &[
            ("ModelName", "c1000".to_owned().into()),
            ("Position", Vector3::new(-2.0, 0.0, 0.0).into()),
            ("CollisionPartName", "ground".to_owned().into()),
            ("DisplayDataStruct.DisplayGroups[0]", 2u32.into()),
        ],
    );
    insert(
        map.parts_mut(),
        "Collision",
        "ground",
        &[
            ("ModelName", "h000100".to_owned().into()),
            ("DisplayDataStruct.DisplayGroups[0]", 4u32.into()),
            ("DisplayDataStruct.DrawGroups[0]", 32u32.into()),
        ],
    );
    insert(
        map.parts_mut(),
        "ConnectCollision",
        "link",
        &[
            ("ModelName", "h000100".to_owned().into()),
            ("CollisionName", "ground".to_owned().into()),
            ("Position", Vector3::new(2.0, 0.0, 0.0).into()),
            ("DisplayDataStruct.DisplayGroups[0]", 8u32.into()),
            ("DisplayDataStruct.DrawGroups[0]", 16u32.into()),
        ],
    );
    insert(map.regions_mut(), "Other", "point", &[("Position", Vector3::new(0.0, 2.0, 0.0).into())]);
    map.rebuild_models(MAP);
    map.to_bytes().unwrap()
}

impl World {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder =
            std::env::temp_dir().join(format!("map-scene-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed)));
        fs::create_dir_all(folder.join("game/chr")).unwrap();
        fs::create_dir_all(folder.join("project/map/mapstudio")).unwrap();
        fs::write(folder.join(format!("project/map/mapstudio/{MAP}.msb.dcx")), map_file()).unwrap();
        let file = include_bytes!("../../ed-model/tests/fixtures/ui_project/game/chr/c1000.chrbnd.dcx");
        fs::write(folder.join("game/chr/c1000.chrbnd.dcx"), file).unwrap();
        let shared = Shared::default();
        sb_settings::load_from(&shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: ProjectType::ER,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_map_editor: true,
            ..Default::default()
        };
        let model = ProjectModel::open(&descriptor, &shared.get::<Settings>(), &sb_project::vfs::english(), |_| Ok(()))
            .unwrap()
            .0;
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        registry.module("sb-core/props", sb_core::props::register);
        sb_contract::register(&mut registry);
        sb_render::register(&mut registry);
        ed_map::register(&mut registry);
        let host = Host::new(shared, registry);
        let project = host
            .add_project(|p| {
                p.parts.insert(model.files.clone());
                p.parts.insert(model);
                p.parts.insert(MapData::default());
                Ok(())
            })
            .unwrap();
        let cx = TaskContext::detached(&host, Some(project));
        host.shared.editor("map").unwrap().clone().load(&cx).unwrap();
        let world = Self { host, project, folder };
        world.call("map/load-all", json!({"view":0,"maps":[MAP],"preferred":null}));
        while let Some(task) = world.host.shared.tasks().list().into_iter().find(|t| t.command == "map/load-file") {
            world.host.shared.tasks().wait(task.id).unwrap();
        }
        world
    }

    fn call(&self, name: &str, args: Value) -> Value {
        let kind = self.host.registry().commands().find(|(known, _)| *known == name).unwrap().1;
        let mut answer = self.host.call(Call { name: name.to_owned(), project: Some(self.project), args }).unwrap();
        if kind == CommandKind::Task {
            let task = serde_json::from_str(&answer.into_json().unwrap()).unwrap();
            answer = self.host.shared.tasks().wait(task).unwrap();
        }
        serde_json::from_str(&answer.into_json().unwrap()).unwrap()
    }

    fn read<R>(&self, action: impl FnOnce(&Project, &OpenMap) -> R) -> R {
        self.host
            .read_project(self.project, |project| {
                let map = project.parts.get::<MapSession>()?.find(MAP).unwrap();
                Ok(action(project, map))
            })
            .unwrap()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn named(map: &OpenMap, name: &str) -> u32 {
    map.objects().iter().copied().find(|id| map.name_of(*id) == name).unwrap()
}

#[test]
fn enemy_inherits_collision_display_groups_but_connect_collision_keeps_its_own() {
    let world = World::new();
    world.read(|_, map| {
        let enemy = named(map, "enemy");
        let ground = named(map, "ground");
        let link = named(map, "link");
        assert_eq!(scene::group_owner(map, enemy), ground);
        assert_eq!(scene::group_owner(map, link), link);
        let groups = scene::draw_groups(map, enemy);
        assert!(groups.is_character);
        assert_eq!(groups.map, Some(map.id().0));
        assert_eq!(groups.groups.unwrap()[0], 4);
        assert_eq!(scene::draw_groups(map, link).groups.unwrap()[0], 16);
    });
}

#[test]
fn meshes_clickable_markers_masks_and_overlays_in_one_view() {
    let world = World::new();
    if !editor::with_card(&world.host) {
        return;
    }
    world.host.shared.update::<Settings, _>(|settings| {
        settings.map_editor.MapEditor_Region_Icons = true;
        settings.map_editor.MapEditor_Region_Icon_Occlusion = false;
        settings.map_editor.MapEditor_Region_Icon_Max_Distance = 5000.0;
    });
    let id: ViewportId = serde_json::from_value(world.call("map/viewport/open", json!({"view":0}))).unwrap();
    let sync = || world.call("map/viewport/sync", json!({"viewport":id,"reload":false}));
    let scene = sync();
    let cx = TaskContext::detached(&world.host, Some(world.project));
    assert_eq!(cx.read(|p| sb_render::editor::lookup(p, "map", 0)).unwrap(), id);
    assert!(cx.read(|p| sb_render::editor::lookup(p, "model", 0)).is_err());
    assert!(scene::synchronize(&cx, 0).unwrap().is_some());
    assert_eq!(scene["active"], MAP);
    assert_eq!(scene["objects"], 4);
    assert_eq!(scene["visible"], 4);
    assert_eq!(scene["meshes"], 1);
    world.call("map/viewport/frame", json!({"viewport":id,"scope":"All"}));
    let _ = editor::draw(&world.host, id);
    let icons = || world.call("map/viewport/icons", json!({"viewport":id,"scale":2.0}));
    let point = world.read(|_, map| named(map, "point"));
    let page = icons();
    assert_eq!(page[0]["id"], point);
    assert_eq!(page[0]["name"], "point");
    assert!((0.0..=1.0).contains(&page[0]["x"].as_f64().unwrap()));
    assert!((0.0..=1.0).contains(&page[0]["y"].as_f64().unwrap()));
    // Selected regions keep their regular wireframe, and unselecting restores the icon.
    world.call("map/select", json!({"view":0,"objects":[point],"mode":"Replace"}));
    sync();
    assert_eq!(icons(), json!([]));
    let enemy = world.read(|_, map| named(map, "enemy"));
    world.call("map/select", json!({"view":0,"objects":[enemy],"mode":"Replace"}));
    let selected = sync();
    assert_eq!(icons(), page);
    assert_eq!(selected["labels"][0]["text"], "enemy");
    world.call("map/viewport/frame", json!({"viewport":id,"scope":"Selection"}));
    world.read(|project, map| {
        let models = scene::object_models(project, 0, &[enemy]).unwrap();
        assert_eq!(models.len(), 1);
        let object = &models[0];
        assert_eq!(object.object, enemy);
        assert_eq!(object.name, "enemy");
        assert_eq!(object.map, map.id());
        assert!(object.visible && object.bounds.is_some());
        let local = scene::local_bounds(project, 0, enemy).unwrap();
        assert_eq!(Some(local.transform(&object.world)), object.bounds);
        assert_eq!(scene::local_bounds(project, 0, u32::MAX), None);
        assert_eq!(object.source.as_ref().unwrap().name, "c1000");
        assert!(object.model.as_ref().unwrap().triangle_count > 0);
        assert_eq!(scene::object_models(project, 0, &[]).unwrap().len(), 4);
        scene::frame(project, 0, map.id(), &[enemy]).unwrap();
        scene::set_display_groups(project, 0, &[4]).unwrap();
    });
    assert_eq!(sync()["visible"], 3);
    world.read(|project, _| scene::set_visible(project, 0, &[enemy], false).unwrap());
    assert_eq!(sync()["visible"], 2);
    world.read(|project, _| {
        assert_eq!(scene::tool_visible(project, 0, &[enemy, u32::MAX]).unwrap(), [enemy]);
        scene::set_visible(project, 0, &[enemy], true).unwrap();
    });
    world.call("map/contents/set-visible", json!({"view":0,"object":enemy,"sameType":false,"visible":false}));
    assert_eq!(sync()["visible"], 2);
    world.read(|project, _| assert!(scene::tool_visible(project, 0, &[enemy]).unwrap().is_empty()));
    world.call("map/viewport/region", json!({"viewport":id,"name":"Other","shown":false}));
    assert_eq!(sync()["visible"], 1);
    assert_eq!(icons(), json!([]));
    world.read(|project, _| {
        let overlay = scene::Overlay {
            labels: vec![(Vector3::ZERO, "origin".to_owned())],
            lines: vec![(Vector3::ZERO, Vector3::UNIT_X, [255, 0, 0, 255])],
            triangles: vec![([Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Y], [0, 255, 0, 100])],
            ..Default::default()
        };
        scene::set_overlay(project, 0, "measure", overlay).unwrap();
    });
    assert_eq!(sync()["labels"][0]["text"], "origin");
    world.read(|project, _| scene::set_overlay(project, 0, "measure", scene::Overlay::default()).unwrap());
    assert_eq!(sync()["labels"], json!([]));
    editor::release(&world.host, id, || world.call("viewport/release", json!(id)));
    assert!(scene::synchronize(&cx, 0).is_err());
    world.read(|project, _| assert!(scene::stage(project, 0).is_err()));
}
