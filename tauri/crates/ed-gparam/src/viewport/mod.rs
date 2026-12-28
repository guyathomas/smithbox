//! A per-view map lit by unsaved graphics parameters. File reads and map
//! construction are serialized outside the project lock. A newer request
//! supersedes any in-flight automatic or manual load.
mod capture;
mod selection;

use ed_map::scene::{
    gparam::{self, Frame, Renderer},
    rendering,
};
use parking_lot::Mutex;
use sb_contract::{
    event::{ViewChange, ViewChanged},
    AppError, DocId, Event, Project, Registry, Result, TaskContext,
};
use sb_project::project_model::ProjectModel;
use sb_render::{
    editor,
    presenter::ViewportId,
    viewport_host::{LightOptions, ViewportOptions},
};
use sb_settings::Settings;
use sb_viewport::GridEditor;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

use crate::ui::{GparamViews, EDITOR};
pub use capture::{pause, Previous};
use selection::{Cache, Input, Selection};

pub fn register(r: &mut Registry) {
    r.query("gparam/viewport/fields", |p, (): ()| {
        let game = p.parts.get::<ProjectModel>()?.descriptor.project_type;
        if !gparam::supported(game) {
            return Ok(Vec::new());
        }
        Ok(ed_map::scene::lighting::Resolved::rendered_fields(game).into_iter().collect::<Vec<_>>())
    });
    r.query("gparam/viewport/maps", |p, filter: MapFilter| {
        use sb_core::filter::{Candidate, Filter};
        let mut maps = gparam::list(p)?;
        let available = !maps.is_empty();
        let parsed = Filter::parse(&filter.text, filter.exact);
        maps.retain(|(name, _)| parsed.matches(&Candidate::new(name)));
        Ok(MapList { available, maps })
    });
    r.task("gparam/viewport/open", |cx: TaskContext, args: Open| open_capture(&cx, args.view));
    r.task("gparam/viewport/sync", |cx: TaskContext, args: Sync| sync(&cx, args));
    r.edit("gparam/viewport/choose", choose);
}

#[derive(Deserialize, TS)]
struct MapFilter {
    text: String,
    exact: bool,
}

#[derive(Serialize, TS)]
struct MapList {
    available: bool,
    maps: Vec<(String, String)>,
}

#[derive(Deserialize, TS)]
struct Open {
    view: u32,
}

#[derive(Deserialize, TS)]
struct Sync {
    viewport: ViewportId,
    reload: bool,
}

#[derive(Clone, Deserialize, TS)]
#[serde(tag = "kind")]
enum MapAction {
    Load { map: String },
    Unload,
    Frame,
}

#[derive(Deserialize, TS)]
struct Choose {
    viewport: ViewportId,
    action: MapAction,
}

#[derive(Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct LightingPicture {
    map: Option<String>,
    count: usize,
    file: Option<String>,
    file_map: Option<String>,
    hours: f32,
    docs: Vec<DocId>,
    supported: bool,
    lit: bool,
}

impl LightingPicture {
    fn of(input: &Input, frame: &Frame, supported: bool) -> Self {
        Self {
            map: frame.name().map(str::to_owned),
            count: frame.count(),
            file: input.selection.file.clone(),
            file_map: input.file_map.clone(),
            hours: input.selection.hours,
            docs: input.selection.docs.iter().chain(&input.params.versions).map(|(id, _)| *id).collect(),
            supported,
            lit: frame.lit(),
        }
    }
}

#[derive(Default)]
struct State {
    pending: Option<MapAction>,
    serial: u64,
    last: Option<LightingPicture>,
    capture: Option<u64>,
    deferred_reload: bool,
}

impl State {
    fn target(&self, input: &Input) -> (Option<String>, bool) {
        match &self.pending {
            Some(MapAction::Load { map }) => return (Some(map.clone()), true),
            Some(MapAction::Unload) => return (None, false),
            _ => (),
        }
        let seen = self.last.as_ref().and_then(|last| last.file.as_deref());
        let current = self.last.as_ref().and_then(|last| last.map.clone());
        if seen != input.selection.file.as_deref() && input.settings.gparam_editor.GparamEditor_Viewport_Auto_Load_Map {
            (input.file_map.clone().or(current), false)
        } else {
            (current, false)
        }
    }
}

struct Scene {
    renderer: Arc<Renderer>,
    view: u32,
    supported: bool,
    cache: Mutex<Cache>,
    state: Mutex<State>,
}

