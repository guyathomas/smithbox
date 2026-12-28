//! Copies textures from the binders of other maps into those of one (`MapTextureTransferApply.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ed_texture::bank::{open, pending_file, Container, StoredTpfs, TextureBank};
use ed_texture::edit::{add_copied_tpfs, history};
use sb_contract::{AppError, ErrorCode, Project, Result, TaskContext};
use sb_edit::{edit_and_save, Edit};
use sb_project::vfs::VfsPath;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::names::stem;
use crate::transfer::DirtyBinder;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "MapTextureReview")]
pub(super) struct Review {
    map: String,
    binders: Vec<String>,
    dirty: Vec<DirtyBinder>,
}

impl Review {
    pub(super) fn new(project: &Project, map: String) -> Result<Self> {
        let model = project.parts.get::<sb_project::project_model::ProjectModel>()?;
        let paths = super::binders_of(model, &map);
        let dirty =
            if project.parts.contains::<TextureBank>() { DirtyBinder::collect(project, &paths)? } else { Vec::new() };
        let binders = paths.iter().map(|path| path.as_str().to_owned()).collect();
        Ok(Self { map, binders, dirty })
    }

    // Parts and pieces can write files before copying textures. Reject stale
    // confirmations before the first write, then recheck when adding the TPFs.
    pub(super) fn check(project: &Project, map: &str, confirmed: Option<&Self>) -> Result<()> {
        let now = Self::new(project, map.to_owned())?;
        if let Some(confirmed) = confirmed {
            if *confirmed != now {
                return Err(AppError::conflict("Texture destinations changed after the save confirmation"));
            }
        } else if !now.dirty.is_empty() {
            return Err(AppError::conflict("The destination contains unsaved texture edits"));
        }
        Ok(())
    }
}

/// A texture to copy, and the binder it is copied from.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "CopyMapTexture")]
pub struct TextureRequest {
    pub name: String,
    pub source: String,
}

#[derive(Debug, Clone, Default)]
pub struct Copied {
    pub added: usize,
    /// The smaller versions that came along.
    pub low_detail: usize,
    /// How many binders were written.
    pub saved: usize,
    /// How many were there already.
    pub skipped: usize,
    pub errors: Vec<String>,
}

/// Whether the Texture Editor has its data, which keeps the binders.
pub fn has_bank(cx: &TaskContext) -> Result<bool> {
    cx.read(|project| Ok(project.parts.contains::<TextureBank>()))
}

fn size(container: &Container) -> usize {
    let textures = container.tpfs().flat_map(|(_, content)| &content.tpf.textures);
    textures.map(|texture| texture.bytes.len()).sum()
}

/// Puts each texture into the smallest of the target binders, unless one of them has it, and writes these. Unlike in C# the copies
/// are a step of the Texture Editor, which can take them back.
pub fn copy(cx: &TaskContext, targets: &[VfsPath], requests: &[TextureRequest]) -> Result<Copied> {
    copy_reviewed(cx, targets, requests, None)
}

