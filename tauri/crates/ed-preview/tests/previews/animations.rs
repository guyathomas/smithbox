use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Weak};

use ed_preview::animations::*;
use ed_preview::composition::{AnimatedPart, Attachment};
use sb_io::{Matrix4x4, Vector3};
use sb_project::vfs::VfsPath;
use sb_render::mesh_proxies::{triangle_part, MeshLook, MeshProxy, MeshSource};
use sb_render::presenter::ViewportId;
use sb_render::viewport_host::{close, open, Stage, ViewportOptions, ViewportOwner};
use sb_resources::animation_data::ModelKind;
use serde_json::{json, Value};

use super::{until, World};

/// An editor that has nothing of its own
struct Nobody;

impl ViewportOwner for Nobody {
    type Target = u32;
}

struct Scene {
    world: World,
    stage: Stage,
    id: ViewportId,
    previews: AnimationPreviews,
}

const FILES: &[(&str, &str)] = &[
    ("chr/c2041.chrbnd.dcx", "models/0_20014.dcx"),
    ("chr/c2000.anibnd.dcx", "anibnds/er/chr/c2000.anibnd.dcx"),
    ("chr/c2000_div00.anibnd.dcx", "anibnds/er/chr/c2000_div00.anibnd.dcx"),
    ("chr/c9000.chrbnd.dcx", "models/0_20014.dcx"),
    ("parts/am_m_1000.partsbnd.dcx", "models/0_2001A.dcx"),
];

impl Scene {
    fn new() -> Option<Self> {
        let world = World::new(FILES)?;
        let game = world.model.descriptor.project_type;
        let what = ViewportOptions { editor: "map", game, grids: None, lights: Default::default() };
        let (id, stage) = open(&world.host, what, |_| Nobody).unwrap();
        let previews = AnimationPreviews::new(&stage);
        Some(Self { world, stage, id, previews })
    }

    /// A body, armor and a weapon
    fn mesh(&self) -> Arc<MeshProxy> {
        let corners = [Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Y];
        let part =
            || MeshSource::parts([triangle_part(&self.stage.card.resources, &corners, &[0, 1, 2], [255; 4]).unwrap()]);
        Arc::new(MeshProxy::new(&self.stage.scene, [part(), part(), part()], MeshLook::default()))
    }

    fn object(&self, key: u64, model: &str, mesh: &Arc<MeshProxy>) -> AnimatedObject {
        let part = |source, name: &str, attachment| AnimatedPart {
            source,
            name: name.to_owned(),
            container: Some(VfsPath::new(&format!("/parts/{name}.partsbnd.dcx")).unwrap()),
            attachment,
        };
        let hand = Attachment { node: "Spine".to_owned(), offset: Matrix4x4::from_translation(Vector3::ONE) };
        AnimatedObject {
            key,
            model: model.to_owned(),
            kind: ModelKind::Character,
            project: self.world.model.clone(),
            container: VfsPath::new(&format!("/chr/{model}.chrbnd.dcx")).unwrap(),
            mesh: Arc::downgrade(mesh),
            sources: vec![0],
            parts: vec![part(1, "am_m_1000", None), part(2, "wp_a_0100", Some(hand))],
            animation_source: None,
        }
    }

    fn panel(&self) -> Value {
        self.world.call("viewport/animation", false, json!(self.id.0))
    }

    fn act(&self, action: Value) {
        self.world.call("viewport/animation/act", false, json!({ "viewport": self.id.0, "action": action }));
    }

    /// Goes on without time until the object has moved
    fn wait(&self, key: u64) {
        until("it moves", || self.previews.update(0.0).moved.contains(&key));
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        close(&self.world.host, self.id);
    }
}

fn attach(mesh: &MeshProxy) -> Matrix4x4 {
    mesh.source_look(2).unwrap().attach
}

fn has_pose(mesh: &MeshProxy) -> [bool; 3] {
    [0, 1, 2].map(|source| mesh.source_look(source).unwrap().pose.is_some())
}

