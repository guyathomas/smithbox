//! The model that a view copies from, which no view needs to show.

use std::collections::HashMap;
use std::sync::Arc;

use sb_assets::flver::flver2::Flver2;
use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, ListRow, ListSource, Part, Project, Registry, Result, TaskContext};
use sb_core::matching::contains_ignore_case;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use crate::model_core::{
    flver_for_reading, is_same, models_in, text, ModelBank, ModelContainer, ModelList, ModelViews,
};
use crate::model_edits::OfView;
use crate::ui_lists::RefIds;

pub(super) fn register(r: &mut Registry) {
    r.list("model/pick-file", Arc::new(Files));
    r.task("model/transfer/pick", |cx, args: Pick| pick(&cx, args));
    r.query("model/transfer/source", source);
    r.query("model/transfer/find-dummies", find_dummies);
}

/// `model/pick-file` with `{ text }`: the files with models whose name has the text in it, of all lists. None without a text.
struct Files;

#[derive(Deserialize)]
struct OfFiles {
    text: String,
}

/// Those with a FLVER.
const LISTS: [ModelList; 4] = [ModelList::Characters, ModelList::Assets, ModelList::Parts, ModelList::MapPieces];

impl ListSource for Files {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let OfFiles { text } = OfFiles::deserialize(of).map_err(|error| AppError::invalid(error.to_string()))?;
        let (bank, text) = (project.parts.get::<ModelBank>()?, text.trim());
        if text.is_empty() {
            return Ok(ListContent::default());
        }
        let files = LISTS.into_iter().flat_map(|list| bank.list(list));
        let mut files: Vec<&ModelContainer> = files.filter(|file| contains_ignore_case(&file.name, text)).collect();
        files.sort_by_cached_key(|file| (file.name.to_uppercase(), file.id));
        files.dedup_by_key(|file| file.id);
        Ok(ListContent { rows: files.into_iter().map(|file| file.id).collect(), docs: Vec::new() })
    }

    fn rows(&self, project: &Project, _of: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let bank = project.parts.get::<ModelBank>()?;
        let row = |id: &u32| match bank.container(*id) {
            Ok(file) => ListRow::new(*id, vec![file.name.clone(), file.path.as_str().to_owned()]),
            Err(_) => ListRow::gone(*id),
        };
        Ok(ids.iter().map(row).collect())
    }

    /// The page starts a task with the file.
    fn select(&self, _project: &mut Project, _of: &Json, _selection: ListSelection) -> Result<()> {
        Ok(())
    }
}

/// Reads a model with its unsaved edits.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "PickModelSource")]
pub struct Pick {
    pub view: u32,
    pub file: u32,
    /// Which of the file's models. Null for the one that is named like the file, or else the first.
    pub name: Option<String>,
}

pub(super) struct Picked {
    pub id: u32,
    pub file: u32,
    pub file_name: String,
    pub name: String,
    pub models: Vec<String>,
    pub flver: Arc<Flver2>,
}

/// Reads the models of a file and one of them.
pub(super) fn read(cx: &TaskContext, file: u32, wanted: Option<&str>) -> Result<Picked> {
    let (id, file_name) = cx.edit(|project| {
        let name = project.parts.get::<ModelBank>()?.container(file)?.name.clone();
        Ok((project.new_id(), name))
    })?;
    cx.message(&file_name);
    let models = models_in(cx, file)?;
    let named = |name: &str| models.iter().find(|model| is_same(model, name));
    let name = match wanted {
        Some(name) => named(name),
        None => named(&file_name).or(models.first()),
    };
    let failed = |name: &str, error: AppError| {
        let message =
            cx.shared().get::<sb_settings::Localization>().format("MODEL_Transfer_Source_Read_Failed", &[&name]);
        let reason = error.to_string();
        AppError { message, ..error }.with_details(reason)
    };
    let Some(name) = name.cloned() else {
        let name = wanted.unwrap_or(&file_name);
        return Err(failed(name, AppError::not_found("The file has no such model")));
    };
    let flver = flver_for_reading(cx, file, &name).map_err(|error| failed(&name, error))?;
    Ok(Picked { id, file, file_name, name, models, flver })
}

/// By view.
#[derive(Default)]
struct Sources(HashMap<u32, Picked>);

impl Part for Sources {}

pub(super) fn forget(project: &mut Project, view: u32) {
    project.parts.get_or_default::<Sources>().0.remove(&view);
}

pub(super) fn picked(project: &Project, view: u32) -> Result<Option<&Picked>> {
    project.parts.get::<ModelViews>()?.get(view)?;
    Ok(project.parts.get::<Sources>().ok().and_then(|sources| sources.0.get(&view)))
}

fn pick(cx: &TaskContext, args: Pick) -> Result<()> {
    let picked = read(cx, args.file, args.name.as_deref())?;
    cx.edit(|project| {
        // The view can have been closed meanwhile, or a later one can have been faster
        let is_open = project.parts.get::<ModelViews>()?.get(args.view).is_ok();
        let sources = &mut project.parts.get_or_default::<Sources>().0;
        if is_open && sources.get(&args.view).is_none_or(|before| before.id < picked.id) {
            sources.insert(args.view, picked);
        }
        Ok(())
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ModelCopySource")]
pub struct Source {
    /// Another one each time a model is picked.
    pub id: u32,
    pub file: u32,
    pub file_name: String,
    pub name: String,
    pub models: Vec<String>,
    pub dummies: Vec<SourceDummy>,
    /// A text for each.
    pub materials: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "ModelSourceDummy")]
pub struct SourceDummy {
    pub id: i16,
    /// With the bones.
    pub text: String,
}

fn source(project: &Project, args: OfView) -> Result<Option<Source>> {
    let Some(picked) = picked(project, args.view)? else { return Ok(None) };
    let flver = &picked.flver;
    let bone = |index: i16| {
        let node = usize::try_from(index).ok().and_then(|index| flver.nodes.get(index));
        node.map_or("-", |node| &node.name)
    };
    let dummies = flver.dummies.iter().map(|dummy| {
        let (parent, attach) = (bone(dummy.parent_bone_index), bone(dummy.attach_bone_index));
        SourceDummy { id: dummy.reference_id, text: format!("[{}] {parent} / {attach}", dummy.reference_id) }
    });
    let materials = flver.materials.iter().map(|material| {
        let mtd = material.mtd.rsplit(['/', '\\']).next().unwrap_or_default();
        text(project, "MODEL_Transfer_Material_Row", &[&material.name, &mtd, &material.textures.len()])
    });
    Ok(Some(Source {
        id: picked.id,
        file: picked.file,
        file_name: picked.file_name.clone(),
        name: picked.name.clone(),
        models: picked.models.clone(),
        dummies: dummies.collect(),
        materials: materials.collect(),
    }))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FindSourceDummies")]
pub struct FindDummies {
    pub view: u32,
    /// Numbers and ranges.
    pub ids: String,
}

/// The places of the dummies with these reference IDs. Null when the text is no list of IDs, and then all are shown.
fn find_dummies(project: &Project, args: FindDummies) -> Result<Option<Vec<usize>>> {
    let (Some(picked), Some(ids)) = (picked(project, args.view)?, RefIds::parse(&args.ids)) else { return Ok(None) };
    let dummies = picked.flver.dummies.iter().enumerate();
    Ok(Some(dummies.filter(|(_, dummy)| ids.contains(dummy.reference_id.into())).map(|(index, _)| index).collect()))
}
