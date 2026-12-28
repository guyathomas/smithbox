//! Capture identities under the project lock. Model decoding, pose
//! baking, trail generation and GPU uploads run after releasing it.
use super::{
    overlay::{Paths, Style},
    Scene, Transition,
};
use crate::{
    bank::{self, AnimationCharacter, CompareWith},
    keying, tools,
};
use ed_preview::{
    animation::{Actor, Drive, Source},
    composition::{is_composite, Appearance, Characters},
    wardrobe::{Dependencies, Dressing},
};
use sb_clip::editable::EditableClip;
use sb_contract::{DocId, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_render::animation::ModelAnimator;
use sb_resources::animation_data::{Clip, ModelKind};
use sb_settings::{AnimationCompareSource, Localization, Settings};
use std::sync::Arc;

#[derive(Clone, PartialEq)]
struct Model {
    doc: DocId,
    versions: Dependencies,
    appearance: Appearance,
    textures: bool,
    masks: bool,
    pub composite: bool,
}

#[derive(Clone, PartialEq)]
pub(super) struct Key {
    model: Model,
    version: Option<u32>,
    pub clip: Option<u32>,
    pub selected: Vec<i32>,
    hidden: Vec<i32>,
    compare: Option<CompareWith>,
    pub transition: Option<Transition>,
    pub style: Style,
    pub opacity: f32,
}

impl Key {
    pub fn of(p: &Project, dressing: &Dressing, transition: Option<Transition>) -> Result<Option<Self>> {
        let Ok(open) = bank::opened(p) else { return Ok(None) };
        let character = &open.character;
        let composite = character.kind == ModelKind::Character && is_composite(&character.name);
        let appearance = if composite { dressing.resolve(&Characters::of(p)?, None) } else { Appearance::default() };
        let settings = p.shared.get::<Settings>();
        let options = &settings.interface;
        let clip = open.selected().map(|s| s.id);
        let transition = transition.filter(|t| Some(t.clip) == clip && open.source(t.before).is_ok());
        let compare = match options.Interface_AnimationEditor_Compare {
            AnimationCompareSource::Anibnd => Some(CompareWith::Anibnd),
            AnimationCompareSource::Vanilla => Some(CompareWith::Vanilla),
            _ => None,
        };
        let selected = keying::selected_bones(p);
        let hidden = keying::hidden_bones(p);
        let style = Style::of(options, &selected, hidden.clone(), transition.is_some());
        Ok(Some(Self {
            model: Model {
                doc: open.doc,
                composite,
                versions: Dependencies::of(p, !appearance.parts.is_empty(), false),
                appearance,
                textures: settings.viewport.Viewport_Enable_Texturing,
                masks: settings.viewport.Viewport_Enable_Model_Masks,
            },
            clip,
            version: p.documents().version(open.doc),
            selected,
            hidden,
            style,
            transition,
            compare,
            opacity: options.Interface_AnimationEditor_Mesh_Opacity.clamp(0., 1.),
        }))
    }
    pub fn doc(&self) -> DocId {
        self.model.doc
    }
    pub fn docs(&self) -> Vec<DocId> {
        let mut docs = vec![self.doc()];
        docs.extend(self.model.versions.docs());
        docs
    }
    pub fn composite(&self) -> bool {
        self.model.composite
    }
    pub fn appearance(&self) -> &Appearance {
        &self.model.appearance
    }
}

pub(super) struct Motion {
    pub edited: Arc<EditableClip>,
    pub playback: Arc<Clip>,
    pub ghost: Option<Arc<EditableClip>>,
    pub comparison_missing: bool,
    pub lead: usize,
    pub blend: usize,
    pub paths: Paths,
}

impl Motion {
    fn load(
        cx: &TaskContext,
        scene: &Scene,
        key: &Key,
        character: &AnimationCharacter,
        clip: u32,
    ) -> Result<Option<Self>> {
        let Some(edited) = bank::clip(cx, clip)? else { return Ok(None) };
        let other = match key.compare {
            Some(compare) => bank::compared_clip(cx, clip, compare)?,
            None => None,
        };
        let comparison_missing = key.compare.is_some() && other.is_none();
        let ghost = other.filter(|other| key.style.skeleton && !Arc::ptr_eq(&edited, other));
        // A replacement source can cease to fit after editing either clip.
        // Keep the selected clip playable, as the Transition tool does.
        let preview = match key.transition {
            Some(t) => bank::clip(cx, t.before)?
                .filter(|before| crate::page::append_problem(before, &edited).is_none())
                .and_then(|before| tools::compose(&before, &edited, t.frames, t.blend).ok()),
            None => None,
        };
        let (edited, lead, blend) =
            if let Some(made) = preview { (Arc::new(made.clip), made.lead, made.blend) } else { (edited, 0, 0) };
        cx.check()?;
        let skeleton = character.skeleton();
        let playback = Arc::new(edited.to_playback(skeleton));
        let paths = Paths::prepare(cx, &scene.stage, &key.style, skeleton, &edited)?;
        Ok(Some(Self { edited, playback, ghost, comparison_missing, lead, blend, paths }))
    }
}

pub(super) struct Prepared {
    pub key: Key,
    pub character: Arc<AnimationCharacter>,
    pub actor: Option<Arc<Actor>>,
    pub motion: Option<Motion>,
    pub warning: Option<String>,
}
pub(super) struct Pending {
    pub item: Prepared,
    pub replace: bool,
    pub drive: Option<Drive>,
}

impl Pending {
    pub fn load(
        cx: &TaskContext,
        scene: &Scene,
        key: Key,
        character: Arc<AnimationCharacter>,
        reload: bool,
    ) -> Result<Self> {
        let old = {
            let state = scene.state.lock();
            state.current.as_ref().filter(|c| !reload && c.key.model == key.model).and_then(|c| c.actor.clone())
        };
        let replace = old.is_none();
        let mut drive = None;
        let mut warning = None;
        let actor = if let Some(old) = old {
            Some(old)
        } else if let Some(path) = &character.container {
            let source = Source::new(character.name.clone(), character.kind, path.clone());
            match Actor::load(cx, &scene.assets, &scene.stage, source, key.appearance()) {
                Ok(actor) => {
                    let package = &character.package;
                    let animator = ModelAnimator::new(
                        actor.rig.clone(),
                        character.skeleton(),
                        package.retarget_skeleton().map(Arc::as_ref),
                    );
                    match actor.drive(cx, &scene.assets, animator) {
                        Ok(created) => drive = Some(created),
                        Err(error) => warning = Some(error.message),
                    }
                    Some(Arc::new(actor))
                }
                Err(error) => {
                    warning = Some(error.message);
                    None
                }
            }
        } else {
            warning = Some(cx.shared().get::<Localization>().format("ANIM_Viewport_No_Model", &[&character.name]));
            None
        };
        cx.check()?;
        let motion = if let Some(clip) = key.clip { Motion::load(cx, scene, &key, &character, clip)? } else { None };
        Ok(Self { item: Prepared { key, character, actor, warning, motion }, replace, drive })
    }
}
