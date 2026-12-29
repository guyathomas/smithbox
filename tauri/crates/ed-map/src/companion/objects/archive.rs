//! AIP lists share a BND4. On DS2 the two kinds of light data share the GI binder
//! with the lights. Always patch the latest bytes, including another job's changes.

use crate::{
    companion::{Fingerprint, SavedBytes, Writing},
    session::FileKind,
};
use sb_containers::{read_file_with, BinderFile, Bnd4, Bnd4Reader, Bxf4, Bxf4Reader, ReadOptions};
use sb_contract::{AppError, Result};
use sb_edit::SaveFiles;
use sb_io::SoulsFile;
use sb_project::{
    locators::resource_name::nested_split_data_path,
    vfs::{FileSystem, VfsPath},
};
use std::sync::Arc;

pub(super) struct Storage {
    path: VfsPath,
    data: Option<VfsPath>,
    member: Option<String>,
    aip: bool,
}

impl Storage {
    pub fn new(kind: FileKind, path: &VfsPath, map: &str) -> Result<Self> {
        let pair = path.has_extension(".gibhd") || path.has_extension(".mapbhd");
        let data = pair.then(|| VfsPath::new(&nested_split_data_path(path.as_str(), path.as_str()))).transpose()?;
        let member = match kind {
            FileKind::AIP => Some(format!("{map}.aip")),
            FileKind::ACB => Some(".acb".into()),
            FileKind::BTAB if pair => Some("atlasinfo.btab.dcx".into()),
            FileKind::BTPB if pair => Some("pointcloud.btpb.dcx".into()),
            _ => None,
        };
        Ok(Self { path: path.clone(), data, member, aip: kind == FileKind::AIP })
    }

    fn matches(&self, name: Option<&str>) -> bool {
        let (Some(member), Some(name)) = (&self.member, name) else { return false };
        let file = name.rsplit(['/', '\\']).next().unwrap_or_default();
        if self.aip {
            file.eq_ignore_ascii_case(member)
        } else {
            file.to_ascii_lowercase().ends_with(member)
        }
    }

    pub fn paths(&self) -> Vec<VfsPath> {
        std::iter::once(&self.path).chain(&self.data).cloned().collect()
    }

    pub fn read(&self, fs: &dyn FileSystem, options: &ReadOptions) -> Result<Option<Arc<[u8]>>> {
        let Some(bytes) = fs.try_read(&self.path)? else { return Ok(None) };
        if let Some(path) = &self.data {
            let Some(data) = fs.try_read(path)? else { return Ok(None) };
            let binder = Bxf4Reader::new(&bytes, data.to_vec(), options)?;
            let Some(file) = binder.files.iter().find(|f| self.matches(f.name.as_deref())) else { return Ok(None) };
            return Ok(Some(binder.read_file(file)?.as_ref().into()));
        }
        if self.aip {
            let binder = Bnd4Reader::new(bytes.to_vec(), options)?;
            let Some(file) = binder.files.iter().find(|f| self.matches(f.name.as_deref())) else { return Ok(None) };
            return Ok(Some(binder.read_file(file)?.as_ref().into()));
        }
        Ok(Some(bytes))
    }

    fn entry<'a>(&self, files: &'a mut [BinderFile], writing: &Writing) -> Result<&'a mut BinderFile> {
        let mut matches = files.iter_mut().filter(|f| self.matches(f.name.as_deref()));
        let file = matches.next().filter(|_| matches.next().is_none());
        file.ok_or_else(|| Fingerprint::changed(&writing.text, self.path.as_str()))
    }

    pub fn write(
        &self,
        files: &SaveFiles,
        writing: &Writing,
        saved: &SavedBytes,
        update: impl FnOnce(&[u8]) -> Result<Option<Vec<u8>>>,
    ) -> Result<()> {
        let review = files.files().review_write(&self.paths())?;
        let mut published = None;
        let update = |data: &[u8]| {
            saved.lock().check(Some(data), &writing.text, self.member.as_deref().unwrap_or(self.path.as_str()))?;
            let new = update(data)?;
            published = new.as_deref().map(Fingerprint::of);
            Ok::<_, AppError>(new)
        };
        let fs = files.files().fs();
        let bytes = fs.read(&self.path)?;
        if let Some(path) = &self.data {
            let mut binder = Bxf4::read_with(&bytes, &fs.read(path)?, &writing.options)?;
            let file = self.entry(&mut binder.files, writing)?;
            if let Some(new) = update(&file.bytes)? {
                file.bytes = new;
                let (header, data) = binder.write()?;
                files.write_reviewed(review, &[(&self.path, &header), (path, &data)])?;
            }
        } else if self.aip {
            let (mut binder, compression) = read_file_with::<Bnd4>(&bytes, &writing.options)?;
            let file = self.entry(&mut binder.files, writing)?;
            if let Some(new) = update(&file.bytes)? {
                file.bytes = new;
                let packed = writing.pack(binder.to_bytes()?, compression)?;
                files.write_reviewed(review, &[(&self.path, &packed)])?;
            }
        } else if let Some(new) = update(&bytes)? {
            files.write_reviewed(review, &[(&self.path, &new)])?;
        }
        if let Some(fingerprint) = published {
            *saved.lock() = fingerprint;
        }
        Ok(())
    }
}
