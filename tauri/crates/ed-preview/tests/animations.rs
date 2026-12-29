//! Shared map and model preview playback with real rigs, an animation binder and a viewport lease.
#[path = "../../sb-project/tests/common/mod.rs"]
#[allow(dead_code)]
mod common;
#[path = "../../sb-render/tests/common/editor.rs"]
#[allow(dead_code)]
mod editor;

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use common::TempFolder;
use ed_preview::animation::{self, Binding, Controller, Source, Target};
use ed_preview::composition::{AnimatedPart, Attachment};
use sb_contract::{Call, Descriptor, ErrorCode, Host, ProjectType, Registry, Result, Shared, TaskContext};
use sb_io::{Matrix4x4, Vector3};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{english, VfsPath};
use sb_render::mesh_proxies::{triangle_part, MeshLook, MeshProxy, MeshSource};
use sb_render::presenter::{Change, ViewportId};
use sb_render::viewport_host::{Stage, ViewportOptions, ViewportOwner};
use sb_resources::animation_data::ModelKind;
use sb_settings::Settings;
use serde_json::{json, Value};

struct Owner;

impl ViewportOwner for Owner {
    type Target = u32;
}

struct Scene {
    cx: TaskContext,
    stage: Stage,
    id: ViewportId,
    player: Arc<Controller>,
    files: TempFolder,
    _serial: MutexGuard<'static, ()>,
}

impl Scene {
    fn new() -> Option<Self> {
        // Vulkan validation layers can crash when two test devices are opened in parallel.
        static SERIAL: Mutex<()> = Mutex::new(());
        let serial = SERIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let files = TempFolder::new();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-resources/tests/fixtures/animation_data");
        for (name, source) in [
            ("chr/c2041.chrbnd.dcx", "models/0_20014.dcx"),
            ("chr/c2000.anibnd.dcx", "anibnds/er/chr/c2000.anibnd.dcx"),
            ("chr/c2000_div00.anibnd.dcx", "anibnds/er/chr/c2000_div00.anibnd.dcx"),
            ("chr/c9000.chrbnd.dcx", "models/0_20014.dcx"),
            ("parts/am_m_1000.partsbnd.dcx", "models/0_2001A.dcx"),
        ] {
            files.put(&format!("game/{name}"), std::fs::read(fixtures.join(source)).unwrap());
        }
        std::fs::create_dir_all(files.path("project")).unwrap();
        let mut registry = Registry::default();
        sb_render::register(&mut registry);
        ed_preview::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        if !editor::with_card(&host) {
            return None;
        }
        let game = ProjectType::ER;
        let descriptor = Descriptor {
            project_type: game,
            project_path: files.path("project").display().to_string(),
            data_path: files.path("game").display().to_string(),
            ..Descriptor::default()
        };
        let project = host
            .add_project(|project| {
                let (model, _) = ProjectModel::open(&descriptor, &Settings::default(), &english(), |_| Ok(()))?;
                project.parts.insert(model.files.clone());
                project.parts.insert(model);
                Ok(())
            })
            .unwrap();
        let cx = TaskContext::detached(&host, Some(project));
        let options = ViewportOptions { editor: "map", game, grids: None, lights: Default::default() };
        let mut state = None;
        let id = sb_render::editor::open(&cx, options, |stage, _| {
            let player = Controller::new(stage);
            state = Some((stage.clone(), player.clone()));
            (Owner, player)
        })
        .unwrap();
        let (stage, player) = state.unwrap();
        cx.edit(|project| {
            animation::attach(project, id, &player);
            Ok(())
        })
        .unwrap();
        Some(Self { cx, stage, id, player, files, _serial: serial })
    }

    fn mesh(&self) -> Arc<MeshProxy> {
        let corners = [Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Y];
        let part =
            || MeshSource::parts([triangle_part(&self.stage.card.resources, &corners, &[0, 1, 2], [255; 4]).unwrap()]);
        Arc::new(MeshProxy::new(&self.stage.scene, [part(), part(), part()], MeshLook::default()))
    }

    fn call(&self, name: &str, args: Value) -> Result<Value> {
        let answer = self.cx.host().call(Call {
            name: format!("preview/animation/{name}"),
            project: Some(self.cx.project()?),
            args,
        })?;
        let answer = if matches!(name, "play" | "list") {
            let id = serde_json::from_str(&answer.into_json()?)?;
            self.cx.shared().tasks().wait(id)?
        } else {
            answer
        };
        Ok(serde_json::from_str(&answer.into_json()?)?)
    }

    fn status(&self) -> Value {
        self.call("status", json!(self.id)).unwrap()
    }