#[test]
fn characters_play_with_all_that_they_wear() {
    let Some(scene) = Scene::new() else { return };
    let (first, second) = (scene.mesh(), scene.mesh());
    let rest = Matrix4x4::from_translation(Vector3::UNIT_Z);
    first.change_source(2, |look| look.attach = rest);
    scene.previews.queue(scene.object(1, "c2041", &first), |_| Some(0), false);
    // Only the last one that was asked for counts
    scene.previews.queue(scene.object(2, "C2041", &second), |_| None, false);
    scene.previews.queue(scene.object(2, "C2041", &second), |package| package.find_animation(0).or(Some(0)), true);
    assert_eq!(scene.panel()["starting"], 2);
    scene.wait(1);
    until("both are there", || {
        scene.previews.with_animator(2, |_| ()).is_some() || !scene.previews.update(0.0).moved.is_empty()
    });
    let panel = scene.panel();
    assert_eq!(
        [&panel["starting"], &panel["playing"], &panel["held"], &panel["state"]],
        [&json!(0), &json!(1), &json!(1), &json!("Nothing")]
    );
    assert_eq!([has_pose(&first), has_pose(&second)], [[true, true, false]; 2]);

    // The weapon goes with its bone
    let hangs_on = |node: &str, offset: Matrix4x4| {
        let node = scene.previews.with_animator(1, |animator| {
            let node = animator.rig().find_node(node).unwrap();
            animator.node_world()[node]
        });
        assert_eq!(attach(&first), offset * node.unwrap());
    };
    let one = Matrix4x4::from_translation(Vector3::ONE);
    hangs_on("Spine", one);
    let before = attach(&first);
    let updated = scene.previews.update(0.03);
    assert_eq!(updated, Updated { moved: vec![1], is_moving: true });
    assert_ne!(attach(&first), before);
    hangs_on("Spine", one);
    let other = Attachment { node: "Pelvis".to_owned(), offset: Matrix4x4::IDENTITY };
    assert!(scene.previews.attach(1, 2, &other));
    hangs_on("Pelvis", Matrix4x4::IDENTITY);
    assert!(!scene.previews.attach(1, 2, &Attachment { node: "Nowhere".to_owned(), ..other.clone() }));
    assert!(!scene.previews.attach(1, 1, &other) && !scene.previews.attach(3, 2, &other));
    scene.previews.reset_attachment(1, 2);
    hangs_on("Spine", one);

    // Changes from outside are shown at once
    let is_over = scene.previews.with_animator(1, |animator| {
        animator.is_looping = false;
        animator.seek(1000.0);
        animator.time()
    });
    scene.previews.refresh(1);
    hangs_on("Spine", one);
    assert_eq!(is_over, scene.previews.with_animator(1, |animator| animator.duration()));
    assert_eq!(scene.previews.update(1.0).moved, [1]);
    assert_eq!(scene.previews.update(1.0), Updated::default());

    // At rest it is as it was
    scene.previews.stop(1);
    assert_eq!((has_pose(&first), attach(&first)), ([false; 3], rest));
    assert_eq!(scene.previews.update(0.0).moved, [1]);
    assert!(scene.previews.with_animator(1, |_| ()).is_none());

    // One that is gone needs no word
    drop(second);
    assert_eq!(scene.previews.update(0.0).moved, [2]);
    assert_eq!(scene.panel()["held"], 0);
}

#[test]
fn the_panel_lists_and_plays() {
    let Some(scene) = Scene::new() else { return };
    let list = || scene.world.call("viewport/animation/list", false, json!(scene.id.0));
    assert_eq!((scene.panel()["state"].clone(), list()), (json!("Nothing"), json!([])));
    let mesh = scene.mesh();
    let show = |model: &str| scene.previews.show(Some(scene.object(7, model, &mesh)));
    show("c2041");
    until("it is loaded", || scene.panel()["state"] == "Ready");
    let panel = scene.panel();
    assert_eq!(
        [&panel["model"], &panel["sharedFrom"], &panel["playback"]],
        [&json!("c2041"), &json!("c2000"), &Value::Null]
    );
    let rows = list();
    assert_eq!(rows.as_array().unwrap().len(), 2);
    assert_eq!(rows[1]["isUnreadable"], false);

    scene.act(json!({ "kind": "Play", "value": 0 }));
    scene.wait(7);
    let playback = |name: &str| scene.panel()["playback"][name].clone();
    assert_eq!(
        [playback("animation"), playback("isPlaying"), playback("isLooping")],
        [json!(0), json!(true), json!(true)]
    );
    let told = scene.world.events[1].load(SeqCst);
    scene.act(json!({ "kind": "Seek", "value": 0.05 }));
    assert!(scene.world.events[1].load(SeqCst) > told);
    assert_eq!([playback("time"), playback("isPlaying")], [json!(0.05), json!(false)]);
    scene.act(json!({ "kind": "SetSpeed", "value": 0.5 }));
    scene.act(json!({ "kind": "SetLooping", "value": false }));
    assert_eq!([playback("speed"), playback("isLooping")], [json!(0.5), json!(false)]);
    // It is over, and begins again
    scene.act(json!({ "kind": "Seek", "value": 50 }));
    assert_eq!(playback("time"), playback("duration"));
    scene.act(json!({ "kind": "SetPlaying", "value": true }));
    assert_eq!([playback("time"), playback("isPlaying")], [json!(0.0), json!(true)]);

    // One that can't be read says so, and the one before goes on
    scene.act(json!({ "kind": "Play", "value": 1 }));
    until("it was tried", || {
        scene.previews.update(0.0);
        list()[1]["isUnreadable"] == true
    });
    assert_eq!(playback("animation"), 0);

    scene.act(json!({ "kind": "Stop" }));
    assert_eq!(scene.panel()["playback"], Value::Null);
    until("it is read anew", || scene.panel()["state"] == "Ready");
    assert_eq!(list()[1]["isUnreadable"], false);
    scene.act(json!({ "kind": "Play", "value": 0 }));
    scene.act(json!({ "kind": "StopAll" }));
    assert_eq!([&scene.panel()["starting"], &scene.panel()["playing"]], [0, 0]);

    // Without animations, and without a file
    show("c9000");
    until("nothing is found", || scene.panel()["state"] == "Empty");
    scene.act(json!({ "kind": "Play", "value": 0 }));
    until("nothing begins", || {
        scene.previews.update(0.0);
        scene.panel()["starting"] == 0
    });
    let missing = AnimatedObject {
        container: VfsPath::new("/chr/nothing").unwrap(),
        mesh: Weak::new(),
        ..scene.object(7, "c2041", &mesh)
    };
    scene.previews.show(Some(missing));
    until("it fails", || scene.panel()["state"] == "Failed");
    scene.previews.show(None);
    assert_eq!(scene.panel()["state"], "Nothing");
    assert!(scene.world.answer("viewport/animation", false, json!(999)).is_err());
}
