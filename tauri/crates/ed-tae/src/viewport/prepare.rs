//! Read and decode external files on the worker. A subject owns one set
//! of actor proxies and one package. Moving between animations of the
//! same subject preserves its GPU bindings, behavior cache and camera.
use super::{
    snapshot::{Key, Snapshot, SubjectKey},
    Scene,
};
use crate::playback::{
    anchors::Anchors,
    resolve::{Resolver, Visual},
    weapons::Placements,
    Take,
};
use ed_preview::{
    animation::{
        layers::{Evaluation, Graphs},
        Actor, Drive, Landmarks, Source,
    },
    composition::Characters,
};
use sb_clip::pose_layers::VariableOverrides;
use sb_contract::{Result, TaskContext};
use sb_project::project_model::{containers_game, read_options};
use sb_render::animation::ModelAnimator;
use sb_resources::animation_data::{AnimationPackage, AnimationReader, ModelKind};
use sb_settings::{Localization, Settings};
use std::{collections::HashMap, sync::Arc};

pub struct Subject {
    pub actor: Actor,
    pub points: Anchors,
    pub bones: Landmarks,
    pub package: Option<Arc<AnimationPackage>>,
    graphs: Graphs,
    pub warning: Option<String>,
}

impl Subject {
    fn load(cx: &TaskContext, scene: &Scene, key: &SubjectKey) -> Result<Option<Self>> {
        let Some(path) = &key.path else { return Ok(None) };
        let settings = cx.shared().get::<Settings>();
        let stage = &scene.stage;
        let assets = &scene.assets;
        let kind = if key.character { ModelKind::Character } else { ModelKind::Asset };
        let source = Source::new(key.name.clone(), kind, path.clone());
        let actor = Actor::load_with_body(cx, assets, stage, source, &key.appearance, key.load_body)?;
        let project = assets.resources.default_pool().project();
        let options = read_options(containers_game(project.descriptor.project_type)?, &settings);
        let points = Anchors::load(cx, project, &actor)?;
        let bones = Landmarks::new(stage, &actor.rig, &settings)?;
        let mut warning = None;
        let package = match actor.package(cx, assets) {
            Ok(package) => package,
            Err(error) => {
                warning = Some(error.message);
                None
            }
        };
        cx.check()?;
        let graphs = if key.character && package.is_some() {
            Graphs::read(cx, project, options, &key.name).unwrap_or_else(|error| {
                tracing::debug!("No behavior layers for {}: {error}", key.name);
                Graphs::default()
            })
        } else {
            Graphs::default()
        };
        cx.check()?;
        Ok(Some(Self { actor, points, bones, package, graphs, warning }))
    }

    fn drive(&self, cx: &TaskContext, scene: &Scene) -> Result<Option<Drive>> {
        let Some(package) = self.package.clone() else { return Ok(None) };
        let animator = ModelAnimator::with_package(self.actor.rig.clone(), package);
        self.actor.drive(cx, &scene.assets, animator).map(Some)
    }

    fn behavior(&self, take: &Take, variables: &VariableOverrides) -> Option<Evaluation> {
        let package = self.package.as_deref()?;
        self.graphs.evaluate(package, take.stem(package)?, variables)
    }
}

pub struct Prepared {
    pub key: Key,
    pub subject: Option<Arc<Subject>>,
    pub warning: Option<String>,
    pub mask: Option<Vec<bool>>,
    pub take: Option<Take>,
    pub placements: Placements,
    pub visuals: HashMap<u32, Visual>,
    pub behavior: Option<Evaluation>,
}

pub struct Pending {
    pub media: super::media::Media,
    pub prepared: Prepared,
    pub drive: Option<Drive>,
    pub replacement: bool,
}

impl Pending {
    pub fn load(cx: &TaskContext, scene: &Scene, snapshot: Snapshot, reload: bool) -> Result<Self> {
        let settings = cx.shared().get::<Settings>();
        let words = cx.shared().get::<Localization>();
        let project = scene.assets.resources.default_pool().project();
        let game = project.descriptor.project_type;
        let options = read_options(containers_game(game)?, &settings);
        let key = snapshot.key;
        let reuse = {
            let state = scene.state.lock();
            state
                .current
                .as_ref()
                .filter(|old| !reload && old.key.subject == key.subject)
                .and_then(|s| s.subject.clone())
        };
        let replacement = reuse.is_none();
        let mut warning = None;
        let subject = if let Some(prior) = reuse {
            Some(prior)
        } else if let Some(subject) = &key.subject {
            match Subject::load(cx, scene, subject) {
                Ok(subject) => subject.map(Arc::new),
                Err(error) => {
                    warning = Some(error.message);
                    None
                }
            }
        } else {
            None
        };
        cx.check()?;
        let drive = match &subject {
            Some(s) if replacement => s.drive(cx, scene)?,
            _ => None,
        };
        let mut visuals = HashMap::new();
        let mut placements = Placements::default();
        let mut behavior = None;
        let take = if let Some(request) = snapshot.request {
            let package = subject.as_ref().and_then(|s| s.package.as_deref());
            let decode = || request.decode(cx, package, &AnimationReader::new(game, options)?);
            let take = match decode() {
                Ok(value) => value,
                Err(error) => {
                    warning = Some(error.message);
                    request.no_clip()
                }
            };
            cx.check()?;
            if let Some(subject) = &subject {
                behavior = subject.behavior(&take, &key.variables);
                let actor = &subject.actor;
                placements = cx.read(|p| Ok(Placements::of(&Characters::of(p)?, &actor.appearance, &take.events)))?;
            }
            if let (Some(def), Some(subject)) = (&snapshot.def, &key.subject) {
                let resolver = Resolver::new(&words, &snapshot.params, game, &subject.name, &subject.appearance);
                for event in &take.events.0 {
                    cx.check()?;
                    if let Some(visual) = resolver.resolve(event, def, &settings.time_act_editor) {
                        visuals.insert(event.uid, visual);
                    }
                }
            }
            Some(take)
        } else {
            None
        };
        let mut prepared = Prepared { key, subject, warning, mask: snapshot.mask, take, placements, visuals, behavior };
        let media = super::media::Media::load(cx, scene, &mut prepared, snapshot.def.as_deref())?;
        Ok(Self { prepared, drive, replacement, media })
    }
}
