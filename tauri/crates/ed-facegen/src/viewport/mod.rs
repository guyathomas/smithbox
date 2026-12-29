//! Live head preview. Each viewport owns a private model pool so changes
//! to the face can't tint or deform copies in a map or another editor.
mod camera;
pub mod capture;
mod colors;
mod draw;
mod mapping;
mod seam;
mod shape;
mod snapshot;
mod texture;
mod tint;

use std::{sync::Arc, time::Instant};

use ed_map::scene::rendering::{self, Frame, Preview};
use ed_preview::{
    animation::{self, Controller},
    composition::{CharacterFiles, Characters},
    wardrobe::{Dressing, NamedPart},
};
use parking_lot::Mutex;
use sb_contract::{AppError, DocId, Registry, Result, TaskContext};
use sb_io::Vector3;
use sb_project::project_model::ProjectModel;
use sb_render::{
    editor::{self, Assets},
    presenter::{Change, ViewportId},
    viewport_host::{Stage, Surroundings, ViewportOptions, ViewportOwner},
};
use sb_settings::ViewportSettings;
use sb_viewport::ViewportCamera;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::facegen_core::FaceView;
use camera::{FaceCameraAction, Framing};
use draw::{Drawn, FrameData};
use snapshot::Snapshot;

pub fn register(r: &mut Registry) {
    r.task("facegen/viewport/open", open);
    r.task("facegen/viewport/sync", sync);
    r.query("facegen/viewport/camera", |p, id| {
        let scene = editor::state::<Scene>(p, id)?;
        let camera = scene.framing.lock().settings;
        Ok(camera)
    });
    r.edit("facegen/viewport/control", |p, args: Control| {
        let scene = editor::state::<Scene>(p, args.viewport)?;
        let settings = scene.framing.lock().control(args.action)?;
        scene.stage.viewport.changed();
        Ok(settings)
    });
    r.edit("facegen/viewport/dress", |p, choices: Dressing| {
        choices.validate(&Characters::of(p)?)?;
        p.parts.get::<FaceView>()?.set_outfit(p, choices);
        Ok(())
    });
}

#[derive(Deserialize, TS)]
struct Control {
    viewport: ViewportId,
    action: FaceCameraAction,
}

#[derive(Deserialize, TS)]
struct SyncFace {
    viewport: ViewportId,
    reload: bool,
}

#[derive(Default, Serialize, TS)]
struct FacePicture {
    selected: Option<u32>,
    female: bool,
    parts: Vec<NamedPart>,
    choices: Dressing,
    docs: Vec<DocId>,
    loaded: usize,
    morphs: usize,
    texture: bool,
    warnings: Vec<String>,
}

struct Scene {
    stage: Stage,
    assets: Arc<Assets>,
    preview: Arc<Preview>,
    animation: Arc<Controller>,
    framing: Mutex<Framing>,
    data: Mutex<FrameData>,
    drawn: Mutex<Option<Drawn>>,
}

struct Owner {
    scene: Arc<Scene>,
    environment: Frame,
}

impl ViewportOwner for Owner {
    type Target = ();
    fn surroundings(&self, _eye: Vector3, _settings: &ViewportSettings) -> Surroundings<'_> {
        self.environment.surroundings()
    }
    fn holds_camera(&self) -> bool {
        self.scene.framing.lock().settings.playing
    }
    fn advance(&mut self, now: Instant, camera: &mut ViewportCamera, settings: &ViewportSettings) -> Change {
        let scene = &self.scene;
        let mut change = scene.animation.advance(now);
        let bounds = {
            let mut data = scene.data.lock();
            if data.upload.pending() && change == Change::None {
                change = Change::Still
            }
            if data.upload.update() {
                change = Change::Moving
            }
            data.bounds
        };
        if self.environment.refresh(&scene.preview) && change == Change::None {
            change = Change::Still
        }
        let turn = scene.framing.lock().advance(now, camera, settings, bounds);
        if change == Change::Moving || turn == Change::None {
            change
        } else {
            turn
        }
    }
}

fn open(cx: TaskContext, (): ()) -> Result<ViewportId> {
    let game = cx.read(|p| {
        p.parts.get::<FaceView>()?;
        Ok(p.parts.get::<ProjectModel>()?.profile.project_type)
    })?;
    let options = ViewportOptions { editor: "facegen", game, grids: None, lights: Preview::lights(game) };
    let id = editor::open(&cx, options, |stage, assets| {
        let scene = Arc::new(Scene {
            preview: Preview::new(stage, &assets),
            animation: Controller::new(stage),
            framing: Mutex::default(),
            drawn: Mutex::default(),
            data: Mutex::default(),
            stage: stage.clone(),
            assets,
        });
        (Owner { scene: scene.clone(), environment: Frame::default() }, scene)
    })?;
    let linked = cx.edit(|p| {
        let scene = editor::state::<Scene>(p, id)?;
        p.parts.get::<FaceView>()?;
        animation::attach(p, id, &scene.animation);
        rendering::attach(p, id, 0, &scene.preview);
        Ok(id)
    });
    if linked.is_err() {
        let _ = cx.uncancellable().edit(|p| editor::release(p, id));
    }
    linked
}

fn sync(cx: TaskContext, args: SyncFace) -> Result<FacePicture> {
    let scene = cx.read(|p| editor::state::<Scene>(p, args.viewport))?;
    let mut current = scene.drawn.lock();
    let docs = scene.preview.sync(&cx, args.reload, None)?;
    CharacterFiles::prepare_facegen(&cx)?;
    let Some(mut snapshot) = cx.read(Snapshot::of)? else {
        scene.animation.select(None);
        *current = None;
        *scene.data.lock() = FrameData::default();
        scene.stage.viewport.changed();
        let choices = cx.read(|p| Ok(p.parts.get::<FaceView>()?.outfit()))?;
        return Ok(FacePicture { docs, choices, ..Default::default() });
    };
    if args.reload || current.as_ref().is_none_or(|drawn| drawn.key != snapshot.key) {
        let _loading = scene.stage.changes.start_load();
        let mut drawn = Drawn::build(&cx, &scene, &snapshot)?;
        cx.check()?;
        // A slider can advance while the character models load. Use the latest
        // coefficients and discard an obsolete set of parts.
        let next = cx.read(Snapshot::of)?;
        let Some(next) = next.filter(|next| next.key == drawn.key) else { return Ok(FacePicture::default()) };
        snapshot = next;
        drawn.apply(&cx, &scene, &mut snapshot)?;
        scene.animation.select(drawn.target.as_ref());
        *current = Some(drawn);
    } else if let Some(drawn) = current.as_mut() {
        drawn.apply(&cx, &scene, &mut snapshot)?;
    }
    if !scene.stage.viewport.is_open() {
        return Err(AppError::not_found("The face viewport is closed"));
    }
    scene.stage.viewport.changed();
    snapshot.picture.docs.extend(docs);
    Ok(snapshot.picture)
}
