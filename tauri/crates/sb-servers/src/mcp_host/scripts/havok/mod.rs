//! Non-behavior Havok files. The behavior graph tools reuse the same
//! binder identity, object naming, property types and undo implementation.
mod catalog;
mod fields;
mod references;
mod source;

use super::super::{
    source::{change_at, components, current, vector, Group},
    tools::vanilla::refused,
    EditorPart, Hints, Kind, Tool, ToolCall, ToolError, ToolResult,
};
use ed_havok::{
    bank::{self, Category, HavokBank, HavokBinder},
    doc_model::{class_of, HavokAction, HavokDoc, HavokDocs, Outline, Place},
    editor_ui::{self, HavokViews},
};
pub(super) use fields::{describe, resolve, set_fields};
pub(super) use references::{Node, References};
use sb_contract::{Description, DocId, HistoryId, Project, ProjectId, Registry, TaskContext};
use sb_edit::Edit;
use sb_havok::HavokDocument;
use sb_project::{
    project_model::{uses_bhv_behaviors, ProjectModel},
    vfs::VfsPath,
};
use serde_json::{json, Value};
pub(super) use source::{binders, view, Binder, File};
use std::sync::Arc;

pub(super) fn register(r: &mut Registry) {
    r.service::<dyn EditorPart>(Arc::new(Part));
    Group::new("havok", catalog::tools).register(r);
}

struct Part;
impl EditorPart for Part {
    fn name(&self) -> &'static str {
        "havok"
    }
    fn id(&self) -> &'static str {
        bank::HAVOK
    }
    fn require(&self, p: &Project) -> ToolResult<()> {
        view(p, bank::HAVOK).map(|_| ())
    }
    fn history(&self, p: &Project, _: &ToolCall) -> ToolResult<HistoryId> {
        view(p, bank::HAVOK)
    }
    fn words(&self) -> (&'static str, &'static str) {
        ("Havok file", "Havok file(s)")
    }
}

fn categories() -> impl Iterator<Item = Category> {
    Category::ALL.into_iter().filter(|mode| *mode != Category::Behavior)
}

fn category(c: &ToolCall) -> ToolResult<Category> {
    let key = c.text("category");
    let name = key.trim().replace([' ', '-'], "_");
    if name.eq_ignore_ascii_case("behavior") || name.eq_ignore_ascii_case("behaviors") {
        return Err(ToolError::new(
            "Behaviors have their own tools: list_behavior_files and the other *_behavior_* tools.",
        ));
    }
    categories().find(|m|m.name().eq_ignore_ascii_case(&name)).ok_or_else(||ToolError::new(format!(
         "Unknown category '{key}'. Use 'animation', 'character', 'map_collision', 'asset_collision', 'navmesh', 'cutscene', 'part_collidable' or 'rumble'.")))
}

fn page(c: &ToolCall, rows: Vec<Value>, key: &str) -> Value {
    let offset = c.integer("offset");
    let total = rows.len();
    let items = rows.into_iter().skip(offset.max(0) as usize).take(c.limit("limit", 1000)).collect::<Vec<_>>();
    json!({"offset":offset,"total":total,(key):items})
}

fn list_havok_files(c: &ToolCall) -> ToolResult<Value> {
    if c.trimmed("category").is_none() {
        return c.read(|p| {
            Part.require(p)?;
            let loc = &p.parts.get::<ProjectModel>()?.locator;
            let list = categories()
                .map(|m| json!({"category":m.name().to_ascii_lowercase(),"binders":m.binders(loc).len()}))
                .collect::<Vec<_>>();
            Ok(json!({"categories":list}))
        });
    }
    let mode = category(c)?;
    let mut result = if c.trimmed("binder").is_none() {
        page(c, binders(c, mode)?, "binders")
    } else {
        let binder = Binder::open(c, mode)?;
        let mut page = page(c, binder.files(c, true)?, "files");
        page["binder"] = binder.name.into();
        page
    };
    result["category"] = mode.name().to_ascii_lowercase().into();
    Ok(result)
}

fn get_havok_file(c: &ToolCall) -> ToolResult<Value> {
    let file = File::open(c, category(c)?)?;
    c.read_at(file.project, |p| {
        let doc = file.get(p)?;
        let data = doc.document();
        let outline = doc.by_structure(Outline::new);
        let refs = References::outline(data, &outline);
        let mut result =
            json!({"category":file.category.name().to_ascii_lowercase(),"binder":file.binder,"file":file.name});
        if let Some(name) = c.trimmed("object") {
            let target = refs.find(name)?;
            result["object"] = json!(target.key);
            result["class"] = json!(target.class);
            result["fields"] = describe(data, &refs, target)?;
            let names = outline
                .children(data, &target.place)
                .iter()
                .take(64)
                .map(|place| refs.display(data, place))
                .collect::<Vec<_>>();
            result["children"] = json!(names);
        } else {
            let query = c.trimmed("filter").unwrap_or_default().to_lowercase();
            let matching = refs
                .all
                .iter()
                .filter(|r| r.key.to_lowercase().contains(&query) || r.class.to_lowercase().contains(&query))
                .collect::<Vec<_>>();
            let rows = matching
                .iter()
                .take(500)
                .map(|node| {
                    let count = outline.children(data, &node.place).len();
                    json!({"object":node.key,"class":node.class,"children":(count>0).then_some(count)})
                })
                .collect::<Vec<_>>();
            result["total"] = matching.len().into();
            result["objects"] = Value::Array(rows);
            if matching.len() > 500 {
                result["note"] = "First 500; pass filter to narrow.".into()
            }
            if p.documents().is_unsaved(doc.id) {
                result["modified"] = true.into()
            }
        }
        Ok(result)
    })
}

fn set_havok_fields(c: &ToolCall) -> ToolResult<Value> {
    c.require_edits()?;
    let file = File::open(c, category(c)?)?;
    change_at(c, file.project, |p| {
        let doc = file.get(p)?;
        let refs = References::outline(doc.document(), &doc.by_structure(Outline::new));
        let target = refs.find(c.text("object"))?;
        set_fields(c, p, &file, target, "object")
    })
}

fn select_havok_file(c: &ToolCall) -> ToolResult<Value> {
    let file = File::open(c, category(c)?)?;
    c.navigate(|p| {
        file.select(p, None)?;
        Ok(json!({"selected":format!("{} / {}",file.binder,file.name),"note":"Shown in the Havok Editor."}))
    })
}
