//! Animation clips are compared by their actual bytes. Identical compressed data bypasses
//! decompression, and a pending editor import takes precedence over the stored clip.
use std::collections::BTreeMap;
use std::sync::Arc;

use sb_contract::{AppError, Result, TaskContext};
use sb_core::merge::editor::{Difference, Policy, Row};
use sb_project::vfs::{FileSystem, VfsPath};

use super::{engine, Change};
use crate::tae_data::{
    AnimationFiles, AnimationFilesOf, BinderFormat, PendingAnimationFile, ReviewedClip, SourceRules,
};

#[derive(Clone)]
pub(super) struct Clip {
    pub before: Option<Arc<PendingAnimationFile>>,
    pub after: Arc<PendingAnimationFile>,
    pub reviewed: Arc<[ReviewedClip]>,
}

pub(super) struct Inputs<'a> {
    pub files: [&'a dyn FileSystem; 3],
    pub target: &'a VfsPath,
    pub source: &'a VfsPath,
    pub name: &'a str,
    pub rules: SourceRules,
    pub format: &'a BinderFormat,
    pub pending: &'a BTreeMap<i64, Arc<PendingAnimationFile>>,
}

fn identical(left: &AnimationFiles, right: &AnimationFiles, id: i64) -> Result<bool> {
    let (Some(a), Some(b)) = (left.stored(id), right.stored(id)) else { return Ok(false) };
    Ok(a.header.flags == b.header.flags && a.stored_bytes()? == b.stored_bytes()?)
}

pub(super) fn compare(cx: &TaskContext, files: Inputs, policy: Policy) -> Result<Vec<Difference<Change>>> {
    let mut items = vec![];
    if files.rules.is_behavior() {
        return Ok(items);
    }
    let open = |i: usize, path: &VfsPath| {
        AnimationFilesOf::at(files.name.to_owned(), path.clone(), files.rules).open(files.files[i], files.format, false)
    };
    let other = open(2, files.source)?;
    if other.is_empty() {
        return Ok(items);
    }
    let mine = open(1, files.target)?;
    let base = open(0, files.target)?;
    let mut ids: Vec<_> = other.stored_ids().collect();
    ids.sort_unstable();
    for id in ids {
        cx.check()?;
        let pending = files.pending.get(&id);
        if (pending.is_none() && identical(&other, &mine, id)?) || identical(&other, &base, id)? {
            continue;
        }
        let Some(from) = other.stored(id) else { continue };
        let incoming = from.bytes()?;
        let local = match pending {
            Some(value) => Some(value.bytes.clone()),
            None => mine.read(id)?,
        };
        let vanilla = base.read(id)?;
        let Some((kind, choice)) = policy.classify(vanilla.as_ref(), local.as_ref(), Some(&incoming), Vec::eq) else {
            continue;
        };
        let binders = if let Some(value) = pending {
            value.binders.clone()
        } else if mine.is_stored(id) {
            mine.import_binders(id)
        } else if let Some(like) = mine.binder_named(from.binder.file_name()) {
            vec![like.clone()]
        } else {
            mine.import_binders(id)
        };
        if binders.is_empty() {
            return Err(AppError::invalid(format!("No binder can hold clip {id}")));
        }
        let values = [vanilla.as_ref(), local.as_ref(), Some(&incoming)]
            .map(|bytes| bytes.map(|data| format!("{} bytes", data.len())));
        let reviewed = mine.review_clip(id, &binders)?;
        let after = Arc::new(PendingAnimationFile { id, bytes: incoming, binders });
        let change = Change::Clip(Clip { before: pending.cloned(), after, reviewed });
        let detail = engine::reason(kind, vanilla.is_some(), local.is_some());
        let row = Row::new(format!("(clip) {id}"), detail, values, change);
        items.push((kind, choice, row));
    }
    Ok(items)
}