pub(super) fn copy_reviewed(
    cx: &TaskContext,
    targets: &[VfsPath],
    requests: &[TextureRequest],
    review: Option<&Review>,
) -> Result<Copied> {
    let confirmed = review.map_or(&[][..], |review| review.dirty.as_slice());
    let words: Arc<Localization> = cx.shared().get();
    let mut result = Copied::default();
    let mut is_cancelled = None;
    let mut failed = |result: &mut Copied, key: &str, arguments: &[&str], error: Option<AppError>| {
        if let Some(error) = error.filter(|error| error.code == ErrorCode::Cancelled) {
            is_cancelled = Some(error);
            return;
        }
        let arguments: Vec<_> =
            arguments.iter().map(|argument| argument as &dyn sb_settings::localization::Argument).collect();
        result.errors.push(words.format(key, &arguments));
    };

    let mut docs = Vec::new();
    for path in targets {
        match open(cx, path) {
            Ok(doc) => docs.push(doc),
            Err(error) => failed(&mut result, "MAP_TextureTransfer_Error_Target", &[path.as_str()], Some(error)),
        }
        cx.check()?;
    }
    if docs.is_empty() {
        return Ok(result);
    }
    let (mut held, mut sizes, versions) = cx.read(|project| {
        if let Some(review) = review {
            Review::check(project, &review.map, Some(review))?;
        }
        let bank = project.parts.get::<TextureBank>()?;
        let containers = docs.iter().map(|doc| bank.container(*doc)).collect::<Result<Vec<_>>>()?;
        let names = containers
            .iter()
            .flat_map(|container| container.files())
            .filter(|file| ed_texture::bank::is_tpf_name(&file.name))
            .map(|file| stem(&file.name));
        let versions = containers
            .iter()
            .map(|container| DirtyBinder::check(project, container.doc, &container.entry.path, confirmed))
            .collect::<Result<Vec<_>>>()?;
        Ok((
            names.collect::<HashSet<_>>(),
            containers.iter().map(|container| size(container)).collect::<Vec<_>>(),
            versions,
        ))
    })?;

    let mut order: Vec<&str> = Vec::new();
    let mut by_source: HashMap<&str, Vec<&str>> = HashMap::new();
    for request in requests {
        let names = by_source.entry(&request.source).or_insert_with(|| {
            order.push(&request.source);
            Vec::new()
        });
        names.push(&request.name);
    }
    let mut copies = Vec::new();
    let mut done = 0;
    for path in order {
        let names = &by_source[path];
        let source = match VfsPath::new(path).and_then(|path| StoredTpfs::open(cx, &path)) {
            Ok(source) => source,
            Err(error) => {
                cx.check()?;
                for name in names {
                    failed(&mut result, "MAP_TextureTransfer_Error_Source", &[name, path, &error.message], None);
                }
                continue;
            }
        };
        let mut files = HashMap::new();
        for file in source.files() {
            if let Some(name) = file.name.as_deref().filter(|name| ed_texture::bank::is_tpf_name(name)) {
                files.entry(stem(name)).or_insert(file);
            }
        }
        for name in names {
            cx.message(*name);
            cx.progress(done, requests.len())?;
            done += 1;
            let name = stem(name);
            if held.contains(&name) {
                result.skipped += 1;
                continue;
            }
            if !files.contains_key(&name) {
                failed(&mut result, "MAP_TextureTransfer_Error_Not_In_Source", &[&name, path], None);
                continue;
            }
            // With the version for low detail that the binders of an area have beside it
            for (name, is_low) in [(name.clone(), false), (format!("{name}_l"), true)] {
                let Some(file) = files.get(&name).filter(|_| !held.contains(&name)) else { continue };
                match source.read(file) {
                    Ok(copy) => {
                        let smallest = (0..sizes.len()).min_by_key(|index| sizes[*index]).unwrap_or_default();
                        sizes[smallest] += copy.tpf.textures.iter().map(|texture| texture.bytes.len()).sum::<usize>();
                        held.insert(name);
                        copies.push((docs[smallest], copy));
                        if is_low {
                            result.low_detail += 1;
                        } else {
                            result.added += 1;
                        }
                    }
                    Err(error) => {
                        let message = error.message;
                        failed(&mut result, "MAP_TextureTransfer_Error_Tpf", &[&name, &message], None);
                        break;
                    }
                }
            }
        }
    }
    if let Some(error) = is_cancelled {
        return Err(error);
    }
    if copies.is_empty() {
        return Ok(result);
    }

    cx.check()?;
    let changed: HashSet<_> = copies.iter().map(|(doc, _)| *doc).collect();
    let title = words.get("MAP_TextureTransfer_Confirm_Title").to_owned();
    let report = edit_and_save(
        cx,
        |project| {
            for (&doc, &version) in docs.iter().zip(&versions) {
                project.check_version(doc, version)?;
            }
            let step = add_copied_tpfs(project, 0, &title, copies)?;
            project.execute(history(0), Box::new(step)).map(|_| ())
        },
        |project| docs.iter().filter(|doc| changed.contains(doc)).map(|doc| pending_file(project, *doc)).collect(),
    )?;
    result.saved = report.saved.len();
    for file in report.failed {
        result.errors.push(words.format("MAP_TextureTransfer_Error_Save", &[&file.name]));
    }
    Ok(result)
}
