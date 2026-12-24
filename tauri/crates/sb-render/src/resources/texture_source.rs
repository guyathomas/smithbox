use sb_assets::tpf::{Texture, Tpf};
use sb_containers::{read_file_with, ReadOptions};
use sb_project::locators::resource_name::{file_name, normalize};
use sb_project::project_model::ProjectModel;

use super::classify::{format_of, Format};
use super::container::{Binder, Bytes, Files};
use super::loaders::Source;
use super::read::MAX_NESTING;
use super::{Container, ContainerError};

#[derive(Debug, thiserror::Error)]
pub enum ReadTextureError {
    #[error("the texture isn't loaded")]
    NotLoaded,
    #[error("the texture was only in memory")]
    OnlyInMemory,
    #[error("the texture is no longer in the file it was loaded from")]
    Gone,
    #[error(transparent)]
    Container(#[from] ContainerError),
}

impl From<sb_io::Error> for ReadTextureError {
    fn from(error: sb_io::Error) -> Self {
        Self::Container(error.into())
    }
}

/// Looks for a texture in its container by its name: `TextureSourceReader.cs`. By its place it could be another one, if the file
/// was changed meanwhile.
pub(super) fn read_texture(
    project: &ProjectModel,
    options: ReadOptions,
    source: &Source,
) -> Result<Texture, ReadTextureError> {
    if matches!(source.container, Container::Memory(_)) {
        return Err(ReadTextureError::OnlyInMemory);
    }
    let files = Files { project, container: &source.container, options };
    let search = Search { files: &files, name: &source.name };
    let bytes = files.read()?;
    let found = match files.format() {
        Format::Tpf => search.tpf(&bytes)?,
        Format::Binder => search.binder(&files.open_binder(bytes)?, 0)?,
        Format::SplitBinder => search.binder(&files.open_split(&bytes)?, 0)?,
        Format::File => None,
    };
    found.ok_or(ReadTextureError::Gone)
}

struct Search<'a> {
    files: &'a Files<'a>,
    name: &'a str,
}

impl Search<'_> {
    fn tpf(&self, bytes: &[u8]) -> Result<Option<Texture>, ContainerError> {
        let (tpf, _) = read_file_with::<Tpf>(bytes, &self.files.options)?;
        Ok(tpf.textures.into_iter().find(|texture| normalize(&texture.name) == self.name))
    }

    fn binder(&self, binder: &Binder, depth: usize) -> Result<Option<Texture>, ContainerError> {
        for file in binder.files() {
            let entry = file.name.as_deref().unwrap_or_default();
            let found = match format_of(entry) {
                Format::Tpf => self.tpf(&binder.read(file)?),
                Format::Binder if depth < MAX_NESTING => {
                    let nested = self.files.open_binder(Bytes::Own(binder.read(file)?))?;
                    self.binder(&nested, depth + 1)
                }
                Format::SplitBinder if depth < MAX_NESTING => {
                    match self.files.open_nested_split(&binder.read(file)?, file_name(entry))? {
                        Some(nested) => self.binder(&nested, depth + 1),
                        None => Ok(None),
                    }
                }
                _ => Ok(None),
            };
            match found {
                Ok(None) => {}
                Ok(found) => return Ok(found),
                // It was loaded, so it isn't in this one
                Err(error) => tracing::warn!("{entry} in {} can't be read: {error}", self.files.container),
            }
        }
        Ok(None)
    }
}
