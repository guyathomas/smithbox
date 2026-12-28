//! Capture the immutable document references under the project lock.
//! Mesh and sound loading happen later, on a worker. An edit, map
//! replacement, changed costume or closed view invalidates the result.
use super::{
    actors::Costume,
    audio::{self, Caption, Sound},
    cameras::Shot,
    effects::{self, Trigger},
    fades::Fades,
    poses::Role,
    vertices::{self, Animation},
};
use crate::{
    core::{placement::Placement, Content},
    ui::{scene::Scene, CutsceneViews},
};
use ed_map::{scene::backdrop::Options, session::MapSession};
use ed_preview::wardrobe::{Dependencies, Dressing};
use sb_contract::{DocId, Project, Result};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[derive(Clone, PartialEq, Eq)]
pub(super) struct MapKey {
    pub name: String,
    pub options: Options,
    pub version: Option<(DocId, Option<u32>)>,
    _textures: bool,
    _shadows: bool,
    _masks: bool,
    _characters: Dependencies,
}

#[derive(Clone)]
pub(super) struct Document(Arc<Content>);
impl PartialEq for Document {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct Key {
    pub doc: DocId,
    pub cut: u32,
    pub at: usize,
    pub file: String,
    pub map: Option<MapKey>,
    pub outfit: Dressing,
    pub captions: Vec<Caption>,
    pub effects: bool,
    pub voices: bool,
    sounds: bool,
    pub audio: Option<(DocId, DocId, Option<u32>)>,
    pub dependencies: Dependencies,
    pub content: Document,
    pub models: bool,
    pub paths: bool,
    axes: (i32, i32, bool),
    _masks: bool,
    _textures: bool,
}

impl Key {
    pub fn docs(&self) -> Vec<DocId> {
        let mut docs = vec![self.doc];
        if let Some(map) = &self.map {
            if let Some((id, _)) = map.version {
                docs.push(id)
            }
            docs.extend(map._characters.docs());
        }
        if let Some((bank, edit, _)) = self.audio {
            docs.extend([bank, edit]);
        }
        docs.extend(self.dependencies.docs());
        docs.sort_unstable_by_key(|id| id.0);
        docs.dedup();
        docs
    }
    pub fn of(p: &Project, view: u32) -> Result<Option<Self>> {
        let Some((shown, scene)) = Scene::of_view(p, view)? else { return Ok(None) };
        let settings = p.shared.get::<Settings>();
        let selected = &settings.cutscene_editor;
        let views = p.parts.get::<CutsceneViews>()?;
        let map = if selected.CutsceneEditor_Load_Map {
            views.map_of(p, shown.cutscene).map(|name| {
                let version = p
                    .parts
                    .get::<MapSession>()
                    .ok()
                    .and_then(|m| m.find(&name))
                    .map(|m| (m.id(), p.documents().version(m.id())));
                let characters = selected.CutsceneEditor_Map_Load_Characters;
                MapKey {
                    name,
                    version,
                    options: Options { assets: selected.CutsceneEditor_Map_Load_Assets, characters, reload: false },
                    _characters: Dependencies::of(p, characters, characters),
                    _textures: settings.viewport.Viewport_Enable_Texturing,
                    _shadows: settings.viewport.Viewport_Shadows_Use_Msb_Flags,
                    _masks: settings.viewport.Viewport_Enable_Model_Masks,
                }
            })
        } else {
            None
        };
        let outfit = super::outfit(p, view);
        let actors = selected.CutsceneEditor_Load_Models;
        Ok(Some(Self {
            doc: shown.cutscene.doc,
            cut: shown.cut.id,
            at: shown.place,
            file: shown.cutscene.name.clone(),
            content: Document(shown.content.clone()),
            map,
            outfit,
            models: actors,
            paths: selected.CutsceneEditor_Display_Camera_Path,
            axes: (
                selected.CutsceneEditor_Camera_Forward_Axis,
                selected.CutsceneEditor_Camera_Up_Axis,
                selected.CutsceneEditor_Camera_Fov_Is_Horizontal,
            ),
            _masks: settings.viewport.Viewport_Enable_Model_Masks,
            _textures: settings.viewport.Viewport_Enable_Texturing,
            dependencies: Dependencies::of(p, actors, actors),
            voices: selected.CutsceneEditor_Play_Voices,
            sounds: selected.CutsceneEditor_Play_Sounds,
            audio: audio::stamp(p),
            captions: Caption::read(p, &scene),
            effects: selected.CutsceneEditor_Display_Effects && effects::available(p),
        }))
    }
    pub fn selected(&self, p: &Project, view: u32) -> bool {
        let Some(views) = p.parts.get::<CutsceneViews>().ok() else { return false };
        let Ok(bank) = p.parts.get::<crate::core::bank::CutsceneBank>() else { return false };
        views.get(view).ok().and_then(|v| v.shown(bank)).is_some_and(|shown| {
            self.doc == shown.cutscene.doc && self.cut == shown.cut.id && Arc::ptr_eq(&self.content.0, shown.content)
        })
    }
}

pub(super) struct Script {
    pub key: Key,
    pub fps: f32,
    pub frames: i32,
    pub roles: Vec<Role>,
    pub cameras: Vec<Shot>,
    pub placements: Vec<Placement>,
    pub fades: Fades,
    pub vertices: HashMap<u32, Animation>,
    pub problems: Vec<String>,
}

pub(super) struct Snapshot {
    pub script: Script,
    pub costumes: Vec<Option<Costume>>,
    pub textures: HashSet<String>,
    pub sounds: Vec<Sound>,
    pub effects: Vec<Trigger>,
}
impl Snapshot {
    pub fn of(p: &Project, view: u32, key: Key) -> Result<Option<Self>> {
        let Some((_, scene)) = Scene::of_view(p, view)? else { return Ok(None) };
        let roles = scene.actors.iter().map(|a| Role::of(a, &scene)).collect::<Vec<_>>();
        let costumes = roles.iter().map(|r| key.models.then(|| Costume::of(p, r, &key.outfit))).collect();
        let effects = if key.effects { Trigger::read(&scene) } else { vec![] };
        let sounds = if key.sounds {
            Sound::read(p.parts.get::<ProjectModel>()?.descriptor.project_type, scene.cut)
        } else {
            vec![]
        };
        let textures = if key.models { vertices::textures(scene.content) } else { HashSet::new() };
        Ok(Some(Self {
            script: Script {
                fps: scene.content.framerate(),
                frames: scene.cut.frame_count(),
                cameras: scene.cameras.iter().map(Shot::from).collect(),
                fades: Fades::of(&scene),
                vertices: Animation::read(&scene),
                placements: scene.placements,
                problems: scene.problems,
                roles,
                key,
            },
            costumes,
            textures,
            sounds,
            effects,
        }))
    }
}
