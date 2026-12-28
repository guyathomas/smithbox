//! A map port writes an entire MATBIN binder. Refresh that one binder after
//! publication, preserving edits to other binders and each view's selection.
use super::{Binder, Content, MaterialBank};
use crate::{
    analysis::LastSearches,
    edit::MaterialViews,
    material::{Material, MaterialSource, Templates},
    scans::TexturePreviews,
};
use sb_containers::BinderFile;
use sb_contract::{AppError, DocId, Part, Project, Result};
use sb_edit::{Edit, Replaced};
use sb_project::vfs::VfsPath;
use std::sync::Arc;

/// Also detects port writes during first load, when there are no document IDs yet.
#[derive(Default)]
pub(super) struct Revision(pub u64);
impl Part for Revision {}

pub struct SavedMatbins {
    path: VfsPath,
    files: Vec<(Arc<str>, Content)>,
}

impl SavedMatbins {
    /// Decode outside the project lock. Keep unreadable entries just as on first load.
    pub fn read(path: VfsPath, files: Vec<BinderFile>) -> Result<Self> {
        u32::try_from(files.len()).map_err(|_| AppError::invalid("Too many materials."))?;
        let files = files
            .into_iter()
            .map(|file| {
                let key = file.name.unwrap_or_default();
                let content = if key.contains(MaterialSource::Matbin.extension()) {
                    match Material::read(MaterialSource::Matbin, &file.bytes) {
                        Ok(m) => Content::Material(Arc::new(m)),
                        Err(_) => Content::Unreadable,
                    }
                } else {
                    Content::Other
                };
                (key.into(), content)
            })
            .collect();
        Ok(Self { path, files })
    }

    /// Call with the same lock held for the final write and [Self::apply].
    pub fn check(&self, project: &Project) -> Result<Option<DocId>> {
        let current = project
            .parts
            .get::<MaterialBank>()
            .ok()
            .and_then(|b| b.binders().iter().find(|b| b.path == self.path && b.source == MaterialSource::Matbin));
        if project.is_saving() || current.is_some_and(|b| project.documents().is_unsaved(b.doc)) {
            return Err(AppError::conflict(format!("Save or discard changes to {} before porting.", self.path)));
        }
        Ok(current.map(|b| b.doc))
    }

    pub fn apply(self, project: &mut Project) -> Result<()> {
        let doc = self.check(project)?;
        let revision = project.parts.get_or_default::<Revision>();
        revision.0 = revision.0.wrapping_add(1);
        let Some(doc) = doc else { return Ok(()) };
        project.replace(&[doc], |p| {
            let old = p.parts.get::<MaterialBank>()?;
            let at = old
                .binders
                .iter()
                .position(|b| b.doc == doc)
                .ok_or_else(|| AppError::conflict("The material binder was closed."))?;
            let mut next = Binder::new(MaterialSource::Matbin, self.path, old.binders[at].name.clone(), self.files);
            next.set_ids(doc, p.ids(next.files().len() as u32));
            next.is_own = true;
            let snapshot = MaterialBank::new(old.game, old.binders.clone());
            let bank = p.parts.get_mut::<MaterialBank>()?;
            bank.binders[at] = next;
            bank.gone.retain(|_, (id, _)| *id != doc);
            bank.lookup.take();
            bank.preview.get_mut().clear();
            let templates = Templates::new(bank.binders.iter().flat_map(|b| b.files()).filter_map(|f| f.material()));
            if let Some(views) = p.parts.remove::<MaterialViews>() {
                let moved = views.moved(&snapshot, p.parts.get::<MaterialBank>()?);
                p.parts.insert(moved);
            }
            p.parts.insert(templates);
            p.parts.insert(TexturePreviews::default());
            p.parts.insert(LastSearches::default());
            sb_core::merge::editor::unload::<crate::merge::Materials>(p);
            Ok(Replaced::AsSaved)
        })?;
        MaterialViews::announce(project);
        Ok(())
    }
}
