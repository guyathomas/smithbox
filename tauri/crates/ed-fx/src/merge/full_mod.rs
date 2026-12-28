//! Effect binders are merged by entry. The caller owns compression and the binder header.
use std::collections::HashSet;
use std::sync::Arc;

use sb_containers::BinderFile;
use sb_contract::services::full_mod_merger::{Conflict, FullModMerger, MergeInput, MergeOutput};
use sb_contract::{AppError, Result, TaskContext};
use sb_project::project_model::ProjectModel;

use super::effect;
use crate::core::{
    binders::{classify, FileKind},
    FxBank, GameFormat,
};

pub struct FxMerger;

pub fn is_sfx_binder(path: &str) -> bool {
    let path = path.replace('\\', "/").to_ascii_lowercase();
    (path.starts_with("sfx/") || path.contains("/sfx/")) && path.trim_end_matches(".dcx").ends_with(".ffxbnd")
}

fn is_effect(name: &str) -> bool {
    name.ends_with(".ffx") || name.ends_with(".fxr")
}

/// Preserve the earlier list (including repeated lines) and append new names in source order.
fn union(a: &[u8], b: &[u8]) -> Vec<u8> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (first, bytes) in [(true, a), (false, b)] {
        // Encoding.ASCII and CRLF records, as in the editor. A lone LF is part of a name.
        let ascii: String = bytes.iter().map(|&b| if b.is_ascii() { char::from(b) } else { '?' }).collect();
        for line in ascii.split("\r\n") {
            if !line.is_empty() && (seen.insert(line.to_ascii_lowercase()) || first) {
                out.extend_from_slice(line.as_bytes());
                out.extend(b"\r\n");
            }
        }
    }
    out
}

/// Preserve the id when free. Otherwise stay in the effect or list band where possible.
pub fn free_id_for(files: &[BinderFile], added: &BinderFile, format: &GameFormat) -> Result<i32> {
    let taken: HashSet<_> = files.iter().map(|file| file.id).collect();
    if !taken.contains(&added.id) {
        return Ok(added.id);
    }
    let kind = |file: &BinderFile| {
        let name = file.name.as_deref().unwrap_or_default().to_ascii_lowercase();
        if name.ends_with(format.extension()) {
            1
        } else if name.ends_with(".ffxreslist") {
            2
        } else {
            0
        }
    };
    let target = kind(added);
    let last = files
        .iter()
        .filter(|file| target == 0 || kind(file) == target)
        .map(|file| file.id)
        .max()
        .or_else(|| taken.iter().copied().max())
        .unwrap_or_default();
    (last..=i32::MAX).find(|id| !taken.contains(id)).ok_or_else(|| AppError::invalid("No free FX binder entry id"))
}

impl FullModMerger for FxMerger {
    fn takes(&self, path: &str) -> bool {
        let path = path.replace('\\', "/").to_ascii_lowercase();
        let name = path.trim_end_matches(".dcx");
        if is_effect(name) || name.ends_with(".ffxreslist") {
            return true;
        }
        let Some((binder, _)) = name.split_once(".ffxbnd") else { return false };
        is_sfx_binder(&format!("{binder}.ffxbnd"))
            && matches!(classify(name, ".fxr"), FileKind::Texture(_) | FileKind::Model(_) | FileKind::Animation(_))
    }

    fn merge_with(
        &self,
        cx: &TaskContext,
        file: MergeInput,
        resolve: &mut dyn FnMut(Conflict<'_>) -> bool,
    ) -> Result<MergeOutput> {
        let Some((first, rest)) = file.mods.split_first() else { return Err(AppError::invalid("No effects to merge")) };
        let path = file.path.to_ascii_lowercase();
        let path = path.trim_end_matches(".dcx");
        let format = if is_effect(path) {
            let (game, format) = cx.read(|project| {
                Ok((
                    project.parts.get::<ProjectModel>()?.descriptor.project_type,
                    project.parts.get::<FxBank>().ok().map(|bank| bank.format().clone()),
                ))
            })?;
            Some(match format {
                Some(f) => f,
                None => Arc::new(GameFormat::load(game)?),
            })
        } else {
            None
        };
        let same = |a: &[u8], b: &[u8]| match format.as_ref() {
            Some(format) => effect::same(format, a, b),
            None => a == b,
        };
        let describe = |data: &[u8]| match format.as_ref() {
            Some(game) => match game.read(data, false) {
                Ok(e) => format!("f{} ({} bytes)", e.effect_id(), data.len()),
                Err(_) => format!("({} bytes, unreadable)", data.len()),
            },
            None => format!("{} bytes", data.len()),
        };
        let mut out = MergeOutput { bytes: first.bytes.to_vec(), ..Default::default() };
        for other in rest {
            cx.check()?;
            if same(&out.bytes, other.bytes) || file.vanilla.is_some_and(|base| same(base, other.bytes)) {
                continue;
            }
            if !file.vanilla.is_some_and(|base| same(base, &out.bytes)) {
                if path.ends_with(".ffxreslist") {
                    out.bytes = union(&out.bytes, other.bytes);
                    out.notes.push(format!("{}: Unioned", other.name));
                    continue;
                }
                let reason = match (format.is_some(), file.vanilla.is_some()) {
                    (true, true) => "Both_Changed",
                    (true, false) => "Both_Added",
                    (false, true) => "Resource_Changed",
                    (false, false) => "Resource_Added",
                };
                out.conflicts.push(format!("{}: {reason}", other.name));
                if !resolve(Conflict {
                    source: other.name,
                    path: file.path,
                    existing: &describe(&out.bytes),
                    incoming: &describe(other.bytes),
                    reason,
                }) {
                    continue;
                }
            }
            out.bytes = other.bytes.to_vec();
        }
        Ok(out)
    }
}
