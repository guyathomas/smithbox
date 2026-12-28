use indexmap::IndexMap;
use std::sync::Arc;

use sb_contract::list::VanillaStatus;
use sb_contract::Part;

use super::{Binder, MaterialFile};
use crate::material::Material;

/// The materials of the game, to compare those of the project with (`MaterialVanilla.cs`). One that the project didn't
/// change is the same object in both.
#[derive(Debug, Default)]
pub struct VanillaMaterials {
    /// By the path of the binder in lower case and the name of the file. Of files with the same name the last one counts.
    binders: IndexMap<String, IndexMap<Arc<str>, Arc<Material>>>,
}

impl Part for VanillaMaterials {}

impl VanillaMaterials {
    /// `binders` are those of the game.
    pub(super) fn new(binders: &[Binder]) -> Self {
        let materials = |binder: &Binder| {
            let materials = binder.files().iter().filter_map(|file| Some((file.key.clone(), file.material()?.clone())));
            (binder.path.key().to_owned(), materials.collect())
        };
        Self { binders: binders.iter().map(materials).collect() }
    }

    /// Includes game files deleted in the project, in binder load order.
    pub(crate) fn records(&self) -> impl Iterator<Item = (&str, &Arc<str>, &Arc<Material>)> {
        self.binders
            .iter()
            .flat_map(|(path, files)| files.iter().map(move |(key, material)| (path.as_str(), key, material)))
    }

    /// The material of the game for a file of the project, which has to have the same name in the same binder.
    pub fn find(&self, binder: &Binder, file: &MaterialFile) -> Option<&Arc<Material>> {
        self.binders.get(binder.path.key())?.get(&file.key)
    }

    /// Compared field by field, so that a file that was only written again isn't modified. `None` for what can't be read.
    pub fn status(&self, binder: &Binder, file: &MaterialFile) -> VanillaStatus {
        match (file.material(), self.find(binder, file)) {
            (None, _) => VanillaStatus::None,
            (Some(_), None) => VanillaStatus::Added,
            (Some(own), Some(vanilla)) if Arc::ptr_eq(own, vanilla) || own.is_same(vanilla) => VanillaStatus::Unchanged,
            _ => VanillaStatus::Modified,
        }
    }

    /// The material of the game when the project's differs from it, which is when it can be reverted.
    pub fn modified(&self, binder: &Binder, file: &MaterialFile) -> Option<&Arc<Material>> {
        self.find(binder, file).filter(|_| self.status(binder, file) == VanillaStatus::Modified)
    }
}
