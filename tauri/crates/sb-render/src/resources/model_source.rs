//! The viewport may have kept only a GPU copy. Reopen the same file, even when
//! it was in a binder within a binder, without changing what the pool holds.
use sb_assets::Flver2;
use sb_containers::{read_file_with, ReadOptions};
use sb_project::locators::resource_name::file_name;
use sb_project::project_model::ProjectModel;

use super::classify::{format_of, Format};
use super::container::{Binder, Bytes, Files};
use super::read::MAX_NESTING;
use super::{ContainerError, Source};

impl Source {
    /// Reads the FLVER2 whose resource the user picked. No fallback to a different
    /// entry with a similar model name after an archive has been changed.
    pub fn read_flver(&self, project: &ProjectModel, options: ReadOptions) -> Result<Flver2, ContainerError> {
        let files = Files { project, container: &self.container, options };
        let bytes = files.read()?;
        let name = self.entry.as_str();
        let model = match files.format() {
            Format::File => bytes,
            Format::Binder => {
                Bytes::Own(find(&files, &files.open_binder(bytes)?, name, 0)?.ok_or(ContainerError::Missing)?)
            }
            Format::SplitBinder => {
                Bytes::Own(find(&files, &files.open_split(&bytes)?, name, 0)?.ok_or(ContainerError::Missing)?)
            }
            Format::Tpf => return Err(ContainerError::Unsupported),
        };
        Ok(read_file_with::<Flver2>(&model, &files.options)?.0)
    }
}

fn same_entry(entry: &str, name: &str) -> bool {
    let path = |b: u8| if b == b'\\' { b'/' } else { b.to_ascii_lowercase() };
    entry.bytes().map(path).eq(name.bytes().map(path))
}

fn find(files: &Files<'_>, binder: &Binder, name: &str, depth: usize) -> Result<Option<Vec<u8>>, ContainerError> {
    for file in binder.files() {
        let entry = file.name.as_deref().unwrap_or_default();
        if same_entry(entry, name) {
            return Ok(Some(binder.read(file)?));
        }
        if depth >= MAX_NESTING {
            continue;
        }
        let nested = match format_of(entry) {
            Format::Binder => files.open_binder(Bytes::Own(binder.read(file)?)).map(Some).map_err(ContainerError::from),
            Format::SplitBinder => files.open_nested_split(&binder.read(file)?, file_name(entry)),
            _ => continue,
        };
        match nested.and_then(|b| match b {
            Some(b) => find(files, &b, name, depth + 1),
            None => Ok(None),
        }) {
            Ok(Some(found)) => return Ok(Some(found)),
            Ok(None) => {}
            Err(error) => tracing::warn!("Reading {entry} in {} failed: {error}", files.container),
        }
    }
    Ok(None)
}

impl Source {
    /// Resolve the texture captured at the start of an export even if its
    /// viewport handle has since switched to a different file.
    pub fn read_texture(
        &self,
        project: &ProjectModel,
        options: ReadOptions,
    ) -> Result<sb_assets::tpf::Texture, super::ReadTextureError> {
        super::texture_source::read_texture(project, options, self)
    }
}

#[test]
fn reopening_a_model_matches_its_entire_binder_path() {
    let entries = ["other/c1000.flver", "main/c1000.flver"];
    assert_eq!(entries.iter().position(|s| same_entry(s, r"MAIN\c1000.FLVER")), Some(1));
    assert!(!same_entry(entries[0], "c1000.flver"));
}
