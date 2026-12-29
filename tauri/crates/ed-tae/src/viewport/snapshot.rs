//! Small project reads for the playback worker. Each read has a matching
//! revision key checked again before publishing the prepared pose.
use crate::playback::{resolve::Params, Request};
use crate::tae_data::{TimeActAssets, TimeActBanks, TimeActDef, TimeActSource};
use crate::tae_edit::TimeActViews;
use ed_preview::{
    composition::{is_composite, Appearance, Characters},
    wardrobe::{Dependencies, Dressing, MaskChoice},
};
use sb_contract::{DocId, Project, Result};
use sb_edit::Edit;
use sb_project::vfs::VfsPath;
use sb_settings::Settings;
use std::sync::Arc;

#[derive(Default, Clone, PartialEq)]
pub struct Choices {
    pub variables: sb_clip::pose_layers::VariableOverrides,
    pub model: Option<u32>,
    pub clothes: Dressing,
    pub mask: Option<(u32, MaskChoice)>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct SubjectKey {
    pub source: u32,
    pub name: String,
    pub path: Option<VfsPath>,
    pub character: bool,
    pub load_body: bool,
    pub appearance: Appearance,
    pub versions: Dependencies,
    animation_files: u32,
    texturing: bool,
    masks: bool,
}

impl SubjectKey {
    fn of(project: &Project, source: &TimeActSource, owner: &TimeActSource, choices: &Choices) -> Result<Self> {
        let settings = project.shared.get::<Settings>();
        let model = &settings.model_editor;
        let appearance = if is_composite(&source.name) && model.ModelEditor_ModelLoad_Parts {
            choices.clothes.resolve(&Characters::of(project)?, None)
        } else {
            Appearance::default()
        };
        let character = source.rules.is_character();
        Ok(Self {
            source: source.uid,
            name: source.name.clone(),
            path: source.model.clone(),
            character,
            load_body: if character {
                model.ModelEditor_ModelLoad_Characters
            } else {
                model.ModelEditor_ModelLoad_Objects
            },
            versions: Dependencies::of(project, !appearance.parts.is_empty(), false),
            animation_files: owner.open().map_or(0, |s| s.animation_files_version()),
            appearance,
            texturing: settings.viewport.Viewport_Enable_Texturing,
            masks: settings.viewport.Viewport_Enable_Model_Masks,
        })
    }
}

#[derive(Clone, PartialEq)]
pub struct Key {
    pub variables: sb_clip::pose_layers::VariableOverrides,
    pub source: Option<u32>,
    pub doc: Option<DocId>,
    version: Option<u32>,
    pub animation: Option<u32>,
    pub subject: Option<SubjectKey>,
    params: Vec<(DocId, u64)>,
    pub mask: Option<MaskChoice>,
    magic: (i32, bool),
    pub media: super::media::Key,
}

impl Key {
    pub fn of(project: &Project, view: u32, choices: &Choices) -> Result<Self> {
        let slots = project.parts.get::<TimeActViews>()?;
        let slot = slots.get(view)?;
        let banks = project.parts.get::<TimeActBanks>()?;
        let source = slot.source().map(|id| banks.source(id)).transpose()?;
        let doc = source.and_then(TimeActSource::open).map(|s| s.doc);
        let active = choices.model.and_then(|id| banks.source(id).ok()).or(source);
        let subject = match (active, source) {
            (Some(s), Some(owner)) if !s.rules.is_behavior() => Some(SubjectKey::of(project, s, owner, choices)?),
            _ => None,
        };
        let mask =
            choices.mask.filter(|(id, _)| subject.as_ref().is_some_and(|m| *id == m.source)).map(|(_, mask)| mask);
        let mut params = Params::of(project).versions();
        let settings = project.shared.get::<Settings>();
        let opts = &settings.time_act_editor;
        Ok(Self {
            variables: choices.variables.clone(),
            source: slot.source(),
            doc,
            version: doc.and_then(|id| project.documents().version(id)),
            animation: slot.animation(),
            subject,
            media: super::media::Key::of(project, &settings, &mut params),
            params,
            mask,
            magic: (opts.TimeActEditor_Cast_Magic_ID, opts.TimeActEditor_Cast_Magic_Charged),
        })
    }

    pub fn docs(&self) -> Vec<DocId> {
        let mut docs: Vec<_> = self.doc.into_iter().chain(self.params.iter().map(|p| p.0)).collect();
        if let Some(subject) = &self.subject {
            docs.extend(subject.versions.docs())
        }
        if let Some((list, edits, _)) = self.media.audio {
            docs.extend([list, edits])
        }
        docs.sort_by_key(|id| id.0);
        docs.dedup();
        docs
    }

    pub fn matches_transport(&self, other: &Self) -> bool {
        self.source == other.source && self.animation == other.animation
    }
}

pub struct Snapshot {
    pub key: Key,
    pub params: Params,
    pub mask: Option<Vec<bool>>,
    pub request: Option<Request>,
    pub def: Option<Arc<TimeActDef>>,
}

impl Snapshot {
    pub fn read(project: &Project, key: Key) -> Result<Self> {
        let banks = project.parts.get::<TimeActBanks>()?;
        let def = key
            .source
            .and_then(|id| banks.source(id).ok())
            .and_then(|source| project.parts.get::<TimeActAssets>().ok()?.def(&source.name).cloned());
        let request = if let Some(uid) = key.animation {
            let (source, entry, animation) = banks.find_animation(uid)?;
            Some(Request::new(source, entry, animation, def.as_deref()))
        } else {
            None
        };
        let mask = key.mask.and_then(|row| row.masks(project, &key.subject.as_ref()?.name).ok());
        Ok(Self { key, mask, request, def, params: Params::of(project) })
    }
}
