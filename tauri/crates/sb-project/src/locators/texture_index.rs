use std::collections::HashMap;
use std::ops::Range;

use indexmap::IndexMap;
use sb_contract::{AppError, ProjectType, Result};
use sb_settings::settings::json;
use serde::Deserialize;

use crate::project_model::ProjectModel;
use crate::vfs::VfsPath;

use super::ignore_case::ignore_case_key;
use super::shipped::Shipped;

/// Which files of a game have each texture, for the models whose texture paths don't lead to it. From
/// `Assets/Texture Indexes`: `TextureNameIndex`. Textures that a project adds aren't in it.
pub struct TextureIndex {
    containers: Vec<Container>,
    /// Where the containers of a texture are in `holders`, by its name.
    textures: HashMap<Box<str>, Range<u32>>,
    /// Places in `containers`.
    holders: Vec<u32>,
}

/// A file with textures.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Container {
    pub path: VfsPath,
    /// A lower one is to be preferred.
    pub rank: i32,
}

static INDEXES: Shipped<TextureIndex> = Shipped::new("Texture Indexes", TextureIndex::parse);

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct File {
    containers: Vec<Container>,
    textures: IndexMap<String, Vec<u32>>,
}

impl TextureIndex {
    /// `None` when the game has none. The first call for a game reads it.
    pub fn of(game: ProjectType) -> Option<&'static Self> {
        INDEXES.of(game)
    }

    pub(super) fn parse(text: &str) -> Result<Self> {
        let file: File = json::from_str(text)?;
        let mut index = Self {
            containers: file.containers,
            textures: HashMap::with_capacity(file.textures.len()),
            holders: Vec::with_capacity(file.textures.len()),
        };
        for (name, holders) in file.textures {
            if holders.iter().any(|holder| *holder as usize >= index.containers.len()) {
                return Err(AppError::invalid(format!("{name} is in a file that isn't listed")));
            }
            let start = index.holders.len() as u32;
            index.holders.extend(holders);
            index.textures.insert(ignore_case_key(&name).into(), start..index.holders.len() as u32);
        }
        Ok(index)
    }

    /// The files with a texture, by its [`normalize`](super::resource_name::normalize)d name.
    pub fn find(&self, name: &str) -> impl Iterator<Item = &Container> {
        let holders = self.textures.get(&*ignore_case_key(name)).cloned().unwrap_or_default();
        let holders = self.holders.get(holders.start as usize..holders.end as usize).unwrap_or_default();
        holders.iter().filter_map(|holder| self.containers.get(*holder as usize))
    }
}

/// The file to load for a texture that no loaded file has: `ChooseContainer`. `is_present` says which files are loaded
/// or on their way. When one of those should have the texture, another wouldn't help, and the answer is `None`. `was_tried` are
/// those that were loaded for a missing texture before and didn't deliver.
pub fn choose_container(
    project: &ProjectModel,
    name: &str,
    is_present: impl Fn(&VfsPath) -> bool,
    was_tried: impl Fn(&VfsPath) -> bool,
) -> Option<&'static VfsPath> {
    let mut holders: Vec<_> = TextureIndex::of(project.profile.project_type)?.find(name).collect();
    if holders.iter().any(|holder| is_present(&holder.path)) {
        return None;
    }
    holders.sort_by_key(|holder| holder.rank);
    let mut paths = holders.iter().map(|holder| &holder.path);
    paths.find(|path| !was_tried(path) && project.files.fs().exists(path))
}