    fn selected(&self, target: &Target) -> Value {
        json!({ "viewport": self.id, "target": target.id })
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        let release = || self.cx.edit(|project| sb_render::editor::release(project, self.id));
        if std::thread::panicking() {
            let _ = release();
            return;
        }
        editor::release(self.cx.host(), self.id, release).unwrap();
        assert!(self.stage.card.gpu.errors().is_empty());
    }
}

fn character(name: &str, mesh: &Arc<MeshProxy>) -> Target {
    let source = Source::new(name, ModelKind::Character, VfsPath::new(&format!("/chr/{name}.chrbnd.dcx")).unwrap());
    Target::new(source, vec![Binding::new(mesh, 0)])
}

fn dressed(name: &str, mesh: &Arc<MeshProxy>) -> Arc<Target> {
    let part = |source, name: &str, attachment| AnimatedPart {
        source,
        name: name.to_owned(),
        container: Some(VfsPath::new(&format!("/parts/{name}.partsbnd.dcx")).unwrap()),
        attachment,
    };
    let hand = Attachment { node: "Spine".to_owned(), offset: Matrix4x4::from_translation(Vector3::ONE) };
    Arc::new(character(name, mesh).with_parts(mesh, vec![part(1, "am_m_1000", None), part(2, "wp_a_0100", Some(hand))]))
}

fn has_pose(mesh: &MeshProxy) -> [bool; 3] {
    [0, 1, 2].map(|source| mesh.source_look(source).unwrap().pose.is_some())
}

#[test]
fn characters_move_their_armour_and_weapons_independently() {
    let Some(scene) = Scene::new() else { return };
    let (first, second) = (scene.mesh(), scene.mesh());
    let rest = Matrix4x4::from_translation(Vector3::UNIT_Z);
    first.change_source(2, |look| look.attach = rest);
    let (actor, held) = (dressed("c2041", &first), dressed("C2041", &second));
    let player = &scene.player;
    let batch = player.queue([actor.id, held.id]);
    let newer = player.queue([held.id]);
    assert!(!player.play(&scene.cx, &held, |_| panic!("stale request must not decode"), false, &batch).unwrap());
    assert!(player.play(&scene.cx, &actor, |_| Some(0), false, &batch).unwrap());
    assert!(player.play(&scene.cx, &held, |_| Some(0), true, &newer).unwrap());
    assert_eq!(scene.status()["target"], Value::Null);
    assert_eq!(scene.status()["active"].as_array().unwrap().len(), 2);
    assert_eq!([has_pose(&first), has_pose(&second)], [[true, true, false]; 2]);

    let attach = |mesh: &MeshProxy| mesh.source_look(2).unwrap().attach;
    let hangs_on = |name: &str, offset| {
        let node =
            player.with_animator(&actor, |animator| animator.nodes()[animator.rig().find_node(name).unwrap()]).unwrap();
        assert_eq!(attach(&first), offset * node);
    };
    let one = Matrix4x4::from_translation(Vector3::ONE);
    hangs_on("Spine", one);
    let before = [attach(&first), attach(&second)];
    assert_eq!(player.advance(Instant::now() + Duration::from_millis(30)), Change::Moving);
    assert_ne!(attach(&first), before[0]);
    assert_eq!(attach(&second), before[1]);
    hangs_on("Spine", one);
    let pelvis = Attachment { node: "Pelvis".into(), offset: Matrix4x4::IDENTITY };
    assert!(player.attachment(&actor, "wp_a_0100", Some(&pelvis)));
    hangs_on("Pelvis", Matrix4x4::IDENTITY);
    assert!(!player.attachment(&actor, "wp_a_0100", Some(&Attachment { node: "missing".into(), ..pelvis.clone() })));
    assert!(!player.attachment(&actor, "am_m_1000", Some(&pelvis)));
    assert!(player.attachment(&actor, "wp_a_0100", None));
    hangs_on("Spine", one);

    player
        .adjust(&actor, None, |animator| {
            animator.looping = false;
            animator.seek(1000.0);
            assert_eq!(animator.time(), animator.duration());
        })
        .unwrap();
    player.refresh(&actor);
    hangs_on("Spine", one);
    assert_eq!(player.advance(Instant::now()), Change::Still);
    assert_eq!(player.advance(Instant::now()), Change::None);
    player.stop(Some(actor.id));
    assert_eq!((has_pose(&first), attach(&first)), ([false; 3], rest));
    assert_eq!(player.advance(Instant::now()), Change::Still);
    assert!(player.with_animator(&actor, |_| ()).is_none());
    drop(held);
    assert_eq!(player.advance(Instant::now()), Change::Still);
    assert_eq!(has_pose(&second), [false; 3]);
    assert_eq!(scene.status()["active"], json!([]));
}

