//! A shared image result for editor, texture and offscreen previews. Only
//! the returned PNG is shrunk. Saved and named images stay full-size.
mod fit;
mod images;
mod inspect;

use super::{
    source::{self, Group},
    Kind, Reply, Tool, ToolCall, ToolError, ToolResult,
};
use sb_contract::{ProjectId, Registry};
use sb_render::capture::SnapshotPixels;
use serde_json::{json, Value};
use std::{path::Path, sync::Arc};

pub(super) fn register(r: &mut Registry) {
    Group::always(inspect::tools).register(r);
    images::register(r);
}

fn limit(c: &ToolCall) -> usize {
    c.given_integer("maxSide").unwrap_or(768).clamp(64, 1536) as usize
}

pub(super) fn check_save(c: &ToolCall) -> ToolResult<()> {
    if let Some(path) = c.trimmed("saveTo") {
        c.require_file_access()?;
        if !Path::new(path).is_absolute() {
            return Err(ToolError::new(format!("'{path}' is not a full path. Give an absolute path ending in .png.")));
        }
        if !path.to_ascii_lowercase().ends_with(".png") {
            return Err(ToolError::new(format!("'{path}' doesn't end in .png.")));
        }
    }
    Ok(())
}

pub(super) fn picture(c: &ToolCall, id: ProjectId, pixels: Arc<SnapshotPixels>, info: Value) -> ToolResult<Reply> {
    check_save(c)?;
    let name = c.trimmed("name");
    let path = c.trimmed("saveTo");
    let width = pixels.width as usize;
    let height = pixels.height as usize;
    if width == 0 || height == 0 || width.checked_mul(height).and_then(|n| n.checked_mul(4)) != Some(pixels.rgba.len())
    {
        return Err(ToolError::new("The image could not be read back from the GPU. Try again."));
    }
    let scaled = if width.max(height) <= limit(c) {
        pixels.clone()
    } else {
        Arc::new(fit::fit(width, height, limit(c), |y, line| {
            let row = y * width * 4;
            line.copy_from_slice(&pixels.rgba[row..row + width * 4])
        }))
    };
    let png = scaled.png()?;
    c.read_at(id, |_| Ok(()))?;
    if let Some(dest) = path {
        c.require_file_access()?;
        let bytes = if Arc::ptr_eq(&scaled, &pixels) { None } else { Some(pixels.png()?) };
        let staged = sb_settings::stage_file(Path::new(dest), bytes.as_deref().unwrap_or(&png))
            .map_err(|err| ToolError::new(format!("Couldn't save the image to '{dest}': {}", err.message)))?;
        source::publish(c, id, staged)?;
    }
    if let Some(name) = name {
        c.host().shared.get::<inspect::Store>().insert(name, pixels);
    }
    Ok(Reply::picture(
        png,
        json!({
            "info":info,"width":scaled.width,"height":scaled.height,"sourceWidth":width,"sourceHeight":height,
            "savedTo":path,"name":name
        }),
    ))
}
