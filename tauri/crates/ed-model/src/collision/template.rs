//! An hkp box has no mesh storage, material or MOPP settings. Use the
//! first supported object mesh in the game as a template for those fields.
use crate::model_core::{self, ModelBank, ModelBinder, ModelContainer, ModelList, Reading, Source};
use sb_contract::{AppError, Result, TaskContext};
use sb_havok::{HavokDocument, ObjectId};
use sb_hkgeom::{builders::hkp, collision::bodies};
use sb_project::project_model::names::pure_file_name;
use std::sync::Arc;

#[derive(Clone)]
pub(super) struct Template {
    pub name: String,
    pub graph: Arc<HavokDocument>,
    pub shape: ObjectId,
}

#[derive(Clone)]
struct Cache(Option<Template>);
impl sb_contract::Part for Cache {}

fn search(source: &Source, reading: &Reading, file: &ModelContainer) -> Result<Option<Template>> {
    let Some(binder) = ModelBinder::read(source.model.files.fs(), &file.path, reading)? else { return Ok(None) };
    let high = format!("{}_h", file.name);
    for entry in binder.files() {
        let Some(path) = &entry.name else { continue };
        let name = pure_file_name(path);
        let lower = path.to_ascii_lowercase();
        if !lower.contains(".hkx")
            || lower.contains(".hkxpwv")
            || (!name.eq_ignore_ascii_case(&file.name) && !name.eq_ignore_ascii_case(&high))
        {
            continue;
        }
        let Some(graph) = model_core::read_collision(source, name, None, &entry.bytes).document else { continue };
        let shape =
            bodies(&graph.objects)?.into_iter().filter_map(|b| b.shape).find(|&s| hkp::is_supported(&graph.objects, s));
        if let Some(shape) = shape {
            return Ok(Some(Template { name: name.into(), graph, shape }));
        }
    }
    Ok(None)
}

pub(super) fn find(cx: &TaskContext) -> Result<Template> {
    let missing = || AppError::refused("No matching hkp mesh could be found in this game's object files");
    if let Some(hit) = cx.read(|p| Ok(p.parts.get::<Cache>().ok().cloned()))? {
        return hit.0.ok_or_else(missing);
    }
    let (source, mut containers) = cx.read(|p| {
        Ok((Source::of(p)?, p.parts.get::<ModelBank>()?.list(ModelList::Assets).cloned().collect::<Vec<_>>()))
    })?;
    containers.sort_by_cached_key(|c| c.name.to_ascii_lowercase());
    let reading = Reading::new(source.game(), &source.settings)?;
    let mut found = None;
    for file in containers.iter().take(3000) {
        cx.check()?;
        // In particular, some DES objects have Havok 4 files.
        if let Ok(Some(template)) = search(&source, &reading, file) {
            found = Some(template);
            break;
        }
    }
    cx.edit(|p| {
        p.parts.insert(Cache(found.clone()));
        Ok(())
    })?;
    found.ok_or_else(missing)
}
