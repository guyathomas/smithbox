//! ModelCharacterPreview.cs and ModelMaskToggler.cs. Both act only on the current view.
use ed_preview::composition::{is_composite, Appearance, Characters};
use ed_preview::wardrobe::{describe, mask_visibility, Dependencies, Dressing, MaskChoice, NamedPart};
use sb_contract::event::ViewChange;
use sb_contract::{AppError, DocId, Project, Registry, Result};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::model_core::{ModelBank, ModelDoc, ModelView, ModelViews, ObjectKind};

#[derive(Default)]
pub(crate) struct Preview {
    choices: Dressing,
    assigned: Option<DocId>,
    masks: Option<(DocId, MaskChoice)>,
    mask_version: Option<(DocId, u64)>,
}

impl Preview {
    pub(crate) fn dependencies(&self, project: &Project, model: &ModelDoc) -> Dependencies {
        let mask = self.masks.is_some_and(|(doc, _)| doc == model.id);
        Dependencies::of(project, is_composite(&model.name), mask)
    }

    pub(crate) fn appearance(&self, project: &Project, model: &ModelDoc) -> Result<Option<Appearance>> {
        if !is_composite(&model.name)
            || (!project.shared.get::<Settings>().model_editor.ModelEditor_ModelLoad_Parts
                && self.assigned != Some(model.id))
        {
            return Ok(None);
        }
        Ok(Some(self.choices.resolve(&Characters::of(project)?, None)))
    }
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct PreviewSubject {
    doc: DocId,
    name: String,
    parent: String,
    composite: bool,
    choices: Dressing,
    parts: Vec<NamedPart>,
    masks: Option<MaskChoice>,
}

fn subject(project: &Project, view: u32) -> Result<Option<PreviewSubject>> {
    let view = project.parts.get::<ModelViews>()?.get(view)?;
    let Some(id) = view.model() else { return Ok(None) };
    let bank = project.parts.get::<ModelBank>()?;
    let model = bank.open(id)?;
    let preview = &view.preview;
    let parts = match preview.appearance(project, model)? {
        Some(appearance) => describe(project, &appearance)?,
        None => vec![],
    };
    Ok(Some(PreviewSubject {
        doc: id,
        name: model.name.clone(),
        parent: bank.container(model.container)?.name.clone(),
        composite: is_composite(&model.name),
        choices: preview.choices.clone(),
        parts,
        masks: preview.masks.filter(|(doc, _)| *doc == id).map(|(_, mask)| mask),
    }))
}

#[derive(Debug, Deserialize, TS)]
struct Assign {
    view: u32,
    doc: DocId,
    choices: Dressing,
}

fn current(project: &Project, view: u32, doc: DocId) -> Result<&ModelDoc> {
    if project.parts.get::<ModelViews>()?.get(view)?.model() != Some(doc) {
        return Err(AppError::conflict("This view has changed models"));
    }
    project.parts.get::<ModelBank>()?.open(doc)
}

fn assign(project: &mut Project, args: Assign) -> Result<()> {
    let model = current(project, args.view, args.doc)?;
    if !is_composite(&model.name) {
        return Err(AppError::invalid("Only c0000 can wear character parts"));
    }
    args.choices.validate(&Characters::of(project)?)?;
    let preview = &mut project.parts.get_mut::<ModelViews>()?.get_mut(args.view)?.preview;
    preview.choices = args.choices;
    preview.assigned = Some(args.doc);
    ModelViews::emit(project, args.view, ViewChange::Filter);
    Ok(())
}

#[derive(Debug, Deserialize, TS)]
struct Toggle {
    view: u32,
    doc: DocId,
    choice: Option<MaskChoice>,
}

fn toggle(project: &mut Project, args: Toggle) -> Result<()> {
    let model = current(project, args.view, args.doc)?;
    let masks = args.choice.map(|choice| choice.masks(project, &model.name)).transpose()?;
    let flver = model.flver();
    let visibility: Vec<_> = model
        .objects(ObjectKind::Mesh)
        .iter()
        .zip(&flver.meshes)
        .map(|(&id, mesh)| {
            let material = flver.materials.get(mesh.material_index as usize).map(|item| item.name.as_str());
            (id, masks.as_ref().is_none_or(|values| mask_visibility(material, values)))
        })
        .collect();
    let version = Dependencies::of(project, false, args.choice.is_some()).masks;
    let view: &mut ModelView = project.parts.get_mut::<ModelViews>()?.get_mut(args.view)?;
    view.preview.masks = args.choice.map(|choice| (args.doc, choice));
    view.preview.mask_version = version;
    for (id, visible) in visibility {
        view.set_preview_visible(id, visible);
    }
    ModelViews::emit(project, args.view, ViewChange::Filter);
    Ok(())
}

/// Only reapply on a changed NPC table so manual visibility overrides survive ordinary redraws.
pub(crate) fn refresh_mask(project: &mut Project, view: u32) -> Result<()> {
    let current = project.parts.get::<ModelViews>()?.get(view)?;
    let Some((doc, choice)) = current.preview.masks else { return Ok(()) };
    if current.model() != Some(doc) || current.preview.mask_version == Dependencies::of(project, false, true).masks {
        return Ok(());
    }
    let model = project.parts.get::<ModelBank>()?.open(doc)?;
    let choice = choice.masks(project, &model.name).is_ok().then_some(choice);
    toggle(project, Toggle { view, doc, choice })
}

pub fn register(r: &mut Registry) {
    r.query("model/preview/subject", subject);
    r.edit("model/preview/dress", assign);
    r.edit("model/preview/masks", toggle);
}
