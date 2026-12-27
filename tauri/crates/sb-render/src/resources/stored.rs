use std::collections::HashSet;

use sb_assets::tpf::{Texture, Tpf};
use sb_containers::{read_file_with, ReadOptions};
use sb_contract::ProjectType;
use sb_project::locators::relative_path;
use sb_project::locators::resource_name::{file_name, normalize};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;

use super::classify::{format_of, kind_of, Format};
use super::container::{Binder, Bytes, Files};
use super::missing::character;
use super::read::MAX_NESTING;
use super::{Container, ContainerError, Kind};

/// Reads models and textures as they are in their containers, without a [`Pool`](super::Pool) or a graphics card. For tools
/// that write them elsewhere.
pub struct StoredFiles<'a> {
    pub project: &'a ProjectModel,
    pub options: ReadOptions,
}

impl StoredFiles<'_> {
    /// The FLVER of a model by its [`normalize`]d name, without the compression around it. `None` when the container has none of
    /// that name.
    pub fn model(&self, container: &VfsPath, name: &str) -> Result<Option<Vec<u8>>, ContainerError> {
        let container = Container::from(container);
        let files = self.files(&container);
        let bytes = files.read()?;
        match files.format() {
            Format::File => match kind_of(&container.path(), "", true, Kind::Model.into()) {
                Some(_) => Ok(Some(bytes.unwrapped(&files.options)?)),
                None => Ok(None),
            },
            Format::Binder => find_model(&files, &files.open_binder(bytes)?, name, 0),
            Format::Tpf | Format::SplitBinder => Ok(None),
        }
    }

    /// Takes the textures of these [`normalize`]d names out of a container, and out of `names`: the first of each name.
    pub fn take_textures(
        &self,
        container: &VfsPath,
        names: &mut HashSet<String>,
        found: &mut dyn FnMut(String, Texture),
    ) -> Result<(), ContainerError> {
        let container = Container::from(container);
        let files = self.files(&container);
        let mut search = Textures { files: &files, names, found };
        let bytes = files.read()?;
        match files.format() {
            Format::Tpf => search.tpf(&bytes),
            Format::Binder => search.binder(&files.open_binder(bytes)?, 0),
            Format::SplitBinder => search.binder(&files.open_split(&bytes)?, 0),
            Format::File => Ok(()),
        }
    }

    fn files<'a>(&'a self, container: &'a Container) -> Files<'a> {
        Files { project: self.project, container, options: self.options }
    }
}

/// Where the name of a texture says it is, of the files that are there. The same as what
/// [`load_missing_textures`](super::Resources::load_missing_textures) tries before the index of all names.
pub fn containers_by_name(project: &ProjectModel, name: &str) -> Vec<VfsPath> {
    use ProjectType::{AC6, DB, DB_NT, DS1, ER, NR};
    let game = project.profile.project_type;
    let character = character(name);
    let mut paths = Vec::new();
    if game == DS1 {
        paths.extend(VfsPath::new(&format!("map/tx/{name}.tpf")).ok());
        paths.extend(character.and_then(|id| VfsPath::new(&format!("chr/{id}/{name}.tpf")).ok()));
    }
    if matches!(game, ER | AC6 | NR | DB_NT | DB) && name.starts_with("aet") {
        let asset = name.split_at_checked(10);
        paths.extend(asset.and_then(|(id, _)| relative_path(project, &format!("aet/{id}/tex"))));
    }
    paths.extend(character.and_then(|id| relative_path(project, &format!("chr/{id}/tex"))));
    paths.retain(|path| project.files.fs().exists(path));
    paths
}

fn find_model(files: &Files, binder: &Binder, name: &str, depth: usize) -> Result<Option<Vec<u8>>, ContainerError> {
    let is_wanted = |entry: &str| kind_of(entry, "", false, Kind::Model.into()).is_some() && normalize(entry) == name;
    for file in binder.files() {
        if file.name.as_deref().is_some_and(is_wanted) {
            return Ok(Some(Bytes::Own(binder.read(file)?).unwrapped(&files.options)?));
        }
    }
    if depth < MAX_NESTING {
        for file in binder.files().iter().filter(|file| format_of(file.name.as_deref().unwrap_or("")) == Format::Binder)
        {
            let nested = files.open_binder(Bytes::Own(binder.read(file)?))?;
            if let Some(model) = find_model(files, &nested, name, depth + 1)? {
                return Ok(Some(model));
            }
        }
    }
    Ok(None)
}

struct Textures<'a> {
    files: &'a Files<'a>,
    names: &'a mut HashSet<String>,
    found: &'a mut dyn FnMut(String, Texture),
}

impl Textures<'_> {
    fn tpf(&mut self, bytes: &[u8]) -> Result<(), ContainerError> {
        let (tpf, _) = read_file_with::<Tpf>(bytes, &self.files.options)?;
        for texture in tpf.textures {
            if let Some(name) = self.names.take(&normalize(&texture.name)) {
                (self.found)(name, texture);
            }
        }
        Ok(())
    }

    fn binder(&mut self, binder: &Binder, depth: usize) -> Result<(), ContainerError> {
        for file in binder.files() {
            if self.names.is_empty() {
                break;
            }
            let entry = file.name.as_deref().unwrap_or_default();
            let mut read = || match format_of(entry) {
                Format::Tpf => self.tpf(&binder.read(file)?),
                Format::Binder if depth < MAX_NESTING => {
                    let nested = self.files.open_binder(Bytes::Own(binder.read(file)?))?;
                    self.binder(&nested, depth + 1)
                }
                Format::SplitBinder if depth < MAX_NESTING => {
                    match self.files.open_nested_split(&binder.read(file)?, file_name(entry))? {
                        Some(nested) => self.binder(&nested, depth + 1),
                        None => Ok(()),
                    }
                }
                _ => Ok(()),
            };
            // The others may be good
            if let Err(error) = read() {
                tracing::warn!("{entry} in {} can't be read: {error}", self.files.container);
            }
        }
        Ok(())
    }
}
