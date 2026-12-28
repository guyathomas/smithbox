//! Material lookups follow the renderer. Select a type to disambiguate an
//! MTD and a MATBIN of the same name.
mod catalog;
mod edit;
mod report;

use super::super::{
    source::{change, status, Group},
    tools::vanilla::refused,
    Checked, EditorPart, Hints, Issue, Kind, Tool, ToolCall, ToolError, ToolResult,
};
use ed_material::{
    bank::{Binder, MaterialBank, MaterialFile, VanillaMaterials},
    edit::{self as editing, EditMaterials, MaterialViews},
    material::{
        check, same_name, short_name, Change, EntryField, EntryList, Field, FieldValue, Material, MaterialSource,
        Severity, Templates, ValueOperation,
    },
};
use edit::{add_material_entries, remove_material_entries, set_material_values};
use sb_contract::{HistoryId, Project, Registry};
use sb_edit::Edit;
use serde_json::{json, Value};
use std::sync::Arc;

pub(super) fn register(r: &mut Registry) {
    r.service::<dyn EditorPart>(Arc::new(Part));
    Group::new("materials", catalog::tools).register(r);
}

struct Part;
impl EditorPart for Part {
    fn name(&self) -> &'static str {
        "materials"
    }
    fn id(&self) -> &'static str {
        "material"
    }
    fn require(&self, p: &Project) -> ToolResult<()> {
        if p.parts.get::<MaterialBank>().is_err() {
            return Err(ToolError::new("The Material Editor is not enabled for this project."));
        }
        let views = p.parts.get::<MaterialViews>()?;
        if views.get(views.active()).is_err() {
            return Err(ToolError::new("The Material Editor has no open view."));
        }
        Ok(())
    }
    fn history(&self, p: &Project, _: &ToolCall) -> ToolResult<HistoryId> {
        Ok(editing::history(p.parts.get::<MaterialViews>()?.active()))
    }
    fn words(&self) -> (&'static str, &'static str) {
        ("material", "material(s)")
    }
    fn not_saved(&self, files: &[String]) -> String {
        format!(
            "Not saved: {}. A material with a check error is refused (get_material shows checks).",
            files.join(", ")
        )
    }
    fn compare(&self, c: &ToolCall) -> ToolResult<Value> {
        report::compare(c)
    }
    fn revert(&self, c: &ToolCall) -> ToolResult<Value> {
        report::revert(c)
    }
    fn check(&self, c: &ToolCall) -> ToolResult<Checked> {
        report::checks(c)
    }
}

fn wanted(c: &ToolCall, all: bool) -> ToolResult<Option<MaterialSource>> {
    match c.text("type").trim().to_ascii_lowercase().as_str() {
        "" => Ok(None),
        "all" if all => Ok(None),
        "mtd" => Ok(Some(MaterialSource::Mtd)),
        "matbin" => Ok(Some(MaterialSource::Matbin)),
        _ => Err(ToolError::new(if all {
            "type must be 'mtd', 'matbin' or 'all'."
        } else {
            "type must be 'mtd' or 'matbin'."
        })),
    }
}

struct Resolved<'a> {
    binder: &'a Binder,
    file: &'a MaterialFile,
    material: &'a Material,
    name: &'a str,
}
fn resolve<'a>(p: &'a Project, c: &ToolCall, given: &str) -> ToolResult<Resolved<'a>> {
    Part.require(p)?;
    if given.trim().is_empty() {
        return Err(ToolError::new("A material name is required. Use list_materials to see them."));
    }
    let bank = p.parts.get::<MaterialBank>()?;
    let ty = wanted(c, false)?;
    let id = match ty {
        Some(ty) => bank.file_named(ty, short_name(given.trim())),
        None => bank.file_of(given.trim()),
    };
    let Some((binder, file, material)) = id.and_then(|id| bank.material(id).ok()) else {
        let suffix = ty.map_or_else(String::new, |t| format!(" as {}", t.name()));
        return Err(ToolError::new(format!(
            "Material '{given}' not found{suffix}. Use list_materials to see the names."
        )));
    };
    Ok(Resolved { binder, file, material, name: short_name(&file.key) })
}

fn list_materials(c: &ToolCall) -> ToolResult<Value> {
    c.read(|p| {
        Part.require(p)?;
        let ty = wanted(c, true)?;
        let filter = c.trimmed("filter").map(str::to_lowercase);
        let shader = c.trimmed("shader").map(str::to_lowercase);
        let offset = c.integer("offset").max(0) as usize;
        let limit = c.limit("limit", 1000);
        let mut materials = vec![];
        let mut total = 0;
        for binder in p.parts.get::<MaterialBank>()?.binders() {
            if ty.is_some_and(|t| t != binder.source) {
                continue;
            }
            for file in binder.files() {
                let name = short_name(&file.key);
                if filter.as_ref().is_some_and(|q| !name.to_lowercase().contains(q)) {
                    continue;
                }
                let path = file.material().map(|m| m.shader_path());
                if shader.as_ref().is_some_and(|q| !path.unwrap_or_default().to_lowercase().contains(q)) {
                    continue;
                }
                if total >= offset && materials.len() < limit {
                    materials.push(json!({"name":name,"type":binder.source.name(),"binder":binder.name,"shader":path,
                        "unreadable":path.is_none().then_some(true),"modified":file.is_modified().then_some(true)}));
                }
                total += 1;
            }
        }
        Ok(json!({"total":total,"offset":offset,"materials":materials}))
    })
}

fn get_material(c: &ToolCall) -> ToolResult<Value> {
    c.read(|p|{
        let found=resolve(p,c,c.text("name"))?;
        let material=found.material;
        let checks=check(material).into_iter().map(|f|json!({"severity":format!("{:?}",f.severity),"check":f.code,"target":(!f.target.trim().is_empty()).then_some(f.target)})).collect::<Vec<_>>();
        let params=material.list(EntryList::Params).filter_map(|entry|{
            let value=entry.value()?;
            Some(json!({"name":entry.name(),"type":value.value_type()?.name(),"value":value.text()}))
        }).collect::<Vec<_>>();
        let body=match material{
            Material::Mtd(m)=>{
                let textures=m.textures.iter().map(|t|json!({"type":t.r#type,"path":t.path,"uv":t.uv_number})).collect::<Vec<_>>();
                json!({"shader":m.shader_path,"description":(!m.description.trim().is_empty()).then_some(&m.description),"params":params,"textures":textures})
            }
            Material::Matbin(m)=>{
                let samplers=m.samplers.iter().map(|t|json!({"type":t.r#type,"path":t.path})).collect::<Vec<_>>();
                json!({"shader":m.shader_path,"sourcePath":m.source_path,"params":params,"samplers":samplers})
            }
        };
        Ok(json!({"name":found.name,"type":found.binder.source.name(),"binder":found.binder.name,
            "modified":found.file.is_modified().then_some(true),"material":body,"checks":(!checks.is_empty()).then_some(checks)}))
    })
}

fn select_material(c: &ToolCall) -> ToolResult<Value> {
    c.navigate(|p| {
        let found = resolve(p, c, c.text("name"))?;
        let result =
            json!({"selected":found.name,"type":found.binder.source.name(),"note":"Shown in the Material Editor."});
        let view = p.parts.get::<MaterialViews>()?.active();
        let file = found.file.id;
        editing::reveal(p, view, &[file]);
        Ok(result)
    })
}
