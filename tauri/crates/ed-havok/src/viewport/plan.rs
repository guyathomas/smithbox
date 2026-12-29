//! Decide which character to draw and what to play before doing disk I/O.
use super::{
    selection::{model_path, Clip, Selection},
    Request, Scene,
};
use ed_preview::{
    animation::{Actor, Source},
    composition::{is_composite, Appearance, Characters},
    wardrobe::{Dependencies, Dressing},
};
use sb_contract::{Project, ProjectType, Result, TaskContext};
use sb_project::{project_model::ProjectModel, vfs::VfsPath};
use sb_resources::animation_data::ModelKind;
use sb_settings::Settings;
use std::sync::Arc;

#[derive(Clone, PartialEq)]
pub(super) struct Model {
    pub name: String,
    path: VfsPath,
    pub appearance: Appearance,
    versions: Dependencies,
}
impl Model {
    fn new(project: &Project, name: String, outfit: &Dressing) -> Result<Self> {
        let appearance =
            if is_composite(&name) { outfit.resolve(&Characters::of(project)?, None) } else { Appearance::default() };
        let versions = Dependencies::of(project, !appearance.parts.is_empty(), false);
        let path = model_path(project, &name)?;
        Ok(Self { name, path, appearance, versions })
    }
    pub fn load(&self, cx: &TaskContext, scene: &Scene) -> Result<Arc<Actor>> {
        let source = Source::new(&self.name, ModelKind::Character, self.path.clone());
        Actor::load(cx, &scene.assets, &scene.stage, source, &self.appearance).map(Arc::new)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Options {
    auto: bool,
    play: bool,
    pub travel: bool,
}
impl Options {
    fn of(project: &Project) -> Self {
        let settings = project.shared.get::<Settings>();
        let options = &settings.behavior_editor;
        Self {
            auto: options.BehaviorEditor_Viewport_Auto_Load_Character,
            play: options.BehaviorEditor_Viewport_Play_On_Select,
            travel: options.BehaviorEditor_Viewport_Root_Motion,
        }
    }
}

#[derive(Default)]
pub(super) struct Last {
    selected: Selection,
    pub clips: Vec<Clip>,
    pub requested: Option<String>,
    pub model: Option<Model>,
    pub actor: Option<Arc<Actor>>,
    pub missing: bool,
    pub warning: Option<String>,
    binder: Option<String>,
}

impl Last {
    pub fn name(&self) -> Option<&str> {
        self.model.as_ref().map(|m| m.name.as_str())
    }
}

#[derive(Default)]
pub(super) struct Intent {
    pub character: Option<Option<String>>,
    pub play: Option<String>,
}

pub(super) struct Plan {
    serial: u64,
    pub game: ProjectType,
    pub options: Options,
    pub outfit: Dressing,
    pub item: Last,
    pub replace: bool,
    pub play: Option<String>,
    pub keep_time: bool,
}

impl Plan {
    pub fn of(project: &Project, scene: &Scene, reload: bool, request: &Request) -> Result<Self> {
        let state = scene.state.lock();
        let last = &state.last;
        let intent = &state.intent;
        let selected = Selection::of(project)?;
        let options = Options::of(project);
        let clips = if last.selected == selected { last.clips.clone() } else { selected.clips(project)? };
        let first = || clips.first().map(|item| item.animation.clone());
        // Auto-load reacts to a new binder. Explicitly unloading a character
        // while staying in that binder must leave the viewport empty.
        let mut binder = if options.auto { last.binder.clone() } else { None };
        let mut name = last.name().map(str::to_owned);
        if options.auto && selected.binder.is_some() && selected.binder != binder {
            binder = selected.binder.clone();
            if let Some(candidate) = &binder {
                if model_path(project, candidate).is_ok() {
                    name = Some(candidate.clone())
                }
            }
        }
        if let Some(chosen) = intent.character.clone() {
            name = chosen
        }
        if let Some(character) = &request.character {
            name = Some(character.clone())
        }
        let changed = name.as_deref() != last.name();
        let model = name.map(|name| Model::new(project, name, &state.outfit)).transpose()?;
        let replace = reload || model != last.model || (model.is_some() && last.actor.is_none());
        let new_clip = if options.play && selected.changed(&last.selected) { first() } else { None };
        let start = request.animation.clone().or_else(|| intent.play.clone()).or(new_clip);
        let keep_time = !changed && start.is_none();
        let requested = if model.is_none() {
            None
        } else {
            start.clone().or_else(|| last.requested.clone()).or_else(|| if changed { first() } else { None })
        };
        let play = if replace || start.is_some() { requested.clone() } else { None };
        let item = Last {
            requested,
            actor: if replace { None } else { last.actor.clone() },
            missing: !replace && last.missing,
            warning: if replace { None } else { last.warning.clone() },
            binder,
            clips,
            selected,
            model,
        };
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        Ok(Self { serial: state.serial, game, options, outfit: state.outfit.clone(), item, replace, play, keep_time })
    }
    pub fn still_current(&self, project: &Project, scene: &Scene) -> Result<bool> {
        if scene.state.lock().serial != self.serial
            || self.options != Options::of(project)
            || self.item.selected != Selection::of(project)?
        {
            return Ok(false);
        }
        if let Some(model) = &self.item.model {
            return Ok(*model == Model::new(project, model.name.clone(), &self.outfit)?);
        }
        Ok(true)
    }
}
