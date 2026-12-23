use crate::project_model::ProjectModel;
use crate::vfs::VfsPath;

use super::{relative_path, resource_name};

/// Where a resource is, in virtual paths. Of C#'s other fields, `AssetPath` is only for map params and `AssetID` for nothing.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ResourceDescriptor {
    /// What a model or collision is called in the map or the file lists (`AssetName`). Most textures have none.
    pub asset_name: Option<String>,
    /// The archive it is in (`AssetArchiveVirtualPath`), unless the resource's own path leads to its file.
    pub archive: Option<String>,
    /// The resource itself (`AssetVirtualPath`), unless all of an archive is meant.
    pub virtual_path: Option<String>,
}

impl ResourceDescriptor {
    pub(super) fn of_archive(archive: String) -> Self {
        Self { asset_name: None, archive: Some(archive), virtual_path: None }
    }

    pub(super) fn of_file(virtual_path: String) -> Self {
        Self { asset_name: None, archive: None, virtual_path: Some(virtual_path) }
    }

    /// What the resource is called once it is loaded (`Name`).
    pub fn name(&self) -> String {
        resource_name::normalize(self.virtual_path.as_ref().or(self.asset_name.as_ref()).map_or("", String::as_str))
    }

    /// The file to load for it (`GetContainerPath`). It need not exist.
    pub fn container(&self, project: &ProjectModel) -> Option<VfsPath> {
        relative_path(project, self.archive.as_ref().or(self.virtual_path.as_ref())?)
    }

    /// The same, if it is there.
    pub(super) fn existing_file(&self, project: &ProjectModel) -> Option<VfsPath> {
        self.container(project).filter(|file| project.files.fs().exists(file))
    }
}
