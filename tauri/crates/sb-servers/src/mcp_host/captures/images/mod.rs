//! Unlike the viewport tools these use the editors' readers and the
//! offscreen model-thumbnail cache. No editor selection needs to change.
mod catalog;
mod texture;

use super::*;
use sb_contract::TaskContext;
use sb_render::preview::{self, ModelPreviewEntry, ModelPreviewKind};
use texture::{render_icon, render_texture};

fn tool(name: &str) -> Vec<Tool> {
    catalog::tools().into_iter().filter(|t| t.name == name).collect()
}

pub(super) fn register(r: &mut Registry) {
    Group::new("params", || tool("render_icon")).register(r);
    Group::new("textures", || tool("render_texture")).register(r);
    Group::new("models", || tool("render_model_thumbnail"))
        .when(|p| sb_core::app_host::descriptor(p).is_ok_and(|d| d.enable_model_editor))
        .register(r);
}

fn render_model_thumbnail(c: &ToolCall) -> ToolResult<Reply> {
    let project = c.project()?;
    check_save(c)?;
    let model = c.text("model");
    let id = c
        .trimmed("model")
        .ok_or_else(|| ToolError::new("A model name is required (e.g. c1000)."))?
        .to_ascii_lowercase();
    let kind = match id.as_bytes()[0] {
        b'c' => ModelPreviewKind::Character,
        b'a' | b'o' => ModelPreviewKind::Asset,
        b'm' => ModelPreviewKind::MapPiece,
        _ => {
            return Err(ToolError::new(format!(
                "'{model}' is not a character (c), asset (aeg / o) or map piece (m) model name."
            )))
        }
    };
    let map_id = c.trimmed("map").map(str::to_owned);
    if kind == ModelPreviewKind::MapPiece && map_id.is_none() {
        return Err(ToolError::new("A map piece needs 'map' (e.g. m10_00_00_00)."));
    }
    let entry = ModelPreviewEntry { id, kind, map_id };
    c.progress(&format!("Rendering {}", entry.id), None);
    let cx = TaskContext::detached(c.host(), Some(project));
    let pixels = preview::model(&cx, &entry)
        .map_err(|e| ToolError::new(format!("{model} could not be rendered: {}. Check get_recent_logs.", e.message)))?
        .ok_or_else(|| {
            ToolError::new(format!(
                "{model} could not be rendered: no such model, or it failed to load. Check get_recent_logs."
            ))
        })?;
    let info = json!({"model":entry.id,"kind":entry.kind,"map":entry.map_id,"shading":"flat"});
    picture(c, project, pixels, info)
}