#[test]
fn panel_preserves_playback_on_failure_and_reloads_after_stop() {
    let Some(scene) = Scene::new() else { return };
    let mesh = scene.mesh();
    let player = &scene.player;
    let target = Arc::new(character("c2041", &mesh));
    assert_eq!(scene.status()["target"], Value::Null);
    player.select(Some(&target));
    let selected = scene.selected(&target);
    let catalog = scene.call("list", selected.clone()).unwrap();
    assert_eq!(catalog["source"], "c2000");
    assert_eq!(catalog["animations"].as_array().unwrap().len(), 2);
    assert!(catalog["animations"][1].get("unreadable").is_none());
    let play = |index| scene.call("play", json!({"selected":selected, "index":index, "hold":false}));
    let control = |action| scene.call("control", json!({"selected":selected, "action":action})).unwrap();
    let playback = || scene.status()["active"][0].clone();
    play(0).unwrap();
    assert_eq!(playback()["playing"], true);
    assert_eq!(playback()["looping"], true);
    let revision = player.revision();
    control(json!({"kind":"seek","value":0.05}));
    assert!(player.revision() > revision);
    assert_eq!(playback()["playing"], false);
    assert!((playback()["time"].as_f64().unwrap() - 0.05).abs() < 1e-6);
    control(json!({"kind":"speed","value":0.5}));
    control(json!({"kind":"loop","value":false}));
    control(json!({"kind":"seek","value":50.0}));
    assert_eq!(playback()["duration"], playback()["time"]);
    control(json!({"kind":"pause","value":false}));
    let before = playback();
    assert_eq!(before["speed"], 0.5);
    assert_eq!(before["looping"], false);
    assert_eq!(before["time"], 0.0);
    assert_eq!(before["playing"], true);

    let data = player.load(&scene.cx, &target).unwrap().unwrap();
    assert!(play(77).is_err());
    assert_eq!(scene.call("list", selected.clone()).unwrap(), catalog);
    assert!(play(1).is_err());
    assert!(data.package.animations()[1].is_unreadable());
    assert_eq!(playback(), before);
    assert_eq!(scene.call("list", selected.clone()).unwrap()["animations"][1]["unreadable"], true);
    // Stopping one instance reloads its package without replacing the other instance's live rig.
    let other_mesh = scene.mesh();
    let other = Arc::new(character("c2041", &other_mesh));
    let batch = player.queue([other.id]);
    assert!(player.play(&scene.cx, &other, |_| Some(0), true, &batch).unwrap());
    assert!(Arc::ptr_eq(&data, &player.load(&scene.cx, &other).unwrap().unwrap()));
    control(json!({"kind":"stop"}));
    assert_eq!(scene.status()["active"][0]["target"], other.id);
    let reloaded = player.load(&scene.cx, &target).unwrap().unwrap();
    assert!(!reloaded.package.animations()[1].is_unreadable());
    assert!(Arc::ptr_eq(&data, &player.load(&scene.cx, &other).unwrap().unwrap()));
    assert_eq!(scene.call("list", selected.clone()).unwrap(), catalog);
    play(0).unwrap();
    let pending = player.queue([target.id]);
    let prepared = player.prepare(&scene.cx, &target, |_| Some(0)).unwrap().unwrap();
    // A removed sidecar disappears from the next catalog after Stop All.
    std::fs::rename(scene.files.path("game/chr/c2000_div00.anibnd.dcx"), scene.files.path("old.dcx")).unwrap();
    scene.call("stop-all", json!(scene.id)).unwrap();
    assert!(!player.current(target.id, &pending));
    assert!(!player.start(prepared, false, &pending).unwrap());
    assert_eq!(scene.call("list", selected.clone()).unwrap()["animations"].as_array().unwrap().len(), 1);
    assert_eq!(scene.status()["active"], json!([]));

    let empty = Arc::new(character("c9000", &mesh));
    player.select(Some(&empty));
    assert_eq!(scene.call("list", scene.selected(&empty)).unwrap(), Value::Null);
    assert_eq!(play(0).unwrap_err().code, ErrorCode::Conflict);
    let missing_package = json!({ "selected": scene.selected(&empty), "index":0, "hold":false });
    assert_eq!(scene.call("play", missing_package).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(scene.status()["active"], json!([]));
    let mut missing = character("c2041", &mesh);
    missing.source.container = VfsPath::new("/chr/nothing").unwrap();
    let missing = Arc::new(missing);
    player.select(Some(&missing));
    assert!(scene.call("list", scene.selected(&missing)).is_err());
    player.select(None);
    assert_eq!(scene.status()["target"], Value::Null);
    assert!(scene.call("status", json!(999)).is_err());
}
