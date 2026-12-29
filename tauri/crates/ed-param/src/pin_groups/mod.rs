//! Project pin groups for the Param Editor, shared by every view.

mod format;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use sb_contract::{AppError, Descriptor, Part, Project, Registry, Result, TaskContext};
use sb_core::app_host;
use sb_project::project_model::names::is_safe_file_name;
use sb_project::vfs::{ProjectFiles, VfsPath, WriteOptions, WriteReview};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::edit_core::ParamViews;
use crate::ui_shell_lists::pins_changed;
use format::Pins;
pub use format::{PinGroup, PinKind, PinList, PinSection};

pub fn register(r: &mut Registry) {
    r.task("param/pin-groups/list", |cx, args: PinList| list(&cx, args.kind));
    r.task("param/pin-groups/preview", |cx, group| preview(&cx, group));
    r.task("param/pin-groups/create", |cx, group| create(&cx, group));
    r.task("param/pin-groups/confirm", |cx, request| confirm(&cx, request));
    r.edit("param/pin-groups/clear", |project, args: PinList| set(project, args.kind.current(&Descriptor::default())));
}

#[derive(Serialize, TS)]
pub struct PinPreview {
    pub review: u32,
    pub name: String,
    pub sections: Vec<PinSection>,
    // A damaged group can still be deleted, but cannot be loaded.
    pub problem: Option<String>,
}

#[derive(Deserialize, TS)]
pub struct PinRequest {
    pub review: u32,
    pub action: PinAction,
}

#[derive(Deserialize, TS)]
pub enum PinAction {
    Load,
    Delete,
    Overwrite,
}

fn files(cx: &TaskContext) -> Result<ProjectFiles> {
    cx.read(|project| Ok(project.parts.get::<ProjectFiles>()?.clone()))
}

fn list(cx: &TaskContext, kind: PinKind) -> Result<Vec<String>> {
    let files = files(cx)?;
    let directory = kind.directory()?;
    files.check_unlinked(&directory)?;
    let mut names = Vec::new();
    for entry in files.project().list(&directory)? {
        if !entry.is_folder {
            if let Some((name, ext)) = entry.name.rsplit_once('.') {
                if ext.eq_ignore_ascii_case("json") && is_safe_file_name(name) {
                    names.push(name.to_owned());
                }
            }
        }
    }
    names.sort_by_key(|name| name.to_lowercase());
    Ok(names)
}

fn set(project: &Project, pins: Pins) -> Result<()> {
    project.parts.get::<ParamViews>()?;
    app_host::edit_descriptor(project, |descriptor| pins.set(descriptor))?;
    pins_changed(project)
}

fn stale() -> AppError {
    AppError::conflict("The pins or the file changed. Review the group again.")
}

/// Keep the path and the VFS review on the backend. A preview may load or remove only
/// the file it showed. An overwrite prompt can only finish its own attempted save.
struct Review {
    group: PinGroup,
    path: VfsPath,
    target: WriteReview,
    current: Pins,
    preview: Option<Arc<[u8]>>,
}

#[derive(Default)]
struct Reviews(VecDeque<(u32, Review)>);

impl Part for Reviews {}

impl Review {
    fn start(cx: &TaskContext, files: &ProjectFiles, group: PinGroup) -> Result<Self> {
        let path = group.path()?;
        files.check_unlinked(&path)?;
        let target = files.review_write(std::slice::from_ref(&path))?;
        let current = cx.read(|project| Ok(group.kind.current(app_host::descriptor(project)?.as_ref())))?;
        Ok(Self { group, path, target, current, preview: None })
    }

    fn keep(self, cx: &TaskContext) -> Result<u32> {
        // A stale request from a closed project must not address a review in another.
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let id = NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1)).map_err(|_| stale())?;
        cx.edit(|project| {
            let reviews = &mut project.parts.get_or_default::<Reviews>().0;
            if reviews.len() >= 8 {
                reviews.pop_front();
            }
            reviews.push_back((id, self));
            Ok(id)
        })
    }

    fn take(cx: &TaskContext, id: u32) -> Result<Self> {
        cx.edit(|project| {
            let reviews = &mut project.parts.get_or_default::<Reviews>().0;
            let at = reviews.iter().position(|(key, _)| *key == id).ok_or_else(stale)?;
            Ok(reviews.remove(at).unwrap().1)
        })
    }

    fn check(&self, project: &Project) -> Result<()> {
        if self.current != self.group.kind.current(app_host::descriptor(project)?.as_ref()) {
            return Err(stale());
        }
        Ok(())
    }

    fn save(self, cx: &TaskContext, files: &ProjectFiles) -> Result<()> {
        let text = self.current.encode(self.group.name.clone())?;
        cx.read(|project| self.check(project))?;
        files.check_unlinked(&self.path)?;
        cx.check()?;
        // A replaced group may have been damaged or have newer fields we don't know.
        let copies = WriteOptions { prev: false, backup: !self.target.is_vacant() };
        files.write_reviewed(self.target, &[(&self.path, text.as_bytes())], &copies)
    }
}

fn preview(cx: &TaskContext, group: PinGroup) -> Result<PinPreview> {
    let files = files(cx)?;
    let mut review = Review::start(cx, &files, group)?;
    let raw = files.project().try_read(&review.path)?.ok_or_else(stale)?;
    let (name, sections, problem) = match review.group.kind.read(&raw) {
        Ok((name, pins)) => (name, pins.sections(), None),
        Err(error) => (review.group.name.clone(), Vec::new(), Some(error.message)),
    };
    review.preview = Some(raw);
    Ok(PinPreview { review: review.keep(cx)?, name, sections, problem })
}

/// Create immediately when vacant. Otherwise return a one-use overwrite request.
fn create(cx: &TaskContext, group: PinGroup) -> Result<Option<u32>> {
    let files = files(cx)?;
    let review = Review::start(cx, &files, group)?;
    if !review.target.is_vacant() {
        return review.keep(cx).map(Some);
    }
    review.save(cx, &files)?;
    Ok(None)
}

fn confirm(cx: &TaskContext, request: PinRequest) -> Result<()> {
    let review = Review::take(cx, request.review)?;
    let files = files(cx)?;
    let Some(expected) = &review.preview else {
        return match request.action {
            PinAction::Overwrite => review.save(cx, &files),
            _ => Err(stale()),
        };
    };
    files.check_unlinked(&review.path)?;
    if files.project().try_read(&review.path)?.as_ref() != Some(expected) {
        return Err(stale());
    }
    cx.check()?;
    match request.action {
        PinAction::Load => {
            let (_, pins) = review.group.kind.read(expected)?;
            cx.edit(|project| {
                review.check(project)?;
                set(project, pins)
            })
        }
        PinAction::Delete => {
            files.remove_reviewed(review.target, &review.path)?.ok_or_else(stale)?;
            Ok(())
        }
        PinAction::Overwrite => Err(stale()),
    }
}