impl Scene {
    fn verify(&self, p: &Project, id: ViewportId) -> Result<()> {
        editor::check_open(p, id)?;
        p.parts.get::<GparamViews>()?.get(self.view)?;
        if editor::lookup(p, EDITOR, self.view)? != id {
            return Err(AppError::cancelled());
        }
        Ok(())
    }

    fn notify(&self, p: &Project) {
        p.emit(Event::ViewChanged(ViewChanged {
            project: p.id,
            editor: EDITOR.into(),
            view: self.view,
            change: ViewChange::Filter,
        }));
    }
}

pub fn open_capture(cx: &TaskContext, view: u32) -> Result<ViewportId> {
    let game = cx.read(|p| {
        p.parts.get::<GparamViews>()?.get(view)?;
        Ok(p.parts.get::<ProjectModel>()?.descriptor.project_type)
    })?;
    let options = ViewportOptions {
        editor: EDITOR,
        game,
        grids: Some(GridEditor::Gparam),
        lights: LightOptions { map: true, volumes: true },
    };
    let id = editor::open_view(cx, options, view, |stage, assets| {
        let renderer = Renderer::new(stage, &assets);
        let scene = Arc::new(Scene {
            renderer: renderer.clone(),
            view,
            supported: gparam::supported(game),
            cache: Mutex::default(),
            state: Mutex::default(),
        });
        (renderer.owner(scene.clone()), scene)
    })?;
    let linked = cx.edit(|p| {
        let scene = editor::state::<Scene>(p, id)?;
        scene.verify(p, id)?;
        rendering::attach(p, id, view, scene.renderer.preview());
        Ok(id)
    });
    if linked.is_err() {
        let _ = cx.uncancellable().edit(|p| editor::release(p, id));
    }
    linked
}

fn choose(p: &mut Project, args: Choose) -> Result<()> {
    let scene = editor::state::<Scene>(p, args.viewport)?;
    scene.verify(p, args.viewport)?;
    if matches!(args.action, MapAction::Frame) {
        scene.renderer.frame_map();
        return Ok(());
    }
    if let MapAction::Load { map } = &args.action {
        if !gparam::list(p)?.iter().any(|(name, _)| name == map) {
            return Err(AppError::not_found("The selected map is unavailable"));
        }
    }
    {
        let mut state = scene.state.lock();
        state.serial = state.serial.wrapping_add(1);
        state.pending = Some(args.action);
    }
    scene.notify(p);
    Ok(())
}

impl Input {
    fn request(&self, map: Option<String>, reload: bool, capture_game: Option<bool>, hours: f32) -> gparam::Request {
        gparam::Request {
            map,
            file: self.selection.file.clone(),
            hours,
            versions: self.selection.docs.clone(),
            overrides: self.overrides.clone(),
            params: self.params.clone(),
            revision: self.selection.revision,
            reload,
            capture_game,
            settings: self.settings.clone(),
        }
    }
    fn current(&self, p: &Project, view: u32) -> Result<bool> {
        Ok(Selection::of(p, view, &p.shared.get::<Settings>())? == self.selection
            && gparam::params_current(&self.params, p))
    }
}

fn sync(cx: &TaskContext, args: Sync) -> Result<LightingPicture> {
    let id = args.viewport;
    let scene = cx.read(|p| editor::state::<Scene>(p, id))?;
    let mut cache = scene.cache.lock();
    // Refresh events must survive the capture window. Restore schedules a
    // sync without a reload argument after dropping the capture ticket.
    scene.state.lock().deferred_reload |= args.reload;
    loop {
        cx.check()?;
        let input = cx.read(|p| {
            scene.verify(p, id)?;
            Input::of(p, scene.view, &mut cache)
        })?;
        let (serial, map, force) = {
            let state = scene.state.lock();
            if state.capture.is_some() && state.pending.is_none() {
                if let Some(last) = &state.last {
                    return Ok(last.clone());
                }
            }
            let (map, force) = state.target(&input);
            (state.serial, map, force || state.deferred_reload)
        };
        let next = scene.renderer.prepare(cx, input.request(map, force, None, input.selection.hours));
        cx.check()?;
        let result = cx.read(|p| {
            scene.verify(p, id)?;
            if !input.current(p, scene.view)? {
                return Ok(None);
            }
            let mut state = scene.state.lock();
            if state.serial != serial {
                return Ok(None);
            }
            state.pending = None;
            let frame = next?;
            state.deferred_reload = false;
            let shown = LightingPicture::of(&input, &frame, scene.supported);
            state.capture = None;
            state.last = Some(shown.clone());
            scene.renderer.install(frame, true);
            Ok(Some(shown))
        })?;
        if let Some(shown) = result {
            return Ok(shown);
        }
    }
}
