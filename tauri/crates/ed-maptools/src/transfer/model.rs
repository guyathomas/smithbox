//! Read only the model archive selected by the part, including DS2's split maps
//! and one more inner binder. An asset can bring its own local texture pack.
use std::collections::HashSet;
use std::sync::Arc;

use indexmap::IndexMap;
use sb_assets::{tpf::names, Flver, Flver0, Flver2};
use sb_containers::{is_file, read_file_with, unwrap_dcx, BinderFile, Bnd3, Bnd4, Bxf3Reader, Bxf4Reader, ReadOptions};
use sb_contract::{AppError, Result};
use sb_project::vfs::VfsPath;

use super::profile::stem;

#[derive(Default)]
pub(super) struct References {
    pub paths: IndexMap<String, String>,
    pub own: HashSet<String>,
    found: bool,
}

impl References {
    fn material(&mut self, model: &impl Flver) {
        self.found = true;
        for material in model.materials() {
            for texture in material.textures() {
                if !texture.path.trim().is_empty() {
                    self.paths.entry(texture.path.to_lowercase()).or_insert_with(|| texture.path.to_owned());
                }
            }
        }
    }

    fn add(&mut self, data: &[u8], depth: usize, options: &ReadOptions) -> Result<()> {
        let (data, _) = unwrap_dcx(data, options)?;
        let files: Vec<BinderFile> = match data.get(..4) {
            Some(b"FLVE") => {
                if is_file::<Flver2>(&data, options) {
                    self.material(&read_file_with::<Flver2>(&data, options)?.0);
                } else if is_file::<Flver0>(&data, options) {
                    self.material(&read_file_with::<Flver0>(&data, options)?.0)
                }
                return Ok(());
            }
            Some(b"TPF\0") => {
                self.own.extend(names::texture_names(&data).unwrap_or_default().iter().map(|n| stem(n)));
                return Ok(());
            }
            Some(b"BND3") if depth < 2 => read_file_with::<Bnd3>(&data, options)?.0.files,
            Some(b"BND4") if depth < 2 => read_file_with::<Bnd4>(&data, options)?.0.files,
            _ => return Ok(()),
        };
        for file in files {
            self.add(&file.bytes, depth + 1, options)?;
        }
        Ok(())
    }
}

pub(super) fn data_path(header: &VfsPath) -> Result<VfsPath> {
    let name = header.file_name();
    if !header.has_extension("bhd") {
        return Err(AppError::invalid("Not a split binder"));
    }
    header.parent().join(&format!("{}bdt", &name[..name.len() - 3]))
}

pub(super) fn read(
    read: &impl Fn(&VfsPath) -> Result<Arc<[u8]>>,
    pair: &impl Fn(&VfsPath, &VfsPath) -> Result<[Arc<[u8]>; 2]>,
    options: &ReadOptions,
    path: &VfsPath,
    inner: &str,
) -> Result<References> {
    let mut refs = References::default();
    if path.has_extension("bhd") {
        let [data, bytes] = pair(path, &data_path(path)?)?;
        let bytes = bytes.to_vec();
        let filter = stem(inner);
        macro_rules! inspect {
            ($ty:ty) => {{
                let binder = <$ty>::new(&data, bytes, options)?;
                for file in &binder.files {
                    if file.name.as_deref().is_some_and(|s| stem(s) == filter) {
                        refs.add(&binder.read_file(file)?, 1, options)?;
                    }
                }
            }};
        }
        if data.starts_with(b"BHF3") {
            inspect!(Bxf3Reader);
        } else {
            inspect!(Bxf4Reader);
        }
    } else {
        refs.add(read(path)?.as_ref(), 0, options)?;
    }
    if !refs.found {
        return Err(AppError::invalid(format!("No FLVER for {inner} in {path}")));
    }
    Ok(refs)
}
