//! A container can have several TPFs, and more than one texture with a
//! given name. Keep their editor identities across encoding and report
//! ambiguous names before any file access or edits.
mod catalog;
mod transfer;

use super::super::{
    source::{self, Group},
    tools::vanilla::refused,
    EditorPart, Hints, Kind, Tool, ToolCall, ToolError, ToolResult,
};
use ed_texture::{
    bank::{self, Container, ContainerFile, TextureBank, TpfContent},
    edit::{self, TextureViews},
};
use sb_assets::tpf::Texture;
use sb_contract::{DocId, HistoryId, Project, ProjectId, Registry, TaskContext};
use sb_edit::Edit;
use sb_texture::{get_info, is_editable};
use serde_json::{json, Value};
use std::sync::Arc;
use transfer::{export_texture, replace_texture};

pub(super) fn register(r: &mut Registry) {
    r.service::<dyn EditorPart>(Arc::new(Part));
    Group::new("textures", catalog::tools).register(r);
}

struct Part;
impl EditorPart for Part {
    fn name(&self) -> &'static str {
        "textures"
    }
    fn id(&self) -> &'static str {
        bank::EDITOR
    }
    fn require(&self, p: &Project) -> ToolResult<()> {
        if p.parts.get::<TextureBank>().is_err() || p.parts.get::<TextureViews>().is_err() {
            return Err(ToolError::new("The Texture Viewer is not enabled for this project."));
        }
        Ok(())
    }
    fn history(&self, p: &Project, _: &ToolCall) -> ToolResult<HistoryId> {
        let views = p.parts.get::<TextureViews>()?;
        let view = views.active();
        views.get(view).map_err(|_| ToolError::new("The Texture Viewer is not open for this project."))?;
        Ok(edit::history(view))
    }
    fn words(&self) -> (&'static str, &'static str) {
        ("texture", "texture file(s)")
    }
}

pub(crate) struct Open {
    pub project: ProjectId,
    doc: DocId,
}

impl Open {
    pub fn load(c: &ToolCall) -> ToolResult<Self> {
        let given = c.text("file");
        let wanted = c
            .trimmed("file")
            .ok_or_else(|| ToolError::new("A texture file is required (e.g. c1000)."))?
            .replace('\\', "/");
        let (project, path) = c.read(|p| {
            if p.parts.get::<TextureBank>().is_err() {
                return Err(ToolError::new("This project has no Texture Viewer data."));
            }
            let all = bank::containers(p)?;
            let paths = all
                .clone()
                .filter(|f| {
                    f.path.as_str().trim_start_matches('/').eq_ignore_ascii_case(wanted.trim_start_matches('/'))
                })
                .collect::<Vec<_>>();
            if let [found] = paths.as_slice() {
                return Ok((p.id, found.path.clone()));
            }
            let names = all.clone().filter(|f| f.name.eq_ignore_ascii_case(&wanted)).collect::<Vec<_>>();
            if let [found] = names.as_slice() {
                return Ok((p.id, found.path.clone()));
            }
            if names.len() > 1 {
                let list = names.iter().take(12).map(|f| f.path.as_str()).collect::<Vec<_>>().join(", ");
                return Err(ToolError::new(format!("'{given}' matches {} files; give the path: {list}", names.len())));
            }
            let mut seen = std::collections::HashSet::new();
            let start = wanted.to_lowercase();
            let like = all
                .filter_map(|f| {
                    let key = f.name.to_lowercase();
                    (key.starts_with(&start) && seen.insert(key)).then_some(f.name.as_str())
                })
                .take(12)
                .collect::<Vec<_>>();
            let hint = if like.is_empty() { String::new() } else { format!(" Did you mean: {}?", like.join(", ")) };
            Err(ToolError::new(format!("Texture file '{given}' not found.{hint}")))
        })?;
        c.progress(&format!("Reading {}", path.file_name()), None);
        let cx = TaskContext::detached(c.host(), Some(project));
        let doc = bank::open(&cx, &path).map_err(|_| {
            ToolError::new(format!(
                "{} could not be read, or holds no textures. Check get_recent_logs.",
                path.file_name()
            ))
        })?;
        Ok(Self { project, doc })
    }

    pub fn get<'a>(&self, p: &'a Project) -> ToolResult<&'a Container> {
        let container = p.parts.get::<TextureBank>()?.container(self.doc)?;
        if container.files().is_empty() {
            return Err(ToolError::new(format!(
                "{} could not be read, or holds no textures. Check get_recent_logs.",
                container.entry.name
            )));
        }
        Ok(container)
    }
}

fn leaf(file: &ContainerFile) -> &str {
    file.name.rsplit(['\\', '/']).next().unwrap_or_default()
}

pub(crate) fn textures(container: &Container) -> impl Iterator<Item = (&ContainerFile, &TpfContent, u32, &Texture)> {
    container.tpfs().flat_map(|(file, content)| content.textures().map(move |(id, t)| (file, content, id, t)))
}

fn require<'a>(c: &ToolCall, container: &'a Container) -> ToolResult<(&'a TpfContent, u32, &'a Texture)> {
    let wanted =
        c.trimmed("texture").ok_or_else(|| ToolError::new("A texture name is required. Use get_texture_info."))?;
    let tpf = c.trimmed("tpf").map(str::to_lowercase);
    let found = textures(container)
        .filter(|(file, _, _, t)| {
            t.name.eq_ignore_ascii_case(wanted) && tpf.as_ref().is_none_or(|q| file.name.to_lowercase().contains(q))
        })
        .collect::<Vec<_>>();
    match found.as_slice() {
        [(_, content, id, texture)] => Ok((content, *id, texture)),
        [] => {
            let suffix = c.trimmed("tpf").map(|t| format!(" in {t}")).unwrap_or_default();
            Err(ToolError::new(format!(
                "{} has no texture '{wanted}'{suffix}. Use get_texture_info.",
                container.entry.name
            )))
        }
        _ => {
            let files = found.iter().map(|(f, ..)| leaf(f)).collect::<Vec<_>>().join(", ");
            Err(ToolError::new(format!(
                "'{wanted}' is in {} TPFs of {}; give tpf: {files}",
                found.len(),
                container.entry.name
            )))
        }
    }
}

fn get_texture_info(c: &ToolCall) -> ToolResult<Value> {
    let open = Open::load(c)?;
    let filter = c.text("filter").trim().to_lowercase();
    let (file, modified, items) = c.read_at(open.project, |p| {
        let container = open.get(p)?;
        let items = textures(container)
            .filter(|(_, _, _, t)| t.name.to_lowercase().contains(&filter))
            .take(1000)
            .map(|(f, content, _, t)| (leaf(f).to_owned(), f.is_modified(), content.tpf.clone(), t.clone()))
            .collect::<Vec<_>>();
        Ok((container.entry.path.as_str().to_owned(), p.documents().is_unsaved(container.doc), items))
    })?;
    let entries = items
        .into_iter()
        .map(|(name, changed, tpf, texture)| {
            let info = get_info(&tpf, &texture);
            json!({
                "name":texture.name,"tpf":name,"width":info.width,"height":info.height,
                "mips":info.mip_levels,"format":info.format_name(),"formatByte":texture.format,
                "type":format!("{:?}",info.kind),"editable":is_editable(Some(&tpf)),
                "modified":changed.then_some(true)
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({"file":file,"modified":modified.then_some(true),"textures":entries}))
}
